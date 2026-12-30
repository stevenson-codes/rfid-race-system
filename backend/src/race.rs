use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::passes::Pass;

pub const RACE_LAPS: f64 = 12.5;
const FIRST_LAP: f64 = 0.5;
const FINISH_CROSSING: usize = 13;

const MIN_FIRST_LAP: TimeDelta = TimeDelta::seconds(20);
const MIN_LAP: TimeDelta = TimeDelta::seconds(40);
const CROSSING_WINDOW: TimeDelta = TimeDelta::seconds(10);
const MIN_AWAY: TimeDelta = TimeDelta::seconds(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, FromRow)]
pub struct Bib {
    pub bib: i64,
    pub epc: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Lap {
    pub lap: f64,
    pub elapsed_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct RunnerResult {
    #[serde(flatten)]
    pub bib: Bib,
    pub finished: bool,
    pub laps: Vec<Lap>,
}

impl Bib {
    pub fn cleaned(self) -> Result<Bib, &'static str> {
        let epc = self.epc.trim().to_uppercase();
        if self.bib < 1 {
            return Err("Bib must be 1 or higher");
        }
        if epc.is_empty() || !epc.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Tag must be hex (0-9 and A-F)");
        }
        Ok(Bib {
            bib: self.bib,
            epc,
            name: self.name.trim().to_string(),
        })
    }
}

pub fn standings(
    bibs: Vec<Bib>,
    passes: &[Pass],
    started_at: Option<DateTime<Utc>>,
) -> Vec<RunnerResult> {
    let mut by_tag: HashMap<&str, Vec<&Pass>> = HashMap::new();
    for pass in passes {
        by_tag.entry(&pass.epc).or_default().push(pass);
    }

    let mut results: Vec<RunnerResult> = bibs
        .into_iter()
        .map(|bib| {
            let laps = match (started_at, by_tag.get(bib.epc.as_str())) {
                (Some(started_at), Some(passes)) => count_laps(passes, started_at),
                _ => Vec::new(),
            };
            RunnerResult {
                bib,
                finished: laps.len() == FINISH_CROSSING,
                laps,
            }
        })
        .collect();

    results.sort_by_key(|result| {
        let elapsed_ms = result.laps.last().map(|lap| lap.elapsed_ms);
        (Reverse(result.laps.len()), elapsed_ms, result.bib.bib)
    });
    results
}

fn count_laps(passes: &[&Pass], started_at: DateTime<Utc>) -> Vec<Lap> {
    find_crossings(passes, started_at)
        .iter()
        .take(FINISH_CROSSING)
        .enumerate()
        .map(|(i, crossing)| Lap {
            lap: FIRST_LAP + i as f64,
            elapsed_ms: (crossing.peak_time - started_at).num_milliseconds(),
        })
        .collect()
}

fn find_crossings<'a>(passes: &[&'a Pass], started_at: DateTime<Utc>) -> Vec<&'a Pass> {
    let mut crossings: Vec<&Pass> = Vec::new();
    let mut crossing_began: Option<DateTime<Utc>> = None;
    let mut last_seen: Option<DateTime<Utc>> = None;

    for &pass in passes {
        let was_away = last_seen.is_none_or(|seen| pass.first_seen - seen >= MIN_AWAY);
        last_seen = Some(pass.last_seen);

        if pass.peak_time - started_at < MIN_FIRST_LAP {
            continue;
        }

        let since_began = crossing_began.map(|began| pass.first_seen - began);
        if since_began.is_some_and(|since| since < CROSSING_WINDOW) {
            if let Some(strongest) = crossings.last_mut()
                && pass.peak_rssi_cdbm > strongest.peak_rssi_cdbm
            {
                *strongest = pass;
            }
        } else if was_away && since_began.is_none_or(|since| since >= MIN_LAP) {
            crossings.push(pass);
            crossing_began = Some(pass.first_seen);
        }
    }
    crossings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_000_000 + seconds, 0).unwrap()
    }

    fn pass(epc: &str, first: i64, last: i64, rssi: i64) -> Pass {
        Pass {
            epc: epc.into(),
            antenna: 1,
            first_seen: at(first),
            last_seen: at(last),
            peak_time: at(first),
            peak_rssi_cdbm: rssi,
            read_count: 1,
        }
    }

    fn bib(bib: i64, epc: &str) -> Bib {
        Bib {
            bib,
            epc: epc.into(),
            name: String::new(),
        }
    }

    fn laps_of(passes: &[Pass]) -> Vec<(f64, i64)> {
        standings(vec![bib(1, "A")], passes, Some(at(0)))[0]
            .laps
            .iter()
            .map(|lap| (lap.lap, lap.elapsed_ms / 1000))
            .collect()
    }

    #[test]
    fn the_thirteenth_crossing_is_the_finish_and_later_ones_are_ignored() {
        let passes: Vec<Pass> = (0..15)
            .map(|i| pass("A", 40 + i * 80, 42 + i * 80, -5000))
            .collect();

        let twelve = standings(vec![bib(1, "A")], &passes[..12], Some(at(0)));
        assert!(!twelve[0].finished);

        let all = standings(vec![bib(1, "A")], &passes, Some(at(0)));
        assert!(all[0].finished);
        assert_eq!(all[0].laps.len(), 13);
        assert_eq!(
            all[0].laps[12],
            Lap {
                lap: RACE_LAPS,
                elapsed_ms: 1_000_000
            }
        );
    }

    #[test]
    fn a_crossing_split_into_passes_counts_once_at_its_strongest() {
        let passes = [
            pass("A", 40, 40, -8000),
            pass("A", 43, 45, -4500),
            pass("A", 48, 49, -7000),
            pass("A", 120, 122, -5000),
        ];
        assert_eq!(laps_of(&passes), [(0.5, 43), (1.5, 120)]);
    }

    #[test]
    fn a_stronger_read_after_the_crossing_does_not_move_its_time() {
        let passes = [pass("A", 40, 42, -5000), pass("A", 60, 62, -3000)];
        assert_eq!(laps_of(&passes), [(0.5, 40)]);
    }

    #[test]
    fn a_tag_that_stays_by_the_antenna_gains_no_laps() {
        let passes: Vec<Pass> = (0..20)
            .map(|i| pass("A", 40 + i * 10, 49 + i * 10, -5000))
            .collect();
        assert_eq!(laps_of(&passes), [(0.5, 40)]);
    }

    #[test]
    fn reads_before_the_first_half_lap_is_possible_are_ignored() {
        let passes = [
            pass("A", -30, -28, -5000),
            pass("A", 5, 6, -5000),
            pass("A", 45, 46, -5000),
        ];
        assert_eq!(laps_of(&passes), [(0.5, 45)]);
    }

    #[test]
    fn most_laps_come_first_then_the_fastest() {
        let passes = [
            pass("A", 40, 41, -5000),
            pass("B", 45, 46, -5000),
            pass("C", 50, 51, -5000),
            pass("B", 120, 121, -5000),
            pass("C", 118, 119, -5000),
        ];
        let bibs = vec![bib(4, "D"), bib(1, "A"), bib(2, "B"), bib(3, "C")];
        let order: Vec<i64> = standings(bibs, &passes, Some(at(0)))
            .iter()
            .map(|result| result.bib.bib)
            .collect();
        assert_eq!(order, [3, 2, 1, 4]);
    }

    #[test]
    fn tags_are_cleaned_and_checked() {
        assert_eq!(bib(1, " ab12 ").cleaned(), Ok(bib(1, "AB12")));
        assert!(bib(1, "XYZ").cleaned().is_err());
        assert!(bib(1, " ").cleaned().is_err());
        assert!(bib(0, "AB12").cleaned().is_err());
    }
}
