use axum::{Router, routing::get, routing::post};

#[tokio::main]
async fn main() {
    // Build the app: one route, GET /hello -> hello()
    let app = Router::new()
        .route("/api/hello", get(hello))
        .route("/api/goodbye", post(bye));

    // Open a TCP socket on port 3000
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://localhost:3000");

    // Hand the socket to axum and serve forever
    axum::serve(listener, app).await.unwrap();
}

// A handler: an async fn that returns something axum can turn into a response
async fn hello() -> &'static str {
    "Hello, world!\n"
}

async fn bye() {
    println!("Goodbye world!")
}