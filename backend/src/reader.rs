use std::env;
use std::error::Error;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode, Url, header::CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::{TcpSocket, lookup_host};
use tokio::time::{sleep, timeout};

use crate::event::{Event, EventKind};
use crate::passes::PassFilter;
use crate::writer::PassWriter;

const PRESET: &str = "race";
const PRESET_CONFIG: &str = include_str!("../race_preset.json");
const NTP_PATH: &str = "/api/v1/system/time/ntp";
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const STALL_TIMEOUT: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const PROBE_TIMEOUT: Duration = Duration::from_secs(1);
const QUIET_TIMEOUT: Duration = Duration::from_secs(2);

pub struct Reader {
    client: Client,
    base_url: String,
    user: String,
    password: String,
}

#[derive(Deserialize, Serialize)]
pub struct ClockStatus {
    status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NtpServer {
    server_id: u32,
    server: String,
    server_type: String,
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

    pub async fn clock_status(&self) -> Result<ClockStatus, reqwest::Error> {
        self.client
            .get(self.url(NTP_PATH))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }

    pub async fn run_stream(&self, mut filter: PassFilter, mut writer: PassWriter) {
        let mut startup_sync = true;
        loop {
            filter.discard_open();
            if let Err(err) = self
                .read_stream(&mut filter, &mut writer, &mut startup_sync)
                .await
            {
                println!("Could not connect to reader: {err}");
            }
            writer.flush().await;
            println!("Reconnecting in {} seconds...", RECONNECT_DELAY.as_secs());
            sleep(RECONNECT_DELAY).await;
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    async fn read_stream(
        &self,
        filter: &mut PassFilter,
        writer: &mut PassWriter,
        startup_sync: &mut bool,
    ) -> Result<(), reqwest::Error> {
        let mut response = self
            .client
            .get(self.url("/api/v1/data/stream"))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?
            .error_for_status()?;
        println!("Connected to reader stream");
        match self.sync_clock(*startup_sync).await {
            Ok(()) => *startup_sync = false,
            Err(err) => println!("Could not set up clock sync on the reader: {err}"),
        }

        let mut buffer: Vec<u8> = Vec::new();
        let mut last_event = Instant::now();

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
                            Ok(event) => handle_event(event, filter, writer),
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
        Ok(())
    }

    async fn sync_clock(&self, sync_now: bool) -> Result<(), Box<dyn Error + Send + Sync>> {
        let our_ip = self.local_ip().await?.to_string();
        let servers: Vec<NtpServer> = self
            .client
            .get(self.url(&format!("{NTP_PATH}/servers")))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        for old in servers
            .iter()
            .filter(|s| s.server_type == "static" && (sync_now || s.server != our_ip))
        {
            self.client
                .delete(self.url(&format!("{NTP_PATH}/servers/{}", old.server_id)))
                .basic_auth(&self.user, Some(&self.password))
                .send()
                .await?
                .error_for_status()?;
            println!("Removed NTP server {} from the reader", old.server);
        }

        if sync_now || !servers.iter().any(|s| s.server == our_ip) {
            self.client
                .post(self.url(&format!("{NTP_PATH}/servers")))
                .basic_auth(&self.user, Some(&self.password))
                .header(CONTENT_TYPE, "application/json")
                .body(json!({ "server": our_ip }).to_string())
                .send()
                .await?
                .error_for_status()?;
        }

        self.client
            .put(self.url(NTP_PATH))
            .basic_auth(&self.user, Some(&self.password))
            .header(CONTENT_TYPE, "application/json")
            .body(json!({ "active": true }).to_string())
            .send()
            .await?
            .error_for_status()?;
        println!("Reader is set to sync its clock from {our_ip}");
        Ok(())
    }

    async fn local_ip(&self) -> Result<IpAddr, Box<dyn Error + Send + Sync>> {
        let url = Url::parse(&self.base_url)?;
        let host = url.host_str().ok_or("READER_URL has no host")?;
        let port = url
            .port_or_known_default()
            .ok_or("READER_URL has no port")?;
        let reader_addr = lookup_host((host, port))
            .await?
            .find(SocketAddr::is_ipv4)
            .ok_or("the reader has no IPv4 address")?;

        for interface in if_addrs::get_if_addrs()? {
            let ip = interface.ip();
            if ip.is_ipv4() && !ip.is_loopback() && can_connect(ip, reader_addr).await {
                return Ok(ip);
            }
        }
        Err("no network address on this computer can reach the reader".into())
    }
}

async fn can_connect(from: IpAddr, to: SocketAddr) -> bool {
    let Ok(socket) = TcpSocket::new_v4() else {
        return false;
    };
    socket.bind(SocketAddr::new(from, 0)).is_ok()
        && matches!(timeout(PROBE_TIMEOUT, socket.connect(to)).await, Ok(Ok(_)))
}

fn next_line(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let end = buffer.iter().position(|&byte| byte == b'\n')?;
    Some(buffer.drain(..=end).collect())
}

fn handle_event(event: Event, filter: &mut PassFilter, writer: &mut PassWriter) {
    match event.kind {
        EventKind::TagInventory { read } => {
            if let Some(epc) = read.epc_hex {
                writer.add(filter.add_read(
                    event.timestamp,
                    epc,
                    read.antenna_port,
                    read.peak_rssi_cdbm,
                ));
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
