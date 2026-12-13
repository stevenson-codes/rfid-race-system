//! The HTTP endpoints this backend offers.

use std::convert::Infallible;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use axum::{Json, Router};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::models::TagRead;
use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/reads/recent", get(recent_reads))
        .route("/reads/live", get(live_reads))
        // Makes `state` available to any handler that asks for `State<AppState>`.
        .with_state(state)
}

async fn health() -> &'static str {
    "ok\n"
}

/// GET /reads/recent: the latest reads as a JSON array, newest first.
async fn recent_reads(State(state): State<AppState>) -> Json<Vec<TagRead>> {
    let recent = state.recent.lock().unwrap();
    Json(recent.iter().rev().cloned().collect())
}

/// GET /reads/live: a never-ending stream of reads as they happen, using
/// Server-Sent Events (which a browser can read with `new EventSource(url)`).
async fn live_reads(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let reads = BroadcastStream::new(state.live.subscribe()).filter_map(|message| {
        // A lagging client gets an error item for the reads it missed; skip it.
        let read = message.ok()?;
        let event = Event::default().json_data(read).ok()?;
        Some(Ok(event))
    });

    // KeepAlive sends a comment every 15s so idle connections aren't closed.
    Sse::new(reads).keep_alive(KeepAlive::default())
}
