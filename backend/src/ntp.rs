use std::io;

use chrono::{DateTime, Utc};
use tokio::net::UdpSocket;

const NTP_PORT: u16 = 123;
const PACKET_SIZE: usize = 48;
const UNIX_TO_NTP_SECONDS: i64 = 2_208_988_800;
const CLIENT_MODE: u8 = 3;
const SERVER_MODE: u8 = 4;
const LOCAL_CLOCK_STRATUM: u8 = 10;
const PRECISION: i8 = -20;

pub async fn serve() -> io::Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", NTP_PORT)).await?;
    println!("NTP server listening on port {NTP_PORT}");

    let mut buffer = [0; 1024];
    loop {
        let (size, client) = match socket.recv_from(&mut buffer).await {
            Ok(received) => received,
            Err(err) => {
                println!("Could not receive NTP request: {err}");
                continue;
            }
        };
        let received_at = Utc::now();
        if let Some(reply) = build_reply(&buffer[..size], received_at, Utc::now())
            && let Err(err) = socket.send_to(&reply, client).await
        {
            println!("Could not answer NTP request from {client}: {err}");
        }
    }
}

fn build_reply(
    request: &[u8],
    received_at: DateTime<Utc>,
    sent_at: DateTime<Utc>,
) -> Option<[u8; PACKET_SIZE]> {
    if request.len() < PACKET_SIZE || request[0] & 0b111 != CLIENT_MODE {
        return None;
    }
    let version = request[0] & 0b0011_1000;

    let mut reply = [0; PACKET_SIZE];
    reply[0] = version | SERVER_MODE;
    reply[1] = LOCAL_CLOCK_STRATUM;
    reply[2] = request[2];
    reply[3] = PRECISION.to_be_bytes()[0];
    reply[12..16].copy_from_slice(b"LOCL");
    reply[16..24].copy_from_slice(&ntp_timestamp(received_at));
    reply[24..32].copy_from_slice(&request[40..48]);
    reply[32..40].copy_from_slice(&ntp_timestamp(received_at));
    reply[40..48].copy_from_slice(&ntp_timestamp(sent_at));
    Some(reply)
}

fn ntp_timestamp(time: DateTime<Utc>) -> [u8; 8] {
    let seconds = (time.timestamp() + UNIX_TO_NTP_SECONDS) as u64 & 0xFFFF_FFFF;
    let fraction = (u64::from(time.timestamp_subsec_nanos()) << 32) / 1_000_000_000;
    (seconds << 32 | fraction).to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_counts_seconds_from_1900_and_a_binary_fraction() {
        let time = DateTime::from_timestamp(0, 500_000_000).unwrap();
        assert_eq!(ntp_timestamp(time), [0x83, 0xAA, 0x7E, 0x80, 0x80, 0, 0, 0]);
    }

    #[test]
    fn reply_echoes_the_request_time_and_carries_ours() {
        let mut request = [0; PACKET_SIZE];
        request[0] = 0b0010_0011;
        request[40..48].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let received_at = DateTime::from_timestamp(1_000, 0).unwrap();
        let sent_at = DateTime::from_timestamp(1_001, 0).unwrap();

        let reply = build_reply(&request, received_at, sent_at).unwrap();

        assert_eq!(reply[0], 0b0010_0100);
        assert_eq!(reply[24..32], [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(reply[32..40], ntp_timestamp(received_at));
        assert_eq!(reply[40..48], ntp_timestamp(sent_at));
    }

    #[test]
    fn short_packets_and_other_modes_get_no_reply() {
        let now = Utc::now();
        assert_eq!(build_reply(&[0b0010_0011; 47], now, now), None);
        assert_eq!(build_reply(&[0b0010_0100; PACKET_SIZE], now, now), None);
    }
}
