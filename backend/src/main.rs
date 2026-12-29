mod db;
mod event;
mod ntp;
mod passes;
mod reader;
mod writer;

use std::env;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::SqlitePool;

use passes::{Pass, PassFilter};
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

fn database_error(err: sqlx::Error) -> (StatusCode, String) {
    println!("Could not load passes: {err}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("Could not load passes: {err}\n"),
    )
}

fn reader_error(err: reqwest::Error) -> (StatusCode, String) {
    println!("Reader request failed: {err}");
    (
        StatusCode::BAD_GATEWAY,
        format!("Reader request failed: {err}\n"),
    )
}
