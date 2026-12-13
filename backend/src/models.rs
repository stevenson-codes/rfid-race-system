//! The data types: what the R700 sends us, and the cleaned-up `TagRead` the
//! rest of the app works with.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// One JSON object from the reader's HTTP stream, for example:
///
/// ```json
/// {"timestamp":"2026-12-05T18:30:00.123Z","hostname":"impinj-01-23-45",
///  "eventType":"tagInventory","tagInventoryEvent":{"epcHex":"7EDA...","antennaPort":1}}
/// ```
///
/// The stream carries several kinds of events. `event_type` says which kind,
/// and only the matching `..._event` field is filled in. Fields we don't list
/// here are ignored by serde.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")] // JSON `eventType` <-> Rust `event_type`
pub struct ReaderEvent {
    pub timestamp: Option<DateTime<Utc>>,
    pub hostname: Option<String>,
    #[serde(default)] // missing -> empty string instead of a parse error
    pub event_type: String,
    pub tag_inventory_event: Option<TagInventoryEvent>,
}

/// The `tagInventoryEvent` part of a tag read. Which fields the reader
/// includes depends on the inventory preset's settings, so they're all optional.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInventoryEvent {
    /// The EPC encoded as base64. Only used if `epc_hex` is missing.
    pub epc: Option<String>,
    pub epc_hex: Option<String>,
    pub antenna_port: Option<u8>,
    pub antenna_name: Option<String>,
    /// Signal strength in hundredths of a dBm: -5200 means -52 dBm.
    pub peak_rssi_cdbm: Option<i32>,
    pub last_seen_time: Option<DateTime<Utc>>,
}

/// A single tag read, cleaned up and ready for the rest of the app.
/// `Serialize` lets axum send it as JSON; `Clone` lets us copy it into both
/// the recent-reads list and the live stream.
#[derive(Debug, Clone, Serialize)]
pub struct TagRead {
    /// The tag's ID as uppercase hex, e.g. "7EDA9038051002710002C0AE".
    pub epc: String,
    pub antenna_port: Option<u8>,
    pub antenna_name: Option<String>,
    pub peak_rssi_cdbm: Option<i32>,
    pub seen_at: DateTime<Utc>,
    /// The reader's hostname, so reads from several readers can be told apart.
    pub reader: Option<String>,
}

impl TagRead {
    /// Turns a reader event into a `TagRead`.
    /// Returns `None` for events that aren't tag reads, and for tag reads with no EPC.
    pub fn from_event(event: ReaderEvent) -> Option<TagRead> {
        if event.event_type != "tagInventory" {
            return None;
        }
        // `?` on an Option: if it's None, return None from this function.
        let tag = event.tag_inventory_event?;

        let epc = match tag.epc_hex {
            Some(hex) => hex.to_uppercase(),
            None => base64_to_hex(&tag.epc?)?,
        };

        Some(TagRead {
            epc,
            antenna_port: tag.antenna_port,
            antenna_name: tag.antenna_name,
            peak_rssi_cdbm: tag.peak_rssi_cdbm,
            // Prefer the tag's own time, then the event's, then "now".
            seen_at: tag
                .last_seen_time
                .or(event.timestamp)
                .unwrap_or_else(Utc::now),
            reader: event.hostname,
        })
    }
}

/// "ftqQOAUQAnEAAsCu" -> "7EDA9038051002710002C0AE". `None` if it isn't valid base64.
fn base64_to_hex(text: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text)
        .ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02X}")).collect())
}

// Tests live next to the code they test. `cfg(test)` means this module is only
// compiled for `cargo test`, not into the real program.
#[cfg(test)]
mod tests {
    use super::*; // everything from the file above

    fn parse(json: &str) -> Option<TagRead> {
        let event: ReaderEvent = serde_json::from_str(json).expect("test JSON should parse");
        TagRead::from_event(event)
    }

    #[test]
    fn parses_a_tag_inventory_event() {
        let read = parse(
            r#"{
                "timestamp": "2026-12-05T18:30:00.123Z",
                "hostname": "impinj-01-23-45",
                "eventType": "tagInventory",
                "tagInventoryEvent": {
                    "epc": "ftqQOAUQAnEAAsCu",
                    "epcHex": "7EDA9038051002710002C0AE",
                    "antennaPort": 1,
                    "antennaName": "ANTENNA-NAME",
                    "peakRssiCdbm": -5200,
                    "frequency": 927250,
                    "transmitPowerCdbm": 3000,
                    "lastSeenTime": "2026-12-05T18:30:00.120Z"
                }
            }"#,
        )
        .expect("should be a tag read");

        assert_eq!(read.epc, "7EDA9038051002710002C0AE");
        assert_eq!(read.antenna_port, Some(1));
        assert_eq!(read.peak_rssi_cdbm, Some(-5200));
        assert_eq!(read.reader.as_deref(), Some("impinj-01-23-45"));
        assert_eq!(read.seen_at.to_rfc3339(), "2026-12-05T18:30:00.120+00:00");
    }

    #[test]
    fn falls_back_to_base64_epc() {
        let read = parse(
            r#"{"eventType": "tagInventory", "tagInventoryEvent": {"epc": "ftqQOAUQAnEAAsCu"}}"#,
        )
        .expect("should be a tag read");

        assert_eq!(read.epc, "7EDA9038051002710002C0AE");
    }

    #[test]
    fn ignores_other_event_types() {
        assert!(parse(r#"{"eventType": "inventoryStatus"}"#).is_none());
    }

    #[test]
    fn ignores_tag_reads_without_an_epc() {
        assert!(parse(r#"{"eventType": "tagInventory", "tagInventoryEvent": {"antennaPort": 2}}"#).is_none());
    }
}
