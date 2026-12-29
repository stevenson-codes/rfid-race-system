use std::collections::HashMap;
use std::env;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};

use crate::passes::Pass;

const DEFAULT_DATABASE_URL: &str = "sqlite://race.db";

pub async fn connect() -> Result<SqlitePool, sqlx::Error> {
    let url = env::var("DATABASE_URL").unwrap_or_else(|_| DEFAULT_DATABASE_URL.to_string());
    let options = SqliteConnectOptions::from_str(&url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);

    let pool = SqlitePool::connect_with(options).await?;
    sqlx::migrate!().run(&pool).await?;
    println!("Database ready at {url}");
    Ok(pool)
}

pub async fn last_stored(pool: &SqlitePool) -> Result<HashMap<String, DateTime<Utc>>, sqlx::Error> {
    let rows: Vec<(String, DateTime<Utc>)> =
        sqlx::query_as("SELECT epc, MAX(last_seen) FROM passes GROUP BY epc")
            .fetch_all(pool)
            .await?;

    Ok(rows.into_iter().collect())
}

pub async fn latest_passes(
    pool: &SqlitePool,
    tag: &str,
    limit: i64,
) -> Result<Vec<Pass>, sqlx::Error> {
    sqlx::query_as(
        "SELECT epc, antenna, first_seen, last_seen, peak_time, peak_rssi_cdbm, read_count
         FROM passes WHERE instr(epc, ?) > 0
         ORDER BY first_seen DESC, id DESC LIMIT ?",
    )
    .bind(tag.trim().to_uppercase())
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn insert_passes(pool: &SqlitePool, passes: &[Pass]) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    for pass in passes {
        sqlx::query(
            "INSERT OR IGNORE INTO passes
             (epc, antenna, first_seen, last_seen, peak_time, peak_rssi_cdbm, read_count)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&pass.epc)
        .bind(pass.antenna)
        .bind(pass.first_seen)
        .bind(pass.last_seen)
        .bind(pass.peak_time)
        .bind(pass.peak_rssi_cdbm)
        .bind(pass.read_count)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn pass(epc: &str, seen: &str) -> Pass {
        Pass {
            epc: epc.into(),
            antenna: 1,
            first_seen: time(seen),
            last_seen: time(seen),
            peak_time: time(seen),
            peak_rssi_cdbm: -5000,
            read_count: 1,
        }
    }

    #[sqlx::test]
    async fn last_stored_is_the_latest_pass_of_each_tag(pool: SqlitePool) {
        let passes = [
            pass("A", "2026-12-23T10:00:05.000000001Z"),
            pass("A", "2026-12-23T10:00:05Z"),
            pass("B", "2026-12-23T10:00:07Z"),
            pass("B", "2026-12-23T10:00:06.5Z"),
        ];
        insert_passes(&pool, &passes).await.unwrap();

        let expected = HashMap::from([
            ("A".to_string(), time("2026-12-23T10:00:05.000000001Z")),
            ("B".to_string(), time("2026-12-23T10:00:07Z")),
        ]);
        assert_eq!(last_stored(&pool).await.unwrap(), expected);
    }

    #[sqlx::test]
    async fn latest_passes_are_newest_first_up_to_the_limit(pool: SqlitePool) {
        let passes = [
            pass("A", "2026-12-23T10:00:05Z"),
            pass("B", "2026-12-23T10:00:06.5Z"),
            pass("C", "2026-12-23T10:00:07.000000001Z"),
        ];
        insert_passes(&pool, &passes).await.unwrap();

        let expected = [
            pass("C", "2026-12-23T10:00:07.000000001Z"),
            pass("B", "2026-12-23T10:00:06.5Z"),
        ];
        assert_eq!(latest_passes(&pool, "", 2).await.unwrap(), expected);
    }

    #[sqlx::test]
    async fn latest_passes_match_any_part_of_the_tag(pool: SqlitePool) {
        let passes = [
            pass("00AB9089", "2026-12-23T10:00:05Z"),
            pass("00AB9049", "2026-12-23T10:00:06Z"),
            pass("00AB9089", "2026-12-23T10:00:07Z"),
        ];
        insert_passes(&pool, &passes).await.unwrap();

        let expected = [
            pass("00AB9089", "2026-12-23T10:00:07Z"),
            pass("00AB9089", "2026-12-23T10:00:05Z"),
        ];
        assert_eq!(latest_passes(&pool, " ab9089 ", 2).await.unwrap(), expected);
        assert_eq!(latest_passes(&pool, "FFFF", 2).await.unwrap(), []);
    }
}
