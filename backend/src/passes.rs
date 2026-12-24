use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

pub const PASS_GAP: TimeDelta = TimeDelta::seconds(2);
pub const PASS_MAX: TimeDelta = TimeDelta::seconds(10);

#[derive(Debug, Clone, PartialEq)]
pub struct Pass {
    pub epc: String,
    pub antenna: i64,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub peak_time: DateTime<Utc>,
    pub peak_rssi_cdbm: i64,
    pub read_count: i64,
}

pub struct PassFilter {
    curr_open: HashMap<String, Pass>,
    last_closed: HashMap<String, DateTime<Utc>>,
}

impl PassFilter {
    pub fn new(last_closed: HashMap<String, DateTime<Utc>>) -> PassFilter {
        PassFilter {
            curr_open: HashMap::new(),
            last_closed,
        }
    }

    pub fn add_read(
        &mut self,
        read_time: DateTime<Utc>,
        epc: String,
        antenna: i64,
        rssi_cdbm: i64,
    ) -> Vec<Pass> {
        let mut closed = self.close_inactive(read_time);

        if self
            .last_closed
            .get(&epc)
            .is_some_and(|&last_seen| read_time <= last_seen)
        {
            return closed;
        }

        if let Some(pass) = self.curr_open.get(&epc)
            && read_time - pass.first_seen >= PASS_MAX
        {
            closed.extend(self.close_pass(&epc));
        }

        match self.curr_open.get_mut(&epc) {
            Some(pass) => {
                pass.last_seen = read_time;
                pass.read_count += 1;
                if rssi_cdbm > pass.peak_rssi_cdbm {
                    pass.peak_rssi_cdbm = rssi_cdbm;
                    pass.peak_time = read_time;
                    pass.antenna = antenna;
                }
            }
            None => {
                let new_pass = Pass {
                    epc: epc.clone(),
                    antenna,
                    first_seen: read_time,
                    last_seen: read_time,
                    peak_time: read_time,
                    peak_rssi_cdbm: rssi_cdbm,
                    read_count: 1,
                };
                self.curr_open.insert(epc, new_pass);
            }
        }
        closed
    }

    pub fn close_all(&mut self) -> Vec<Pass> {
        let epcs: Vec<String> = self.curr_open.keys().cloned().collect();
        self.close_passes(epcs)
    }

    pub fn discard_open(&mut self) {
        self.curr_open.clear();
    }

    fn close_inactive(&mut self, now: DateTime<Utc>) -> Vec<Pass> {
        let epcs: Vec<String> = self
            .curr_open
            .iter()
            .filter(|(_, pass)| now - pass.last_seen > PASS_GAP)
            .map(|(epc, _)| epc.clone())
            .collect();
        self.close_passes(epcs)
    }

    fn close_passes(&mut self, epcs: Vec<String>) -> Vec<Pass> {
        let mut closed: Vec<Pass> = epcs.iter().filter_map(|epc| self.close_pass(epc)).collect();
        closed.sort_by_key(|pass| pass.first_seen);
        closed
    }

    fn close_pass(&mut self, epc: &str) -> Option<Pass> {
        let pass = self.curr_open.remove(epc)?;
        self.last_closed.insert(epc.to_string(), pass.last_seen);
        Some(pass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: i64) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(1_766_530_000_000 + millis).unwrap()
    }

    fn filter() -> PassFilter {
        PassFilter::new(HashMap::new())
    }

    #[test]
    fn keeps_the_strongest_read_of_a_pass() {
        let mut f = filter();
        assert!(f.add_read(at(0), "a".into(), 1, -7000).is_empty());
        assert!(f.add_read(at(100), "a".into(), 1, -5000).is_empty());
        assert!(f.add_read(at(200), "a".into(), 1, -6000).is_empty());

        let closed = f.close_all();
        assert_eq!(
            closed,
            vec![Pass {
                epc: "a".into(),
                antenna: 1,
                first_seen: at(0),
                last_seen: at(200),
                peak_time: at(100),
                peak_rssi_cdbm: -5000,
                read_count: 3,
            }]
        );
    }

    #[test]
    fn equal_strength_keeps_the_earlier_read() {
        let mut f = filter();
        f.add_read(at(0), "a".into(), 1, -5000);
        f.add_read(at(100), "a".into(), 1, -5000);
        assert_eq!(f.close_all()[0].peak_time, at(0));
    }

    #[test]
    fn a_silence_longer_than_the_gap_closes_the_pass() {
        let mut f = filter();
        f.add_read(at(0), "a".into(), 1, -5000);
        assert!(f.add_read(at(2000), "b".into(), 1, -5000).is_empty());

        let closed = f.add_read(at(2001), "b".into(), 1, -5000);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].epc, "a");

        let next = f.add_read(at(2500), "a".into(), 1, -5000);
        assert!(next.is_empty());
        assert_eq!(f.close_all().len(), 2);
    }

    #[test]
    fn a_tag_that_stays_in_range_gets_a_row_every_pass_max() {
        let mut f = filter();
        let mut closed = Vec::new();
        for i in 0..=250 {
            closed.extend(f.add_read(at(i * 100), "a".into(), 1, -5000));
        }
        assert_eq!(closed.len(), 2);
        assert_eq!(closed[0].first_seen, at(0));
        assert_eq!(closed[0].last_seen, at(9_900));
        assert_eq!(closed[0].read_count, 100);
        assert_eq!(closed[1].first_seen, at(10_000));
    }

    #[test]
    fn reads_from_two_antennas_are_one_pass() {
        let mut f = filter();
        f.add_read(at(0), "a".into(), 1, -6000);
        f.add_read(at(10), "a".into(), 2, -5000);
        f.add_read(at(20), "a".into(), 1, -5500);

        let closed = f.close_all();
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].read_count, 3);
        assert_eq!(closed[0].antenna, 2);
        assert_eq!(closed[0].peak_time, at(10));
    }

    #[test]
    fn skips_reads_already_stored() {
        let stored = HashMap::from([("a".to_string(), at(1000))]);
        let mut f = PassFilter::new(stored);
        f.add_read(at(500), "a".into(), 1, -4000);
        f.add_read(at(1000), "a".into(), 1, -4000);
        f.add_read(at(1500), "a".into(), 1, -6000);

        let closed = f.close_all();
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].first_seen, at(1500));
        assert_eq!(closed[0].read_count, 1);
    }

    #[test]
    fn replaying_after_a_reconnect_gives_the_same_passes() {
        let mut reads: Vec<(i64, &str)> = Vec::new();
        reads.extend((0..=10).map(|i| (i * 300, "a")));
        reads.extend((0..=10).map(|i| (6000 + i * 300, "b")));
        reads.extend((1..=10).map(|i| (9000 + i * 300, "a")));
        let rssi = |t: i64| -5000 - t % 700;

        let mut reconnected = filter();
        let mut stored = Vec::new();
        for &(t, epc) in &reads[..16] {
            stored.extend(reconnected.add_read(at(t), epc.into(), 1, rssi(t)));
        }
        assert_eq!(stored.len(), 1);
        reconnected.discard_open();
        for &(t, epc) in &reads {
            stored.extend(reconnected.add_read(at(t), epc.into(), 1, rssi(t)));
        }
        stored.extend(reconnected.close_all());

        let mut once = filter();
        let mut expected = Vec::new();
        for &(t, epc) in &reads {
            expected.extend(once.add_read(at(t), epc.into(), 1, rssi(t)));
        }
        expected.extend(once.close_all());

        assert_eq!(expected.len(), 3);
        stored.sort_by_key(|p| (p.first_seen, p.epc.clone()));
        expected.sort_by_key(|p| (p.first_seen, p.epc.clone()));
        assert_eq!(stored, expected);
    }
}
