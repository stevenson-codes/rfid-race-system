use std::env;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use reqwest::{Client, StatusCode, header::CONTENT_TYPE};
use tokio::time::{sleep, timeout};

use crate::event::{Event, EventKind};
use crate::passes::PassFilter;
use crate::writer::PassWriter;

const PRESET: &str = "race";
const PRESET_CONFIG: &str = include_str!("../race_preset.json");
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const STALL_TIMEOUT: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const QUIET_TIMEOUT: Duration = Duration::from_secs(5);
const CLOCK_TOLERANCE: TimeDelta = TimeDelta::seconds(1);

pub struct Reader {
    client: Client,
    base_url: String,
    user: String,
    password: String,
}

#[derive(Default)]
struct Warnings {
    last_read: Option<DateTime<Utc>>,
    warned_missing_epc: bool,
}

impl Reader {
    pub fn from_env() -> Reader {
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .read_timeout(STALL_TIMEOUT)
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
        let path = format!("/api/v1/profiles/inventory/presets/{PRESET}");
        let response = self
            .client
            .put(self.url(&path))
            .basic_auth(&self.user, Some(&self.password))
            .header(CONTENT_TYPE, "application/json")
            .body(PRESET_CONFIG)
            .send()
            .await?;

        if response.status() == StatusCode::CONFLICT {
            println!("Inventory preset '{PRESET}' was already running");
            return Ok(());
        }
        response.error_for_status()?;

        self.client
            .post(self.url(&format!("{path}/start")))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?
            .error_for_status()?;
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

    pub async fn run_stream(&self, mut filter: PassFilter, mut writer: PassWriter) {
        loop {
            filter.discard_open();
            self.read_stream(&mut filter, &mut writer).await;
            writer.flush().await;
            println!("Reconnecting in {} seconds...", RECONNECT_DELAY.as_secs());
            sleep(RECONNECT_DELAY).await;
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    async fn read_stream(&self, filter: &mut PassFilter, writer: &mut PassWriter) {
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
        let mut last_event = Instant::now();
        let mut warnings = Warnings::default();

        loop {
            match timeout(POLL_INTERVAL, response.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    buffer.extend_from_slice(&chunk);

                    while let Some(line) = next_line(&mut buffer) {
                        let line = line.trim_ascii();
                        if line.is_empty() {
                            continue;
                        }
                        last_event = Instant::now();
                        match serde_json::from_slice::<Event>(line) {
                            Ok(event) => handle_event(event, filter, writer, &mut warnings),
                            Err(err) => println!("Could not parse event: {err}"),
                        }
                    }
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

            if last_event.elapsed() > QUIET_TIMEOUT {
                writer.add(filter.close_all());
            }
            writer.flush().await;
        }
    }
}

impl Warnings {
    fn check_clock(&mut self, time: DateTime<Utc>) {
        if let Some(last) = self.last_read
            && last - time > CLOCK_TOLERANCE
        {
            println!(
                "WARNING: reader clock went back from {last} to {time}, reads are skipped until it catches up"
            );
        }
        self.last_read = Some(time);
    }

    fn warn_missing_epc(&mut self) {
        if !self.warned_missing_epc {
            self.warned_missing_epc = true;
            println!("Skipping reads without epcHex (not made with the '{PRESET}' preset)");
        }
    }
}

fn next_line(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let end = buffer.iter().position(|&byte| byte == b'\n')?;
    Some(buffer.drain(..=end).collect())
}

fn handle_event(
    event: Event,
    filter: &mut PassFilter,
    writer: &mut PassWriter,
    warnings: &mut Warnings,
) {
    match event.kind {
        EventKind::TagInventory { tag } => {
            warnings.check_clock(event.timestamp);
            match tag.epc_hex {
                Some(epc) => writer.add(filter.add_read(
                    event.timestamp,
                    epc,
                    tag.antenna_port,
                    tag.peak_rssi_cdbm,
                )),
                None => warnings.warn_missing_epc(),
            }
        }
        EventKind::InventoryStatus { status } => {
            println!("{}: reader is {}", event.timestamp, status.inventory_status);
            if status.inventory_status == "idle" {
                writer.add(filter.close_all());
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
        }
        EventKind::Other => {}
    }
}

fn get_env(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} is not set (check backend/.env)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_split_across_chunks_comes_out_whole() {
        let mut buffer = b"first\r\nsec".to_vec();
        assert_eq!(next_line(&mut buffer).unwrap(), b"first\r\n");
        assert_eq!(next_line(&mut buffer), None);

        buffer.extend_from_slice(b"ond\r\n");
        assert_eq!(next_line(&mut buffer).unwrap(), b"second\r\n");
        assert!(buffer.is_empty());
    }
}
