use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::passes::Pass;

const FIRST_LAP: f64 = 0.5;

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
            RunnerResult { bib, laps }
        })
        .collect();

    results.sort_by_key(|result| {
        let elapsed_ms = result.laps.last().map(|lap| lap.elapsed_ms);
        (Reverse(result.laps.len()), elapsed_ms, result.bib.bib)
    });
    results
}

fn count_laps(passes: &[&Pass], started_at: DateTime<Utc>) -> Vec<Lap> {
    passes
        .iter()
        .enumerate()
        .map(|(i, pass)| Lap {
            lap: FIRST_LAP + i as f64,
            elapsed_ms: (pass.peak_time - started_at).num_milliseconds(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_000_000 + seconds, 0).unwrap()
    }

    fn pass(epc: &str, seconds: i64) -> Pass {
        Pass {
            epc: epc.into(),
            antenna: 1,
            first_seen: at(seconds),
            last_seen: at(seconds),
            peak_time: at(seconds),
            peak_rssi_cdbm: -5000,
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

    #[test]
    fn every_pass_is_a_lap_timed_from_the_start() {
        let passes = [pass("A", 3), pass("B", 4), pass("A", 5)];
        let results = standings(vec![bib(1, "A")], &passes, Some(at(0)));
        let lap = |lap, elapsed_ms| Lap { lap, elapsed_ms };
        assert_eq!(results[0].laps, [lap(0.5, 3000), lap(1.5, 5000)]);
    }

    #[test]
    fn most_laps_come_first_then_the_fastest() {
        let passes = [
            pass("A", 40),
            pass("B", 45),
            pass("C", 50),
            pass("C", 118),
            pass("B", 120),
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
