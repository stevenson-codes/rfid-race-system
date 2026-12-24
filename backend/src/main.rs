mod db;
mod event;
mod passes;
mod reader;
mod writer;

use std::env;
use std::sync::Arc;

use axum::{Router, extract::State, http::StatusCode, routing::post};

use passes::PassFilter;
use reader::Reader;
use writer::PassWriter;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let reader = Arc::new(Reader::from_env());
    let pool = db::connect().await.expect("could not open database");
    let stored_until = db::stored_until(&pool)
        .await
        .expect("could not load stored reads");
    let filter = PassFilter::new(stored_until);
    let writer = PassWriter::new(pool);

    let app = Router::new()
        .route("/api/reader/start", post(start_reader))
        .route("/api/reader/stop", post(stop_reader))
        .with_state(Arc::clone(&reader));

    let port = env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .expect("could not open port");
    println!("Listening on http://localhost:{port}");

    tokio::spawn(async move { reader.run_stream(filter, writer).await });

    axum::serve(listener, app).await.unwrap();
}

async fn start_reader(
    State(reader): State<Arc<Reader>>,
) -> Result<StatusCode, (StatusCode, String)> {
    reader.start_inventory().await.map_err(reader_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stop_reader(
    State(reader): State<Arc<Reader>>,
) -> Result<StatusCode, (StatusCode, String)> {
    reader.stop_inventory().await.map_err(reader_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn reader_error(err: reqwest::Error) -> (StatusCode, String) {
    println!("Reader request failed: {err}");
    (
        StatusCode::BAD_GATEWAY,
        format!("Reader request failed: {err}\n"),
    )
}
