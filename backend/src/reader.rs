use std::env;
use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode};
use sqlx::SqlitePool;
use tokio::time::{sleep, timeout};

use crate::db;
use crate::event::{Event, EventKind, epc_to_hex};
use crate::passes::{PASS_GAP, Pass, PassFilter};

const PRESET: &str = "default";
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const STALL_TIMEOUT: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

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

    pub async fn run_stream(&self, mut filter: PassFilter, pool: SqlitePool) {
        loop {
            filter.discard_open();
            self.read_stream(&mut filter, &pool).await;
            println!("Reconnecting in {} seconds...", RECONNECT_DELAY.as_secs());
            sleep(RECONNECT_DELAY).await;
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    async fn read_stream(&self, filter: &mut PassFilter, pool: &SqlitePool) {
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

        let mut buffer: Vec<u8> = Vec::new();
        let mut last_data = Instant::now();
        let mut last_event = Instant::now();

        loop {
            match timeout(POLL_INTERVAL, response.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    last_data = Instant::now();
                    buffer.extend_from_slice(&chunk);

                    let mut closed = Vec::new();
                    while let Some(end) = buffer.iter().position(|&byte| byte == b'\n') {
                        let line: Vec<u8> = buffer.drain(..=end).collect();
                        let line = line.trim_ascii();
                        if line.is_empty() {
                            continue;
                        }
                        last_event = Instant::now();
                        match serde_json::from_slice::<Event>(line) {
                            Ok(event) => closed.extend(handle_event(filter, event)),
                            Err(err) => println!("Could not parse event: {err}"),
                        }
                    }
                    save(pool, &closed).await;
                }
                Ok(Ok(None)) => {
                    println!("Stream ended");
                    break;
                }
                Ok(Err(err)) => {
                    println!("Stream disconnected: {err}");
                    break;
                }
                Err(_) => {}
            }

            if last_event.elapsed().as_secs_f64() > PASS_GAP.as_seconds_f64() {
                save(pool, &filter.close_all()).await;
            }
            if last_data.elapsed() >= STALL_TIMEOUT {
                println!("No data for {} seconds", STALL_TIMEOUT.as_secs());
                break;
            }
        }
    }
}

fn handle_event(filter: &mut PassFilter, event: Event) -> Vec<Pass> {
    match event.kind {
        EventKind::TagInventory { tag } => match epc_to_hex(&tag.epc) {
            Some(epc) => filter.add(event.timestamp, epc, tag.antenna_port, tag.peak_rssi_cdbm),
            None => {
                println!("Could not decode EPC {}", tag.epc);
                Vec::new()
            }
        },
        EventKind::InventoryStatus { status } => {
            println!("{}: reader is {}", event.timestamp, status.inventory_status);
            if status.inventory_status == "idle" {
                filter.close_all()
            } else {
                Vec::new()
            }
        }
        EventKind::Overflow { overflow } => {
            println!(
                "{}: reader buffer was full, {} reads from {} to {} were lost",
                event.timestamp,
                overflow.events_purged,
                overflow.first_event_timestamp,
                overflow.last_event_timestamp
            );
            Vec::new()
        }
        EventKind::Other => Vec::new(),
    }
}

async fn save(pool: &SqlitePool, passes: &[Pass]) {
    if passes.is_empty() {
        return;
    }
    if let Err(err) = db::insert_passes(pool, passes).await {
        println!("Could not save {} passes: {err}", passes.len());
        return;
    }
    for pass in passes {
        println!(
            "Saved {} antenna {}: peak {:.1} dBm at {}, {} reads over {:.1}s",
            pass.epc,
            pass.antenna,
            pass.peak_rssi_cdbm as f64 / 100.0,
            pass.peak_time.format("%H:%M:%S%.3f"),
            pass.read_count,
            (pass.last_seen - pass.first_seen).as_seconds_f64()
        );
    }
}

fn get_env(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} is not set (check backend/.env)"))
}
