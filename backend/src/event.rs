use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Event {
    pub timestamp: DateTime<Utc>,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "eventType", rename_all = "camelCase")]
pub enum EventKind {
    TagInventory {
        #[serde(rename = "tagInventoryEvent")]
        read: TagRead,
    },
    InventoryStatus {
        #[serde(rename = "inventoryStatusEvent")]
        status: InventoryStatus,
    },
    Overflow {
        #[serde(rename = "overflowEvent")]
        overflow: Overflow,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRead {
    pub epc_hex: Option<String>,
    pub antenna_port: i64,
    pub peak_rssi_cdbm: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStatus {
    pub inventory_status: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overflow {
    pub events_purged: u64,
    pub first_event_timestamp: DateTime<Utc>,
    pub last_event_timestamp: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tag_read() {
        let line = r#"{"timestamp":"2026-12-23T21:45:26.335147730Z","eventType":"tagInventory","tagInventoryEvent":{"epcHex":"000000000000000000009090","antennaPort":1,"peakRssiCdbm":-5350}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let EventKind::TagInventory { read } = event.kind else {
            panic!("expected a tag read, got {:?}", event.kind);
        };
        assert_eq!(
            event.timestamp.to_rfc3339(),
            "2026-12-23T21:45:26.335147730+00:00"
        );
        assert_eq!(read.epc_hex.as_deref(), Some("000000000000000000009090"));
        assert_eq!(read.antenna_port, 1);
        assert_eq!(read.peak_rssi_cdbm, -5350);
    }

    #[test]
    fn parses_status_and_overflow() {
        let status = r#"{"timestamp":"2026-12-23T21:53:02.478406600Z","eventType":"inventoryStatus","inventoryStatusEvent":{"inventoryStatus":"idle"}}"#;
        let event: Event = serde_json::from_str(status).unwrap();
        assert!(
            matches!(event.kind, EventKind::InventoryStatus { status } if status.inventory_status == "idle")
        );

        let overflow = r#"{"timestamp":"2026-12-23T21:54:47.992374585Z","eventType":"overflow","overflowEvent":{"firstEventTimestamp":"2026-12-23T21:52:31.970173075Z","lastEventTimestamp":"2026-12-23T21:54:42.281389435Z","eventsPurged":10265,"eventsRemaining":1000}}"#;
        let event: Event = serde_json::from_str(overflow).unwrap();
        assert!(
            matches!(event.kind, EventKind::Overflow { overflow } if overflow.events_purged == 10265)
        );
    }

    #[test]
    fn unknown_event_types_become_other() {
        let line = r#"{"timestamp":"2026-12-23T21:53:02.478406600Z","eventType":"gpiTransition","gpiTransitionEvent":{"gpi":1}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        assert!(matches!(event.kind, EventKind::Other));
    }

    #[test]
    fn reads_without_epc_hex_still_parse() {
        let line = r#"{"timestamp":"2026-12-23T21:45:26.335147730Z","eventType":"tagInventory","tagInventoryEvent":{"epc":"AAAAAAAAAAAAAJCQ","antennaPort":1,"peakRssiCdbm":-5350,"frequency":918750,"transmitPowerCdbm":3300}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        assert!(matches!(event.kind, EventKind::TagInventory { read } if read.epc_hex.is_none()));
    }
}
