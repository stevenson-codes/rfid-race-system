use std::time::{Duration, Instant};

use sqlx::SqlitePool;

use crate::db;
use crate::passes::Pass;

const RETRY_DELAY: Duration = Duration::from_secs(1);

pub struct PassWriter {
    pool: SqlitePool,
    pending: Vec<Pass>,
    retry_at: Option<Instant>,
}

impl PassWriter {
    pub fn new(pool: SqlitePool) -> PassWriter {
        PassWriter {
            pool,
            pending: Vec::new(),
            retry_at: None,
        }
    }

    pub fn add(&mut self, passes: Vec<Pass>) {
        self.pending.extend(passes);
    }

    pub async fn flush(&mut self) {
        if self.pending.is_empty() || self.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        match self.write_pending().await {
            Ok(saved) => {
                self.retry_at = None;
                saved.iter().for_each(print_saved);
            }
            Err(err) => {
                self.retry_at = Some(Instant::now() + RETRY_DELAY);
                println!(
                    "Could not save {} passes, will retry: {err}",
                    self.pending.len()
                );
            }
        }
    }

    async fn write_pending(&mut self) -> Result<Vec<Pass>, sqlx::Error> {
        db::insert_passes(&self.pool, &self.pending).await?;
        Ok(std::mem::take(&mut self.pending))
    }
}

fn print_saved(pass: &Pass) {
    println!(
        "Saved {} antenna {}: peak {:.1} dBm at {}, {} reads over {:.1}s",
        pass.epc,
        pass.antenna,
        pass.peak_rssi_cdbm as f64 / 100.0,
        pass.peak_time.format("%H:%M:%S%.3f"),
        pass.read_count,
        (pass.last_seen - pass.first_seen).as_seconds_f64()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use sqlx::sqlite::SqlitePoolOptions;

    fn pass(epc: &str, millis: i64) -> Pass {
        let time = DateTime::from_timestamp_millis(1_766_530_000_000 + millis).unwrap();
        Pass {
            epc: epc.into(),
            antenna: 1,
            first_seen: time,
            last_seen: time,
            peak_time: time,
            peak_rssi_cdbm: -5000,
            read_count: 1,
        }
    }

    #[tokio::test]
    async fn passes_are_kept_and_saved_after_a_failed_write() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let mut writer = PassWriter::new(pool.clone());

        writer.add(vec![pass("A", 0)]);
        writer.flush().await;
        assert_eq!(writer.pending.len(), 1);
        assert!(writer.retry_at.is_some());

        sqlx::migrate!().run(&pool).await.unwrap();
        writer.add(vec![pass("B", 100)]);
        writer.retry_at = None;
        writer.flush().await;
        assert!(writer.pending.is_empty());

        let stored = db::stored_until(&pool).await.unwrap();
        assert_eq!(stored.len(), 2);
    }
}
