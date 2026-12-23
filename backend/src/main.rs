mod reader;

use axum::Router;

use reader::Reader;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let reader = Reader::from_env();

    let app = Router::new();

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://localhost:3000");

    tokio::spawn(async move { reader.run_stream().await });

    axum::serve(listener, app).await.unwrap();
}
