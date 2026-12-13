//! Connects to the R700's HTTP stream, turns each line into a `TagRead`, and
//! reconnects whenever the connection drops.

use std::error::Error;
use std::fmt;
use std::time::Duration;

use reqwest::StatusCode;
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tracing::{debug, info, warn};

use crate::config::Config;
use crate::models::{ReaderEvent, TagRead};

/// Wait this long before the first reconnect attempt...
const MIN_BACKOFF: Duration = Duration::from_secs(1);
/// ...doubling after each failure, up to this.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum ReaderError {
    /// Network trouble: couldn't connect, TLS failed, connection reset...
    Http(reqwest::Error),
    /// The reader answered, but not with 200 OK (e.g. 401 = wrong password).
    Status(StatusCode),
    /// The reader closed the stream normally.
    StreamEnded,
}

impl fmt::Display for ReaderError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ReaderError::Http(e) => {
                // reqwest's own message is vague ("error sending request"), so
                // also print the chain of underlying causes (DNS, TLS, ...).
                write!(f, "{e}")?;
                let mut cause = e.source();
                while let Some(inner) = cause {
                    write!(f, ": {inner}")?;
                    cause = inner.source();
                }
                Ok(())
            }
            ReaderError::Status(StatusCode::UNAUTHORIZED) => {
                write!(f, "reader rejected the username/password (401)")
            }
            ReaderError::Status(status) => write!(f, "reader responded with {status}"),
            ReaderError::StreamEnded => write!(f, "reader closed the stream"),
        }
    }
}

impl From<reqwest::Error> for ReaderError {
    fn from(e: reqwest::Error) -> Self {
        ReaderError::Http(e)
    }
}

pub struct Reader {
    client: reqwest::Client,
    stream_url: String,
    username: String,
    password: String,
}

impl Reader {
    pub fn new(config: &Config) -> Result<Reader, ReaderError> {
        let client = reqwest::Client::builder()
            // The R700 uses a self-signed HTTPS certificate, which would
            // normally be rejected. This client only ever talks to the reader.
            .danger_accept_invalid_certs(true)
            .connect_timeout(Duration::from_secs(5))
            // Lets the OS notice a reader that vanished (unplugged, powered off)
            // instead of waiting on a dead connection forever.
            .tcp_keepalive(Duration::from_secs(15))
            .build()?;

        Ok(Reader {
            client,
            stream_url: config.stream_url(),
            username: config.reader_username.clone(),
            password: config.reader_password.clone(),
        })
    }

    /// Runs forever: connect, read until the stream breaks, wait, repeat.
    /// Every tag read is sent into `reads`.
    pub async fn run(self, reads: broadcast::Sender<TagRead>) {
        let mut backoff = MIN_BACKOFF;

        loop {
            info!(url = %self.stream_url, "connecting to reader");

            match self.connect().await {
                Ok(response) => {
                    info!("connected, waiting for tag reads");
                    backoff = MIN_BACKOFF; // a good connection resets the wait
                    let reason = read_stream(response, &reads).await;
                    warn!("stream stopped: {reason}");
                }
                Err(e) => warn!("could not connect: {e}"),
            }

            info!("reconnecting in {}s", backoff.as_secs());
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    async fn connect(&self) -> Result<reqwest::Response, ReaderError> {
        let response = self
            .client
            .get(&self.stream_url)
            .basic_auth(&self.username, Some(&self.password))
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(ReaderError::Status(response.status()));
        }
        Ok(response)
    }
}

/// Reads the open stream until it ends or fails, and returns why it stopped.
///
/// Data arrives in chunks that don't line up with lines: one chunk may hold
/// half a line, or three and a bit. So chunks are collected in `buffer`, and
/// only complete lines (ending in '\n') are taken out and parsed.
async fn read_stream(response: reqwest::Response, reads: &broadcast::Sender<TagRead>) -> ReaderError {
    let mut chunks = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();

    while let Some(chunk) = chunks.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(e) => return ReaderError::Http(e),
        };
        buffer.extend_from_slice(&chunk);

        for line in take_complete_lines(&mut buffer) {
            handle_line(&line, reads);
        }
    }

    ReaderError::StreamEnded
}

/// Removes every complete line from the front of `buffer` and returns them.
/// A trailing partial line stays in `buffer` until the rest of it arrives.
fn take_complete_lines(buffer: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    while let Some(newline) = buffer.iter().position(|&byte| byte == b'\n') {
        // `drain(..=newline)` removes bytes 0..=newline from the buffer and
        // gives them to us; `collect` puts them in a new Vec.
        let line: Vec<u8> = buffer.drain(..=newline).collect();
        lines.push(line);
    }
    lines
}

/// Parses one line and, if it's a tag read, sends it on. Bad lines are logged
/// and skipped: one garbled line shouldn't drop the whole connection.
fn handle_line(line: &[u8], reads: &broadcast::Sender<TagRead>) {
    let line = line.trim_ascii();
    if line.is_empty() {
        return;
    }

    match serde_json::from_slice::<ReaderEvent>(line) {
        Ok(event) => {
            if let Some(read) = TagRead::from_event(event) {
                debug!(epc = %read.epc, antenna = ?read.antenna_port, "tag read");
                // `send` only fails when nobody is listening, which is fine.
                let _ = reads.send(read);
            }
        }
        Err(e) => warn!(
            error = %e,
            line = %String::from_utf8_lossy(line),
            "skipping a line that isn't a valid reader event"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_partial_lines_until_they_are_complete() {
        let mut buffer = b"{\"a\":1}\n{\"b\":".to_vec();
        let lines = take_complete_lines(&mut buffer);
        assert_eq!(lines, vec![b"{\"a\":1}\n".to_vec()]);
        assert_eq!(buffer, b"{\"b\":"); // waiting for the rest

        buffer.extend_from_slice(b"2}\n");
        let lines = take_complete_lines(&mut buffer);
        assert_eq!(lines, vec![b"{\"b\":2}\n".to_vec()]);
        assert!(buffer.is_empty());
    }

    #[test]
    fn takes_several_lines_from_one_chunk() {
        let mut buffer = b"one\ntwo\nthree\n".to_vec();
        assert_eq!(take_complete_lines(&mut buffer).len(), 3);
        assert!(buffer.is_empty());
    }
}
