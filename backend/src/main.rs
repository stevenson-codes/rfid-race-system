mod reader;

use std::sync::Arc;

use axum::{Router, extract::State, http::StatusCode, routing::post};

use reader::Reader;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let reader = Arc::new(Reader::from_env());

    let app = Router::new()
        .route("/api/reader/start", post(start_reader))
        .route("/api/reader/stop", post(stop_reader))
        .with_state(Arc::clone(&reader));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://localhost:3000");

    tokio::spawn(async move { reader.run_stream().await });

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
