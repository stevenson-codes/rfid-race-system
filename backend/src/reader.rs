use std::env;
use std::time::Duration;

use reqwest::{Client, StatusCode};
use tokio::time::{sleep, timeout};

const PRESET: &str = "default";
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const STALL_TIMEOUT: Duration = Duration::from_secs(90);

pub struct Reader {
    client: Client,
    base_url: String,
    user: String,
    password: String,
}

impl Reader {
    pub fn from_env() -> Reader {
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .expect("could not build HTTP client");

        Reader {
            client,
            base_url: get_env("READER_URL"),
            user: get_env("READER_USER"),
            password: get_env("READER_PASSWORD"),
        }
    }

    pub async fn start_inventory(&self) -> Result<(), reqwest::Error> {
        let path = format!("/api/v1/profiles/inventory/presets/{PRESET}/start");
        let response = self
            .client
            .post(self.url(&path))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?;

        if response.status() == StatusCode::CONFLICT {
            println!("Inventory was already running");
            return Ok(());
        }
        response.error_for_status()?;
        println!("Started inventory preset '{PRESET}'");
        Ok(())
    }

    pub async fn stop_inventory(&self) -> Result<(), reqwest::Error> {
        self.client
            .post(self.url("/api/v1/profiles/stop"))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?
            .error_for_status()?;
        println!("Stopped inventory");
        Ok(())
    }

    pub async fn run_stream(&self) {
        loop {
            self.read_stream().await;
            println!("Reconnecting in {} seconds...", RECONNECT_DELAY.as_secs());
            sleep(RECONNECT_DELAY).await;
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    async fn read_stream(&self) {
        let response = self
            .client
            .get(self.url("/api/v1/data/stream"))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .and_then(|response| response.error_for_status());

        let mut response = match response {
            Ok(response) => response,
            Err(err) => {
                println!("Could not connect to reader: {err}");
                return;
            }
        };
        println!("Connected to reader stream");

        loop {
            match timeout(STALL_TIMEOUT, response.chunk()).await {
                Ok(Ok(Some(chunk))) => print!("{}", String::from_utf8_lossy(&chunk)),
                Ok(Ok(None)) => {
                    println!("Stream ended");
                    break;
                }
                Ok(Err(err)) => {
                    println!("Stream disconnected: {err}");
                    break;
                }
                Err(_) => {
                    println!("No data for {} seconds", STALL_TIMEOUT.as_secs());
                    break;
                }
            }
        }
    }
}

fn get_env(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} is not set (check backend/.env)"))
}
