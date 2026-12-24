use std::collections::HashMap;
use std::env;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};

use crate::passes::{Pass, TagKey};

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

pub async fn stored_until(
    pool: &SqlitePool,
) -> Result<HashMap<TagKey, DateTime<Utc>>, sqlx::Error> {
    let rows: Vec<(String, i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT epc, antenna, last_seen FROM reads
         WHERE id IN (SELECT MAX(id) FROM reads GROUP BY epc, antenna)",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(epc, antenna, last_seen)| ((epc, antenna), last_seen))
        .collect())
}

pub async fn insert_passes(pool: &SqlitePool, passes: &[Pass]) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    for pass in passes {
        sqlx::query(
            "INSERT OR IGNORE INTO reads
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
