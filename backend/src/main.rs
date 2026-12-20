use std::time::Duration;

use axum::{Router, routing::get, routing::post};
use tokio::time::sleep;

/// Starts the backend: serves the `/api` routes on port 3000 and runs the
/// stream client in the background.
#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/api/hello", get(hello))
        .route("/api/goodbye", post(bye));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://localhost:3000");

    tokio::spawn(connect_stream());

    axum::serve(listener, app).await.unwrap();
}

/// `GET /api/hello`: replies with a greeting.
async fn hello() -> &'static str {
    "Hello, world!\n"
}

/// `POST /api/goodbye`: prints a goodbye message to the console.
async fn bye() {
    println!("Goodbye world!")
}

/// Keeps the stream client running forever.
///
/// Calls [`read_stream`], and whenever it returns (couldn't connect, or the
/// connection ended), waits 15 seconds and tries again.
async fn connect_stream() {
    loop {
        read_stream().await;
        println!("Reconnecting in 15 seconds...");
        sleep(Duration::from_secs(15)).await;
    }
}

/// Connects to the fake reader (`streamer.rs`) and prints each chunk it sends.
///
/// Returns when the connection fails, the stream ends, or the connection drops.
async fn read_stream() {
    let mut response = match reqwest::get("http://localhost:3001/api/stream").await {
        Ok(response) => response,
        Err(err) => {
            println!("Could not connect to streamer: {err}");
            return;
        }
    };
    println!("Connected to streamer");

    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => print!("Received: {}", String::from_utf8_lossy(&chunk)),
            Ok(None) => {
                println!("Stream ended");
                break;
            }
            Err(err) => {
                println!("Stream disconnected: {err}");
                break;
            }
        }
    }
}