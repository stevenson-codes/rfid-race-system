mod db;
mod event;
mod ntp;
mod passes;
mod race;
mod reader;
mod writer;

use std::env;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use passes::{Pass, PassFilter};
use race::{Bib, RunnerResult};
use reader::{ClockStatus, Reader};
use writer::PassWriter;

const PASS_LIMIT: i64 = 100;

#[derive(Clone)]
struct AppState {
    reader: Arc<Reader>,
    pool: SqlitePool,
}

#[derive(Deserialize)]
struct PassQuery {
    #[serde(default)]
    tag: String,
}

#[derive(Deserialize)]
struct RaceStart {
    started_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct RaceResults {
    started_at: Option<DateTime<Utc>>,
    race_laps: f64,
    runners: Vec<RunnerResult>,
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let reader = Arc::new(Reader::from_env());
    let pool = db::connect().await.expect("could not open database");
    let last_stored = db::last_stored(&pool)
        .await
        .expect("could not load stored passes");
    let filter = PassFilter::new(last_stored);
    let writer = PassWriter::new(pool.clone());
    let state = AppState {
        reader: Arc::clone(&reader),
        pool,
    };

    let app = Router::new()
        .route("/api/reader/start", post(start_reader))
        .route("/api/reader/stop", post(stop_reader))
        .route("/api/reader/clock", get(reader_clock))
        .route("/api/passes", get(list_passes))
        .route("/api/bibs", get(list_bibs).post(add_bib))
        .route("/api/bibs/{bib}", delete(remove_bib))
        .route("/api/race/start", post(start_race).put(correct_race_start))
        .route("/api/race/results", get(race_results))
        .with_state(state);

    let port = env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .expect("could not open port");
    println!("Listening on http://localhost:{port}");

    tokio::spawn(async {
        if let Err(err) = ntp::serve().await {
            println!("Could not start NTP server, the reader's clock will not be synced: {err}");
        }
    });
    tokio::spawn(async move { reader.run_stream(filter, writer).await });

    axum::serve(listener, app).await.unwrap();
}

async fn start_reader(State(state): State<AppState>) -> Result<StatusCode, (StatusCode, String)> {
    state.reader.start_inventory().await.map_err(reader_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stop_reader(State(state): State<AppState>) -> Result<StatusCode, (StatusCode, String)> {
    state.reader.stop_inventory().await.map_err(reader_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reader_clock(
    State(state): State<AppState>,
) -> Result<Json<ClockStatus>, (StatusCode, String)> {
    let status = state.reader.clock_status().await.map_err(reader_error)?;
    Ok(Json(status))
}

async fn list_passes(
    State(state): State<AppState>,
    Query(query): Query<PassQuery>,
) -> Result<Json<Vec<Pass>>, (StatusCode, String)> {
    let passes = db::latest_passes(&state.pool, &query.tag, PASS_LIMIT)
        .await
        .map_err(database_error)?;
    Ok(Json(passes))
}

async fn list_bibs(State(state): State<AppState>) -> Result<Json<Vec<Bib>>, (StatusCode, String)> {
    let bibs = db::list_bibs(&state.pool).await.map_err(database_error)?;
    Ok(Json(bibs))
}

async fn add_bib(
    State(state): State<AppState>,
    Json(bib): Json<Bib>,
) -> Result<StatusCode, (StatusCode, String)> {
    let bib = bib
        .cleaned()
        .map_err(|reason| (StatusCode::BAD_REQUEST, reason.to_string()))?;
    db::insert_bib(&state.pool, &bib).await.map_err(|err| {
        if err
            .as_database_error()
            .is_some_and(|err| err.is_unique_violation())
        {
            let reason = "That bib or tag is already registered".to_string();
            (StatusCode::CONFLICT, reason)
        } else {
            database_error(err)
        }
    })?;
    Ok(StatusCode::CREATED)
}

async fn remove_bib(
    State(state): State<AppState>,
    Path(bib): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    if db::delete_bib(&state.pool, bib)
        .await
        .map_err(database_error)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, format!("Bib {bib} is not registered")))
    }
}

async fn start_race(
    State(state): State<AppState>,
    Json(race): Json<RaceStart>,
) -> Result<StatusCode, (StatusCode, String)> {
    db::insert_race(&state.pool, race.started_at)
        .await
        .map_err(database_error)?;
    println!("Race started at {}", race.started_at);
    Ok(StatusCode::CREATED)
}

async fn correct_race_start(
    State(state): State<AppState>,
    Json(race): Json<RaceStart>,
) -> Result<StatusCode, (StatusCode, String)> {
    if db::correct_race_start(&state.pool, race.started_at)
        .await
        .map_err(database_error)?
    {
        println!("Race start corrected to {}", race.started_at);
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "No race has started".to_string()))
    }
}

async fn race_results(
    State(state): State<AppState>,
) -> Result<Json<RaceResults>, (StatusCode, String)> {
    let bibs = db::list_bibs(&state.pool).await.map_err(database_error)?;
    let started_at = db::latest_race_start(&state.pool)
        .await
        .map_err(database_error)?;
    let passes = match started_at {
        Some(start) => db::bib_passes_since(&state.pool, start)
            .await
            .map_err(database_error)?,
        None => Vec::new(),
    };
    Ok(Json(RaceResults {
        started_at,
        race_laps: race::RACE_LAPS,
        runners: race::standings(bibs, &passes, started_at),
    }))
}

fn database_error(err: sqlx::Error) -> (StatusCode, String) {
    println!("Database request failed: {err}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("Database request failed: {err}\n"),
    )
}

fn reader_error(err: reqwest::Error) -> (StatusCode, String) {
    println!("Reader request failed: {err}");
    (
        StatusCode::BAD_GATEWAY,
        format!("Reader request failed: {err}\n"),
    )
}
