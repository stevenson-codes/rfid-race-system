use base64::{
    Engine,
    alphabet::URL_SAFE,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;

const EPC_BASE64: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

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
        tag: TagRead,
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
    pub epc: String,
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

pub fn epc_to_hex(epc: &str) -> Option<String> {
    let bytes = EPC_BASE64.decode(epc).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tag_read() {
        let line = r#"{"timestamp":"2026-12-23T21:45:26.335147730Z","eventType":"tagInventory","tagInventoryEvent":{"epc":"AAAAAAAAAAAAAJCQ","antennaPort":1,"peakRssiCdbm":-5350,"frequency":918750,"transmitPowerCdbm":3300}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let EventKind::TagInventory { tag } = event.kind else {
            panic!("expected a tag read, got {:?}", event.kind);
        };
        assert_eq!(tag.epc, "AAAAAAAAAAAAAJCQ");
        assert_eq!(tag.antenna_port, 1);
        assert_eq!(tag.peak_rssi_cdbm, -5350);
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
    fn unknown_event_types_are_kept_as_other() {
        let line = r#"{"timestamp":"2026-12-23T21:53:02.478406600Z","eventType":"gpiTransition","gpiTransitionEvent":{"gpi":1}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        assert!(matches!(event.kind, EventKind::Other));
    }

    #[test]
    fn decodes_epcs_with_and_without_padding() {
        assert_eq!(
            epc_to_hex("AAAAAAAAAAAAAJCQ").unwrap(),
            "000000000000000000009090"
        );
        assert_eq!(
            epc_to_hex("y2K2J9k-Aryt4iHobCziew==").unwrap(),
            "cb62b627d93e02bcade221e86c2ce27b"
        );
        assert_eq!(epc_to_hex("VDQXzg==").unwrap(), "543417ce");
        assert_eq!(epc_to_hex("VDQXzg").unwrap(), "543417ce");
        assert!(epc_to_hex("not base64!").is_none());
    }
}
