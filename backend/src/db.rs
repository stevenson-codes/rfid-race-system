use std::collections::HashMap;
use std::env;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};

use crate::passes::Pass;
use crate::race::Bib;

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

pub async fn list_bibs(pool: &SqlitePool) -> Result<Vec<Bib>, sqlx::Error> {
    sqlx::query_as("SELECT bib, epc, name FROM bibs ORDER BY bib")
        .fetch_all(pool)
        .await
}

pub async fn insert_bib(pool: &SqlitePool, bib: &Bib) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO bibs (bib, epc, name) VALUES (?, ?, ?)")
        .bind(bib.bib)
        .bind(&bib.epc)
        .bind(&bib.name)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_bib(pool: &SqlitePool, bib: i64) -> Result<bool, sqlx::Error> {
    let deleted = sqlx::query("DELETE FROM bibs WHERE bib = ?")
        .bind(bib)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() > 0)
}

pub async fn insert_race(pool: &SqlitePool, started_at: DateTime<Utc>) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO races (started_at) VALUES (?)")
        .bind(started_at)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn correct_race_start(
    pool: &SqlitePool,
    started_at: DateTime<Utc>,
) -> Result<bool, sqlx::Error> {
    let updated =
        sqlx::query("UPDATE races SET started_at = ? WHERE id = (SELECT MAX(id) FROM races)")
            .bind(started_at)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() > 0)
}

pub async fn latest_race_start(pool: &SqlitePool) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    sqlx::query_scalar("SELECT started_at FROM races ORDER BY id DESC LIMIT 1")
        .fetch_optional(pool)
        .await
}

pub async fn bib_passes_since(
    pool: &SqlitePool,
    start: DateTime<Utc>,
) -> Result<Vec<Pass>, sqlx::Error> {
    sqlx::query_as(
        "SELECT epc, antenna, first_seen, last_seen, peak_time, peak_rssi_cdbm, read_count
         FROM passes WHERE epc IN (SELECT epc FROM bibs) AND last_seen >= ?
         ORDER BY first_seen",
    )
    .bind(start)
    .fetch_all(pool)
    .await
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

    #[sqlx::test]
    async fn a_bib_or_tag_can_only_be_registered_once(pool: SqlitePool) {
        let bib = |bib, epc: &str| Bib {
            bib,
            epc: epc.into(),
            name: "".into(),
        };
        insert_bib(&pool, &bib(1, "A")).await.unwrap();
        assert!(insert_bib(&pool, &bib(1, "B")).await.is_err());
        assert!(insert_bib(&pool, &bib(2, "A")).await.is_err());

        assert!(delete_bib(&pool, 1).await.unwrap());
        assert!(!delete_bib(&pool, 1).await.unwrap());
        insert_bib(&pool, &bib(2, "A")).await.unwrap();
        assert_eq!(list_bibs(&pool).await.unwrap(), [bib(2, "A")]);
    }

    #[sqlx::test]
    async fn correcting_the_start_changes_only_the_latest_race(pool: SqlitePool) {
        let (first, second, corrected) = (
            time("2026-12-23T10:00:00Z"),
            time("2026-12-23T11:00:00Z"),
            time("2026-12-23T10:59:58.5Z"),
        );
        assert_eq!(latest_race_start(&pool).await.unwrap(), None);
        assert!(!correct_race_start(&pool, corrected).await.unwrap());

        insert_race(&pool, first).await.unwrap();
        insert_race(&pool, second).await.unwrap();
        assert!(correct_race_start(&pool, corrected).await.unwrap());

        let starts: Vec<DateTime<Utc>> =
            sqlx::query_scalar("SELECT started_at FROM races ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(starts, [first, corrected]);
        assert_eq!(latest_race_start(&pool).await.unwrap(), Some(corrected));
    }

    #[sqlx::test]
    async fn bib_passes_leave_out_other_tags_and_earlier_passes(pool: SqlitePool) {
        let passes = [
            pass("A", "2026-12-23T09:59:59.9Z"),
            pass("A", "2026-12-23T10:00:00.5Z"),
            pass("B", "2026-12-23T10:00:01Z"),
        ];
        insert_passes(&pool, &passes).await.unwrap();
        let bib = Bib {
            bib: 1,
            epc: "A".into(),
            name: "".into(),
        };
        insert_bib(&pool, &bib).await.unwrap();

        let since = bib_passes_since(&pool, time("2026-12-23T10:00:00Z"))
            .await
            .unwrap();
        assert_eq!(since, [pass("A", "2026-12-23T10:00:00.5Z")]);
    }
}
