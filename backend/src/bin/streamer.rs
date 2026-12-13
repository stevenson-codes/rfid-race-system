use std::convert::Infallible;
use std::time::Duration;

use axum::{Router, body::Body, routing::get};
use tokio::time::sleep;

#[tokio::main]
async fn main() {
    let app = Router::new().route("/api/stream", get(stream));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3001").await.unwrap();
    println!("Streaming on http://localhost:3001/api/stream");

    axum::serve(listener, app).await.unwrap();
}

async fn stream() -> Body {
    println!("Client connected");
    let epcs = ["E2000001", "E2000002", "E2000003"];

    let events = async_stream::stream! {
        let mut count: usize = 0;
        loop {
            sleep(Duration::from_secs(1)).await;
            let epc = epcs[count % epcs.len()];
            count += 1;

            let line = format!("{epc}\n");
            yield Ok::<_, Infallible>(line);
        }
    };
    Body::from_stream(events)
}
