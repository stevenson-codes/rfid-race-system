mod config;
mod error;
mod models;
mod reader;
mod routes;
mod state;

use tracing::info;
use tracing_subscriber::EnvFilter;

use config::Config;
use error::AppError;
use reader::Reader;
use state::AppState;

#[tokio::main]
async fn main() -> Result<(), AppError> {
    dotenvy::dotenv().ok();

    // Print log lines from `info!`, `warn!`, etc. Defaults to "info" level;
    // run with RUST_LOG=debug to also see every single tag read.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let config = Config::get_envs()?;
    let state = AppState::new();

    // Two background tasks run alongside the web server:
    // the reader connection, which sends every read into `state.live`...
    let reader = Reader::new(&config)?;
    tokio::spawn(reader.run(state.live.clone()));
    // ...and a recorder that keeps the latest reads for /reads/recent.
    tokio::spawn(state.clone().record_recent());

    let listener = tokio::net::TcpListener::bind(&config.listen_address).await?;
    info!("listening on http://{}", listener.local_addr()?);

    axum::serve(listener, routes::router(state)).await?;

    Ok(())
}
