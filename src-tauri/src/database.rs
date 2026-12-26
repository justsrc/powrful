use std::{error::Error, fs};

use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::{
    migrate, query, query_as,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteQueryResult},
    SqlitePool,
};
use tauri::{
    async_runtime::{self},
    AppHandle, Manager,
};
use tokio::task::block_in_place;

use crate::history;

static DEFAULT_DATABASE_NAME: &str = "db.sqlite";

#[derive(Debug, sqlx::FromRow, Type, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChargingHistory {
    id: i64,
    from_level: i64,
    end_level: i64,
    charging_time: i64,
    timestamp: i64,
    name: String,
    udid: String,
    is_remote: i64,
    adapter_name: String,
}

pub async fn get_all_charging_history(
    conn: &SqlitePool,
) -> Result<Vec<ChargingHistory>, sqlx::Error> {
    query_as!(
        ChargingHistory,
        "SELECT id, from_level, end_level, charging_time, timestamp, name, udid, is_remote, adapter_name FROM charging_histories ORDER BY timestamp DESC"
    )
    .fetch_all(conn)
    .await
}

pub async fn get_detail_by_id(conn: &SqlitePool, id: i64) -> Result<Vec<u8>, String> {
    query!("SELECT detail FROM charging_histories WHERE id = ?", id)
        .fetch_one(conn)
        .await
        .map(|v| v.detail)
        .map_err(|e| e.to_string())
}

pub async fn delete_history_by_id(
    conn: &SqlitePool,
    id: i64,
) -> Result<SqliteQueryResult, sqlx::Error> {
    query!("DELETE FROM charging_histories WHERE id = ?", id)
        .execute(conn)
        .await
}

pub async fn save_charging_history(
    conn: &SqlitePool,
    history: &history::ChargingHistory,
) -> Result<SqliteQueryResult, sqlx::Error> {
    let detail =
        serde_json::to_vec(&history.detail).map_err(|err| sqlx::Error::Encode(Box::new(err)))?;
    let duration = history.duration;
    query!(
        "INSERT INTO charging_histories (from_level, end_level, charging_time, timestamp, detail, name, udid, is_remote, adapter_name) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        history.from_level,
        history.end_level,
        duration,
        history.timestamp,
        detail,
        history.name,
        history.udid,
        history.is_remote,
        history.adapter_name
    )
    .execute(conn)
    .await
}

async fn open_persistent_pool(app: &AppHandle) -> Result<SqlitePool, Box<dyn Error>> {
    let app_data_dir = app.path().app_data_dir()?;
    if !app_data_dir.exists() {
        fs::create_dir_all(&app_data_dir)?;
    }

    let db = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(app_data_dir.join(DEFAULT_DATABASE_NAME))
            .create_if_missing(true),
    )
    .await?;
    migrate!().run(&db).await?;
    Ok(db)
}

async fn open_in_memory_pool() -> Result<SqlitePool, Box<dyn Error>> {
    // Keep a single connection pinned permanently so the in-memory schema
    // is never discarded by pool idle eviction.
    let db = SqlitePoolOptions::new()
        .min_connections(1)
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await?;
    migrate!().run(&db).await?;
    Ok(db)
}

pub fn setup_database(app: AppHandle) -> Result<(), Box<dyn Error>> {
    block_in_place(|| {
        async_runtime::block_on(async move {
            let db = match open_persistent_pool(&app).await {
                Ok(db) => db,
                Err(error) => {
                    log::error!(
                        "Persistent history database unavailable ({error}); using in-memory history"
                    );
                    open_in_memory_pool().await?
                }
            };

            app.manage(db);
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn in_memory_fallback_pool_retains_migrated_schema_across_queries() {
        let pool = open_in_memory_pool().await.unwrap();
        let rows = get_all_charging_history(&pool).await.unwrap();
        assert!(rows.is_empty());
        assert!(get_detail_by_id(&pool, 1).await.is_err());
    }
}
