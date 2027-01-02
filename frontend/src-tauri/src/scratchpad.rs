//! Saved dictations, if the user turned that on, and the scratchpad. Both are in the encrypted database.

use crate::state::AppState;
use crate::{audit, policy};
use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone, Utc};
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, State};

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize, sqlx::FromRow, Debug, PartialEq)]
pub struct Entry {
    id: i64,
    at: String,
    text: String,
}

/// The start of the oldest day to keep. One day means today only.
fn first_moment(days: u32, now: DateTime<Local>) -> DateTime<Utc> {
    let day = now.date_naive() - Duration::days(i64::from(days.clamp(1, 36_500)) - 1);
    // Where clocks change at midnight, that minute may not exist.
    Local.from_local_datetime(&day.and_time(NaiveTime::MIN)).earliest().map_or_else(|| (now - Duration::days(days.into())).to_utc(), |t| t.to_utc())
}

async fn add(pool: &SqlitePool, text: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO dictations (at, text) VALUES (?, ?)").bind(Utc::now().to_rfc3339()).bind(text).execute(pool).await?;
    Ok(())
}

/// Called for every dictation. Does nothing unless the user chose to keep them.
pub async fn keep(app: &AppHandle, dictated: &str, days: u32) {
    if days == 0 || policy::get().disable_dictation_history {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else { return };
    match add(state.db_manager.pool(), dictated).await {
        Ok(()) => drop(app.emit("dictation-saved", ())),
        Err(e) => log::error!("The dictation was typed but not saved: {e}"),
    }
}

async fn delete_dictations_before(pool: &SqlitePool, limit: DateTime<Utc>) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM dictations WHERE at < ?").bind(limit.to_rfc3339()).execute(pool).await?.rows_affected())
}

/// `dictation_days` is the user's choice for dictations. `days` is the limit for everything, 0 for none.
pub async fn clean_up(pool: &SqlitePool, dictation_days: u32, days: u32) -> sqlx::Result<u64> {
    let now = Local::now();
    let limit = match (dictation_days, days) {
        (0, _) => now.to_utc() + Duration::days(1), // Turned off, so none stay.
        (chosen, 0) => first_moment(chosen, now),
        (chosen, most) => first_moment(chosen.min(most), now),
    };
    let mut deleted = delete_dictations_before(pool, limit).await?;
    if days > 0 {
        let limit = (Utc::now() - Duration::days(days.into())).to_rfc3339();
        deleted += sqlx::query("DELETE FROM scratch_notes WHERE updated_at < ?").bind(limit).execute(pool).await?.rows_affected();
    }
    Ok(deleted)
}

/// Scratchpad notes a limit would delete now.
pub async fn count_old_notes(pool: &SqlitePool, days: u32) -> sqlx::Result<i64> {
    if days == 0 {
        return Ok(0);
    }
    sqlx::query_scalar("SELECT COUNT(*) FROM scratch_notes WHERE updated_at < ?")
        .bind((Utc::now() - Duration::days(days.into())).to_rfc3339()).fetch_one(pool).await
}

#[tauri::command]
pub async fn get_dictations(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    sqlx::query_as("SELECT id, at, text FROM dictations ORDER BY id DESC LIMIT 2000").fetch_all(state.db_manager.pool()).await.map_err(text)
}

/// One of them, or all without an id.
#[tauri::command]
pub async fn delete_dictations(state: State<'_, AppState>, id: Option<i64>) -> Result<(), String> {
    policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    sqlx::query("DELETE FROM dictations WHERE ?1 IS NULL OR id = ?1").bind(id).execute(pool).await.map_err(text)?;
    crate::records::settle(pool).await;
    audit::record(pool, "dictations_deleted", "", if id.is_some() { "by=user" } else { "by=user all=true" }).await;
    Ok(())
}

#[tauri::command]
pub async fn get_scratch_notes(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    sqlx::query_as("SELECT id, updated_at AS at, text FROM scratch_notes ORDER BY updated_at DESC, id DESC").fetch_all(state.db_manager.pool()).await.map_err(text)
}

async fn new_note(pool: &SqlitePool, written: &str) -> sqlx::Result<Entry> {
    sqlx::query_as("INSERT INTO scratch_notes (text, updated_at) VALUES (?, ?) RETURNING id, updated_at AS at, text")
        .bind(written).bind(Utc::now().to_rfc3339()).fetch_one(pool).await
}

#[tauri::command]
pub async fn add_scratch_note(state: State<'_, AppState>, text: String) -> Result<Entry, String> {
    new_note(state.db_manager.pool(), &text).await.map_err(self::text)
}

/// A late save must not bring back a note that was deleted.
async fn change_note(pool: &SqlitePool, id: i64, written: &str) -> Result<(), String> {
    let changed = sqlx::query("UPDATE scratch_notes SET text = ?, updated_at = ? WHERE id = ?")
        .bind(written).bind(Utc::now().to_rfc3339()).bind(id).execute(pool).await.map_err(text)?;
    if changed.rows_affected() == 0 { Err("This note no longer exists.".into()) } else { Ok(()) }
}

#[tauri::command]
pub async fn save_scratch_note(state: State<'_, AppState>, id: i64, text: String) -> Result<(), String> {
    change_note(state.db_manager.pool(), id, &text).await
}

#[tauri::command]
pub async fn delete_scratch_note(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    sqlx::query("DELETE FROM scratch_notes WHERE id = ?").bind(id).execute(pool).await.map_err(text)?;
    crate::records::settle(pool).await;
    audit::record(pool, "scratchpad_note_deleted", "", "by=user").await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    async fn dictations(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM dictations").fetch_one(pool).await.unwrap()
    }

    #[test]
    fn today_starts_at_midnight() {
        let now = Local.with_ymd_and_hms(2027, 1, 15, 23, 14, 0).unwrap();
        assert_eq!(first_moment(1, now), Local.with_ymd_and_hms(2027, 1, 15, 0, 0, 0).unwrap());
        assert_eq!(first_moment(7, now), Local.with_ymd_and_hms(2027, 1, 9, 0, 0, 0).unwrap());
    }

    #[tokio::test]
    async fn dictations_go_when_their_time_is_up_or_the_user_turns_them_off() {
        let pool = pool().await;
        let old = (Utc::now() - Duration::days(10)).to_rfc3339();
        let fill = || async {
            sqlx::query("DELETE FROM dictations").execute(&pool).await.unwrap();
            add(&pool, "new").await.unwrap();
            sqlx::query("INSERT INTO dictations (at, text) VALUES (?, 'old')").bind(&old).execute(&pool).await.unwrap();
        };
        // The user's choice, the limit for everything, and how many of the two stay.
        for (chosen, most, left) in [(30, 0, 2), (1, 0, 1), (30, 5, 1), (0, 0, 0)] {
            fill().await;
            clean_up(&pool, chosen, most).await.unwrap();
            assert_eq!(dictations(&pool).await, left, "{chosen} {most}");
        }
    }

    #[tokio::test]
    async fn a_deleted_note_stays_deleted_and_old_ones_follow_the_limit() {
        let pool = pool().await;
        let (one, two) = (new_note(&pool, "a").await.unwrap(), new_note(&pool, "b").await.unwrap());
        change_note(&pool, one.id, "changed").await.unwrap();
        sqlx::query("UPDATE scratch_notes SET updated_at = ? WHERE id = ?")
            .bind((Utc::now() - Duration::days(31)).to_rfc3339()).bind(two.id).execute(&pool).await.unwrap();
        assert_eq!((count_old_notes(&pool, 0).await.unwrap(), count_old_notes(&pool, 30).await.unwrap()), (0, 1));
        clean_up(&pool, 0, 0).await.unwrap();
        assert!(change_note(&pool, two.id, "b").await.is_ok());
        sqlx::query("UPDATE scratch_notes SET updated_at = '2020' WHERE id = ?").bind(two.id).execute(&pool).await.unwrap();
        clean_up(&pool, 0, 30).await.unwrap();
        assert!(change_note(&pool, two.id, "late").await.is_err());
        assert!(change_note(&pool, one.id, "still here").await.is_ok());
    }
}
