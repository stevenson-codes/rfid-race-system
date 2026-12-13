//! A pretend Impinj R700 for development without the real reader.
//!
//! Serves http://127.0.0.1:3001/api/v1/data/stream and sends one tag read
//! every half second, in the same JSON shape as the R700. Run it with:
//!
//!     cargo run --bin fake_reader
//!
//! and point the backend at it with READER_URL=http://localhost:3001.
//! It ignores the username/password.
//!
//! Files in src/bin/ are separate programs, so this one can't use the backend's
//! modules. That's fine: it builds its JSON by hand, like the real reader would.

use std::convert::Infallible;
use std::time::Duration;

use axum::body::Body;
use axum::routing::get;
use axum::Router;
use chrono::{SecondsFormat, Utc};
use serde_json::json;
use tokio_stream::wrappers::IntervalStream;
use tokio_stream::StreamExt;

/// A few "runners'" tags.
const TAGS: [&str; 5] = [
    "300833B2DDD9014000000001",
    "300833B2DDD9014000000002",
    "300833B2DDD9014000000003",
    "300833B2DDD9014000000004",
    "300833B2DDD9014000000005",
];

/// After this many lines the fake reader hangs up, so you can watch the
/// backend notice and reconnect (60 lines = 30 seconds).
const LINES_PER_CONNECTION: usize = 60;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new().route("/api/v1/data/stream", get(stream));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3001").await?;
    println!("fake reader streaming at http://{}/api/v1/data/stream", listener.local_addr()?);

    axum::serve(listener, app).await
}

/// One long HTTP response that keeps sending lines until LINES_PER_CONNECTION.
async fn stream() -> Body {
    println!("client connected");
    let mut count = 0;
    let lines = IntervalStream::new(tokio::time::interval(Duration::from_millis(500)))
        .map(move |_| {
            count += 1;
            Ok::<String, Infallible>(event_line(count))
        })
        .take(LINES_PER_CONNECTION);

    Body::from_stream(lines)
}

/// Builds one newline-terminated JSON event.
fn event_line(count: usize) -> String {
    // Every 10th line is a non-tag event (a made-up type), to check that the
    // backend skips events it doesn't care about.
    if count.is_multiple_of(10) {
        return format!("{}\n", json!({ "eventType": "inventoryStatus", "status": "running" }));
    }

    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let antenna = count % 4 + 1;
    let event = json!({
        "timestamp": now,
        "hostname": "impinj-fa-ke-00",
        "eventType": "tagInventory",
        "tagInventoryEvent": {
            "epcHex": TAGS[count % TAGS.len()],
            "antennaPort": antenna,
            "antennaName": format!("Antenna {antenna}"),
            "peakRssiCdbm": -4000 - (count * 337 % 3000) as i32,
            "lastSeenTime": now,
        }
    });
    format!("{event}\n")
}
