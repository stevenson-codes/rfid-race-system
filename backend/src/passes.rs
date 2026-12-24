use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

pub const PASS_GAP: TimeDelta = TimeDelta::seconds(2);
pub const PASS_MAX: TimeDelta = TimeDelta::seconds(10);

pub type TagKey = (String, i64);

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
    open: HashMap<TagKey, Pass>,
    stored_until: HashMap<TagKey, DateTime<Utc>>,
}

impl PassFilter {
    pub fn new(stored_until: HashMap<TagKey, DateTime<Utc>>) -> PassFilter {
        PassFilter {
            open: HashMap::new(),
            stored_until,
        }
    }

    pub fn add(
        &mut self,
        time: DateTime<Utc>,
        epc: String,
        antenna: i64,
        rssi_cdbm: i64,
    ) -> Vec<Pass> {
        let mut closed = self.close_quiet(time);
        let key = (epc, antenna);

        if self
            .stored_until
            .get(&key)
            .is_some_and(|&until| time <= until)
        {
            return closed;
        }

        if let Some(pass) = self.open.get(&key)
            && time - pass.first_seen >= PASS_MAX
        {
            closed.extend(self.close(&key));
        }

        match self.open.get_mut(&key) {
            Some(pass) => {
                pass.last_seen = time;
                pass.read_count += 1;
                if rssi_cdbm > pass.peak_rssi_cdbm {
                    pass.peak_rssi_cdbm = rssi_cdbm;
                    pass.peak_time = time;
                }
            }
            None => {
                let pass = Pass {
                    epc: key.0.clone(),
                    antenna: key.1,
                    first_seen: time,
                    last_seen: time,
                    peak_time: time,
                    peak_rssi_cdbm: rssi_cdbm,
                    read_count: 1,
                };
                self.open.insert(key, pass);
            }
        }
        closed
    }

    pub fn close_all(&mut self) -> Vec<Pass> {
        let keys: Vec<TagKey> = self.open.keys().cloned().collect();
        self.close_keys(keys)
    }

    pub fn discard_open(&mut self) {
        self.open.clear();
    }

    fn close_quiet(&mut self, now: DateTime<Utc>) -> Vec<Pass> {
        let keys: Vec<TagKey> = self
            .open
            .iter()
            .filter(|(_, pass)| now - pass.last_seen > PASS_GAP)
            .map(|(key, _)| key.clone())
            .collect();
        self.close_keys(keys)
    }

    fn close_keys(&mut self, keys: Vec<TagKey>) -> Vec<Pass> {
        let mut closed: Vec<Pass> = keys.iter().filter_map(|key| self.close(key)).collect();
        closed.sort_by_key(|pass| pass.first_seen);
        closed
    }

    fn close(&mut self, key: &TagKey) -> Option<Pass> {
        let pass = self.open.remove(key)?;
        self.stored_until.insert(key.clone(), pass.last_seen);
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
        assert!(f.add(at(0), "a".into(), 1, -7000).is_empty());
        assert!(f.add(at(100), "a".into(), 1, -5000).is_empty());
        assert!(f.add(at(200), "a".into(), 1, -6000).is_empty());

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
        f.add(at(0), "a".into(), 1, -5000);
        f.add(at(100), "a".into(), 1, -5000);
        assert_eq!(f.close_all()[0].peak_time, at(0));
    }

    #[test]
    fn a_silence_longer_than_the_gap_closes_the_pass() {
        let mut f = filter();
        f.add(at(0), "a".into(), 1, -5000);
        assert!(f.add(at(2000), "b".into(), 1, -5000).is_empty());

        let closed = f.add(at(2001), "b".into(), 1, -5000);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].epc, "a");

        let next = f.add(at(2500), "a".into(), 1, -5000);
        assert!(next.is_empty());
        assert_eq!(f.close_all().len(), 2);
    }

    #[test]
    fn a_tag_that_stays_in_range_gets_a_row_every_pass_max() {
        let mut f = filter();
        let mut closed = Vec::new();
        for i in 0..=250 {
            closed.extend(f.add(at(i * 100), "a".into(), 1, -5000));
        }
        assert_eq!(closed.len(), 2);
        assert_eq!(closed[0].first_seen, at(0));
        assert_eq!(closed[0].last_seen, at(9_900));
        assert_eq!(closed[0].read_count, 100);
        assert_eq!(closed[1].first_seen, at(10_000));
    }

    #[test]
    fn antennas_are_separate_passes() {
        let mut f = filter();
        f.add(at(0), "a".into(), 1, -5000);
        f.add(at(10), "a".into(), 2, -6000);
        assert_eq!(f.close_all().len(), 2);
    }

    #[test]
    fn skips_reads_already_stored() {
        let stored = HashMap::from([(("a".to_string(), 1), at(1000))]);
        let mut f = PassFilter::new(stored);
        f.add(at(500), "a".into(), 1, -4000);
        f.add(at(1000), "a".into(), 1, -4000);
        f.add(at(1500), "a".into(), 1, -6000);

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
            stored.extend(reconnected.add(at(t), epc.into(), 1, rssi(t)));
        }
        assert_eq!(stored.len(), 1);
        reconnected.discard_open();
        for &(t, epc) in &reads {
            stored.extend(reconnected.add(at(t), epc.into(), 1, rssi(t)));
        }
        stored.extend(reconnected.close_all());

        let mut once = filter();
        let mut expected = Vec::new();
        for &(t, epc) in &reads {
            expected.extend(once.add(at(t), epc.into(), 1, rssi(t)));
        }
        expected.extend(once.close_all());

        assert_eq!(expected.len(), 3);
        stored.sort_by_key(|p| (p.first_seen, p.epc.clone()));
        expected.sort_by_key(|p| (p.first_seen, p.epc.clone()));
        assert_eq!(stored, expected);
    }
}
