//! A log of what happened: recordings, deletions, exports and settings. Never what was said, no
//! titles and no names.
//!
//! It is in the encrypted database. Each entry's hash covers the one before, so a changed or
//! removed entry in the middle shows. Someone with full control of the account can still rebuild
//! it, so an organization should also send it to the system log and collect that.

use crate::state::AppState;
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime, State};

#[derive(sqlx::FromRow, Serialize, Clone)]
pub struct Entry {
    id: i64,
    at: String,
    event: String,
    meeting_id: String,
    detail: String,
    hash: String,
}

/// One at a time: each entry needs the one before.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn hash(before: &str, at: &str, event: &str, meeting_id: &str, detail: &str) -> String {
    let row = serde_json::json!([before, at, event, meeting_id, detail]).to_string();
    format!("{:x}", Sha256::digest(row.as_bytes()))
}

async fn add(pool: &SqlitePool, event: &str, meeting_id: &str, detail: &str) -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let before: Option<String> = sqlx::query_scalar("SELECT hash FROM audit ORDER BY id DESC LIMIT 1").fetch_optional(pool).await?;
    let at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let hash = hash(&before.unwrap_or_default(), &at, event, meeting_id, detail);
    sqlx::query("INSERT INTO audit (at, event, meeting_id, detail, hash) VALUES (?, ?, ?, ?, ?)")
        .bind(at).bind(event).bind(meeting_id).bind(detail).bind(hash).execute(pool).await?;
    Ok(())
}

/// `detail` must never hold meeting text, a title or a name.
pub async fn record(pool: &SqlitePool, event: &str, meeting_id: &str, detail: &str) {
    if let Err(e) = add(pool, event, meeting_id, detail).await {
        log::error!("The event {event} is missing from the activity log: {e}");
    }
    if crate::policy::get().system_audit_log {
        let line = format!("event={event} meeting={meeting_id} {detail}");
        let _ = tokio::task::spawn_blocking(move || system_log(line.trim_end())).await;
    }
}

pub async fn note<R: Runtime>(app: &AppHandle<R>, event: &str, detail: &str) {
    if let Some(state) = app.try_state::<AppState>() {
        record(state.db_manager.pool(), event, "", detail).await;
    }
}

#[cfg(unix)]
fn system_log(line: &str) {
    let Ok(line) = std::ffi::CString::new(line) else { return };
    // SAFETY: both strings end in a zero and live longer than the call.
    unsafe {
        libc::syslog(libc::LOG_INFO | libc::LOG_USER, c"zdr-note-taker: %s".as_ptr(), line.as_ptr());
    }
}

#[cfg(windows)]
fn system_log(line: &str) {
    use windows_sys::Win32::System::EventLog::{DeregisterEventSource, RegisterEventSourceW, ReportEventW, EVENTLOG_INFORMATION_TYPE};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (source, line) = (wide("ZDR Note Taker"), wide(line));
    // SAFETY: the strings end in a zero and live longer than the calls.
    unsafe {
        let log = RegisterEventSourceW(std::ptr::null(), source.as_ptr());
        if log.is_null() {
            log::warn!("The Windows event log is not available: {}", std::io::Error::last_os_error());
            return;
        }
        let lines = [line.as_ptr()];
        ReportEventW(log, EVENTLOG_INFORMATION_TYPE, 0, 1, std::ptr::null_mut(), 1, 0, lines.as_ptr(), std::ptr::null());
        DeregisterEventSource(log);
    }
}

async fn all(pool: &SqlitePool) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as("SELECT id, at, event, meeting_id, detail, hash FROM audit ORDER BY id").fetch_all(pool).await
}

fn unbroken(entries: &[Entry]) -> bool {
    let mut before = "";
    entries.iter().all(|e| {
        let right = e.hash == hash(before, &e.at, &e.event, &e.meeting_id, &e.detail);
        before = &e.hash;
        right
    })
}

/// About one meeting, for its exported record.
pub async fn about(pool: &SqlitePool, meeting_id: &str) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as("SELECT id, at, event, meeting_id, detail, hash FROM audit WHERE meeting_id = ? ORDER BY id")
        .bind(meeting_id).fetch_all(pool).await
}

#[derive(Serialize)]
pub struct Log {
    /// Newest first.
    entries: Vec<Entry>,
    total: usize,
    unbroken: bool,
}

#[tauri::command]
pub async fn get_activity(state: State<'_, AppState>) -> Result<Log, String> {
    let mut entries = all(state.db_manager.pool()).await.map_err(|e| e.to_string())?;
    let (total, unbroken) = (entries.len(), unbroken(&entries));
    entries.reverse();
    entries.truncate(200);
    Ok(Log { entries, total, unbroken })
}

/// The whole log as JSON. It has no meeting text, so the export policy does not apply.
#[tauri::command]
pub async fn export_activity<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>) -> Result<bool, String> {
    let pool = state.db_manager.pool();
    let entries = all(pool).await.map_err(|e| e.to_string())?;
    let file = serde_json::json!({ "app": "ZDR Note Taker", "version": env!("CARGO_PKG_VERSION"), "unbroken": unbroken(&entries), "entries": entries });
    let saved = crate::records::save_file(&app, "activity-log.json", serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?)?;
    if saved {
        record(pool, "activity_exported", "", "").await;
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_changed_or_removed_entry_shows() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        for event in ["recording_started", "recording_stopped", "meeting_deleted"] {
            record(&pool, event, "m", "").await;
        }
        let entries = all(&pool).await.unwrap();
        assert!(entries.len() == 3 && unbroken(&entries));
        let mut changed = entries.clone();
        changed[1].event = "nothing".into();
        assert!(!unbroken(&changed));
        assert!(!unbroken(&[entries[0].clone(), entries[2].clone()]) && !unbroken(&entries[1..]));
    }
}
