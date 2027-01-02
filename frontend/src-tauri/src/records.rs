//! Keeping and deleting meetings: complete deletion, holds, a time limit, records to hand over,
//! and the text of a recording in progress.

use crate::database::repositories::meeting::MeetingsRepository;
use crate::state::AppState;
use crate::{audit, notes, policy};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_store::StoreExt;

const STORE: &str = "records.json";
const DAYS: &str = "delete_after_days";
/// An unsaved recording can be recovered for this long.
const RECOVERY_DAYS: i64 = 7;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Files first: if one cannot be deleted, the meeting stays, so the user can see what is left.
pub async fn delete(pool: &SqlitePool, folder: Option<&Path>, id: &str, why: &str) -> Result<(), String> {
    let held: Option<(bool, Option<String>)> =
        sqlx::query_as("SELECT on_hold, folder_path FROM meetings WHERE id = ?").bind(id).fetch_optional(pool).await.map_err(text)?;
    let (held, transcripts) = held.ok_or("This meeting no longer exists.")?;
    if held {
        return Err("This meeting is on hold. Remove the hold first.".into());
    }
    notes::delete_files(pool, folder, id).await?;
    if let Some(old) = transcripts {
        remove_transcript_folder(Path::new(&old))?;
    }
    if !MeetingsRepository::delete_meeting(pool, id).await.map_err(text)? {
        return Err("This meeting no longer exists.".into());
    }
    audit::record(pool, "meeting_deleted", id, why).await;
    Ok(())
}

/// Deleted text must not stay behind in the database's log file.
pub async fn settle(pool: &SqlitePool) {
    if let Err(e) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(pool).await {
        log::warn!("The database log was not emptied: {e}");
    }
}

async fn busy() -> bool {
    crate::audio::recording_commands::is_recording().await || crate::audio::import::is_import_in_progress()
}

#[tauri::command]
pub async fn api_delete_meeting<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, meeting_id: String) -> Result<(), String> {
    policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    delete(pool, notes::current_folder(&app).as_deref(), &meeting_id, "by=user").await?;
    settle(pool).await;
    Ok(())
}

/// Everything about people, projects and meetings. Settings and the activity log stay.
#[tauri::command]
pub async fn delete_everything<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>) -> Result<(), String> {
    policy::allow_deletion()?;
    if busy().await {
        return Err("Stop the recording or import first.".into());
    }
    let pool = state.db_manager.pool();
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM meetings WHERE on_hold = 1").fetch_one(pool).await.map_err(text)?;
    if held > 0 {
        return Err(format!("{held} on hold. Remove the hold first. Nothing was deleted."));
    }
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM meetings").fetch_all(pool).await.map_err(text)?;
    let folder = notes::current_folder(&app);
    for id in &ids {
        delete(pool, folder.as_deref(), id, "by=user all=true").await?;
    }
    for table in ["items", "item_fixes", "people", "projects", "recovery_lines", "recovery", "note_files", "dictations", "scratch_notes"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}"))).execute(pool).await.map_err(text)?;
    }
    for folder in leftovers(pool).await.map_err(text)? {
        remove_transcript_folder(&folder)?;
    }
    sqlx::query("VACUUM").execute(pool).await.map_err(text)?;
    settle(pool).await;
    audit::record(pool, "everything_deleted", "", &format!("meetings={}", ids.len())).await;
    Ok(())
}

// Holds and the time limit

#[tauri::command]
pub async fn set_hold(state: State<'_, AppState>, meeting_id: String, on: bool) -> Result<(), String> {
    let pool = state.db_manager.pool();
    sqlx::query("UPDATE meetings SET on_hold = ? WHERE id = ?").bind(on).bind(&meeting_id).execute(pool).await.map_err(text)?;
    audit::record(pool, if on { "hold_set" } else { "hold_removed" }, &meeting_id, "").await;
    Ok(())
}

#[tauri::command]
pub async fn get_hold(state: State<'_, AppState>, meeting_id: String) -> Result<bool, String> {
    sqlx::query_scalar("SELECT on_hold FROM meetings WHERE id = ?").bind(meeting_id)
        .fetch_optional(state.db_manager.pool()).await.map(|h| h.unwrap_or(false)).map_err(text)
}

fn chosen_days<R: Runtime>(app: &AppHandle<R>) -> u32 {
    app.store(STORE).ok().and_then(|s| s.get(DAYS)).and_then(|v| v.as_u64()).map_or(0, |d| d.min(36_500) as u32)
}

/// The shorter of the two. 0 is no limit.
fn shortest(user: u32, organization: u32) -> u32 {
    match (user, organization) {
        (0, days) | (days, 0) => days,
        (a, b) => a.min(b),
    }
}

async fn expired(pool: &SqlitePool, days: u32, now: DateTime<Utc>) -> sqlx::Result<Vec<String>> {
    if days == 0 {
        return Ok(Vec::new());
    }
    let meetings: Vec<(String, crate::database::models::DateTimeUtc)> =
        sqlx::query_as("SELECT id, created_at FROM meetings WHERE on_hold = 0").fetch_all(pool).await?;
    let limit = now - Duration::days(days.into());
    Ok(meetings.into_iter().filter(|(_, created)| created.0 < limit).map(|(id, _)| id).collect())
}

#[derive(Serialize)]
pub struct Retention {
    /// The user's choice. 0 is no limit.
    days: u32,
    /// What applies, with the organization's limit.
    effective: u32,
}

#[tauri::command]
pub fn get_retention<R: Runtime>(app: AppHandle<R>) -> Retention {
    let days = chosen_days(&app);
    Retention { days, effective: shortest(days, policy::get().retention_days) }
}

/// How many meetings and scratchpad notes a limit would delete now, so the user can be asked first.
#[tauri::command]
pub async fn count_expired(state: State<'_, AppState>, days: u32) -> Result<usize, String> {
    let pool = state.db_manager.pool();
    let meetings = expired(pool, days, Utc::now()).await.map_err(text)?.len();
    Ok(meetings + crate::scratchpad::count_old_notes(pool, days).await.map_err(text)? as usize)
}

#[tauri::command]
pub async fn set_retention<R: Runtime>(app: AppHandle<R>, days: u32) -> Result<(), String> {
    let store = app.store(STORE).map_err(text)?;
    store.set(DAYS, days);
    store.save().map_err(text)?;
    audit::note(&app, "retention_changed", &format!("days={days}")).await;
    clean_up(&app).await;
    Ok(())
}

/// Meetings past the limit and old recovery text. Runs at the start, each hour and after a change.
pub async fn clean_up<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else { return };
    if busy().await {
        return;
    }
    let pool = state.db_manager.pool();
    let old = (Utc::now() - Duration::days(RECOVERY_DAYS)).to_rfc3339();
    for sql in [
        "DELETE FROM recovery WHERE updated_at < ?",
        "DELETE FROM recovery_lines WHERE ?1 IS NOT NULL AND recovery_id NOT IN (SELECT id FROM recovery)",
    ] {
        if let Err(e) = sqlx::query(sql).bind(&old).execute(pool).await {
            log::warn!("Old recovery text was not deleted: {e}");
        }
    }
    if policy::allow_deletion().is_err() {
        return;
    }
    let days = shortest(chosen_days(app), policy::get().retention_days);
    match crate::scratchpad::clean_up(pool, crate::dictation::settings().keep_days, days).await {
        Ok(0) => {}
        Ok(_) => settle(pool).await,
        Err(e) => log::error!("Old dictations and scratchpad notes were not deleted: {e}"),
    }
    let folder = notes::current_folder(app);
    let meetings = match expired(pool, days, Utc::now()).await {
        Ok(meetings) => meetings,
        Err(e) => return log::error!("The time limit was not applied: {e}"),
    };
    let mut deleted = 0;
    for id in &meetings {
        match delete(pool, folder.as_deref(), id, &format!("by=time_limit days={days}")).await {
            Ok(()) => deleted += 1,
            Err(e) => {
                log::warn!("{id} is past the time limit but was not deleted: {e}");
                audit::record(pool, "time_limit_failed", id, "").await;
            }
        }
    }
    if deleted > 0 {
        settle(pool).await;
        let _ = app.emit("meetings-expired", deleted);
    }
}

// Records

/// Ask where, then write. False if the user changed their mind.
pub fn save_file<R: Runtime>(app: &AppHandle<R>, name: &str, bytes: Vec<u8>) -> Result<bool, String> {
    let Some(path) = app.dialog().file().set_file_name(name).add_filter("JSON", &["json"]).blocking_save_file() else {
        return Ok(false);
    };
    let path = path.into_path().map_err(text)?;
    std::fs::write(&path, &bytes).map_err(|e| format!("Could not save the file: {e}"))?;
    let mut check = path.clone().into_os_string();
    check.push(".sha256");
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    std::fs::write(check, format!("{:x}  {file}\n", Sha256::digest(&bytes))).map_err(|e| format!("Could not save the checksum: {e}"))?;
    Ok(true)
}

async fn rows(pool: &SqlitePool, sql: &'static str, id: &str) -> Result<Value, String> {
    let rows: Vec<String> = sqlx::query_scalar(sql).bind(id).fetch_all(pool).await.map_err(text)?;
    rows.iter().map(|r| serde_json::from_str(r)).collect::<Result<Vec<Value>, _>>().map(Value::Array).map_err(text)
}

async fn meeting_record(pool: &SqlitePool, id: &str) -> Result<Value, String> {
    let meeting = rows(pool, "SELECT json_object('id', id, 'title', title, 'created_at', created_at, 'source', source, 'on_hold', on_hold) FROM meetings WHERE id = ?", id).await?;
    let meeting = meeting.get(0).cloned().ok_or("This meeting no longer exists.")?;
    Ok(json!({
        "format": "zdr-note-taker-record-1",
        "app_version": env!("CARGO_PKG_VERSION"),
        "exported_at": Utc::now().to_rfc3339(),
        "classification": policy::get().classification_label,
        "notice": "The transcript was made by speech recognition and can have mistakes. Items with origin \"ai\" were suggested by a model. The audio was not kept.",
        "meeting": meeting,
        "transcript": rows(pool, "SELECT json_object('id', id, 'speaker', speaker, 'start_seconds', audio_start_time, 'end_seconds', audio_end_time, 'text', transcript)
            FROM transcripts WHERE meeting_id = ? ORDER BY audio_start_time, rowid", id).await?,
        "speakers": rows(pool, "SELECT json_object('speaker', s.speaker, 'name', p.name) FROM meeting_speakers s JOIN people p ON p.id = s.person_id WHERE s.meeting_id = ?", id).await?,
        "items": rows(pool, "SELECT json_object('id', id, 'kind', kind, 'text', text, 'status', status, 'due', due, 'from_line', line_id,
            'origin', CASE WHEN suggested_kind IS NULL THEN 'user' ELSE 'ai' END, 'edited_by_user', edited, 'model', model)
            FROM items WHERE meeting_id = ? ORDER BY at, rowid", id).await?,
        "typed_notes": rows(pool, "SELECT json_quote(notes_markdown) FROM meeting_notes WHERE meeting_id = ? AND notes_markdown IS NOT NULL", id).await?,
        "activity": audit::about(pool, id).await.map_err(text)?,
    }))
}

/// One file with all there is about a meeting, and its checksum next to it.
#[tauri::command]
pub async fn export_record<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, meeting_id: String) -> Result<bool, String> {
    policy::allow_export()?;
    let pool = state.db_manager.pool();
    let record = meeting_record(pool, &meeting_id).await?;
    let day = record["meeting"]["created_at"].as_str().unwrap_or_default().chars().take(10).collect::<String>();
    let saved = save_file(&app, &format!("meeting-record-{day}.json"), serde_json::to_vec_pretty(&record).map_err(text)?)?;
    if saved {
        audit::record(pool, "record_exported", &meeting_id, "").await;
    }
    Ok(saved)
}

// Transcript files of versions before 0.15, which wrote each transcript a second time, unencrypted

const TRANSCRIPT_FILES: [&str; 4] = ["transcripts.json", "metadata.json", ".transcripts.json.tmp", ".metadata.json.tmp"];

/// Only the files the app made. Anything else in the folder keeps it.
fn remove_transcript_folder(folder: &Path) -> Result<(), String> {
    for name in TRANSCRIPT_FILES {
        match std::fs::remove_file(folder.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Could not delete a transcript file: {e}")),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir(folder); // Only works if it is empty.
    Ok(())
}

fn read_json(path: PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Delete each unencrypted transcript once the database surely has as much.
pub async fn absorb_transcript_files(pool: &SqlitePool) -> sqlx::Result<()> {
    let meetings: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT id, folder_path, (SELECT COUNT(*) FROM transcripts WHERE meeting_id = meetings.id) FROM meetings WHERE folder_path IS NOT NULL")
        .fetch_all(pool).await?;
    for (id, folder, saved) in meetings {
        let folder = PathBuf::from(folder);
        if folder.is_dir() {
            if read_json(folder.join("metadata.json")).is_some_and(|m| m["source"] == "import") {
                sqlx::query("UPDATE meetings SET source = 'import' WHERE id = ?").bind(&id).execute(pool).await?;
            }
            let transcript = folder.join("transcripts.json");
            let lines = read_json(transcript.clone()).and_then(|t| t["segments"].as_array().map(|s| s.len() as i64));
            if transcript.exists() && lines.is_none_or(|lines| lines > saved) {
                log::warn!("{id}: its transcript file has more than the database, so it was kept");
                continue;
            }
            if let Err(e) = remove_transcript_folder(&folder) {
                log::warn!("{id}: {e}");
                continue;
            }
        } else if folder.parent().is_some_and(|p| !p.exists()) {
            continue; // Perhaps a drive that is not connected.
        }
        sqlx::query("UPDATE meetings SET folder_path = NULL WHERE id = ?").bind(&id).execute(pool).await?;
    }
    let _ = std::fs::remove_dir(crate::moved::transcripts());
    Ok(())
}

/// Transcript folders no meeting belongs to, mostly of meetings deleted in an older version.
async fn leftovers(pool: &SqlitePool) -> sqlx::Result<Vec<PathBuf>> {
    let known: Vec<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE folder_path IS NOT NULL").fetch_all(pool).await?;
    let Ok(folders) = std::fs::read_dir(crate::moved::transcripts()) else { return Ok(Vec::new()) };
    Ok(folders.flatten().map(|f| f.path())
        .filter(|f| f.join("transcripts.json").exists() && !known.iter().any(|k| Path::new(k) == f))
        .collect())
}

#[tauri::command]
pub async fn count_leftovers(state: State<'_, AppState>) -> Result<usize, String> {
    leftovers(state.db_manager.pool()).await.map(|l| l.len()).map_err(text)
}

#[tauri::command]
pub async fn delete_leftovers(state: State<'_, AppState>) -> Result<(), String> {
    policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    let folders = leftovers(pool).await.map_err(text)?;
    for folder in &folders {
        remove_transcript_folder(folder)?;
    }
    audit::record(pool, "old_transcript_files_deleted", "", &format!("count={}", folders.len())).await;
    Ok(())
}

// The text of a recording in progress. The interface decides what is in it.

async fn put_recovery(pool: &SqlitePool, id: &str, data: &Value) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO recovery (id, data, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET data = ?2, updated_at = ?3")
        .bind(id).bind(data.to_string()).bind(Utc::now().to_rfc3339()).execute(pool).await?;
    Ok(())
}

async fn drop_recovery(pool: &SqlitePool, id: Option<&str>) -> sqlx::Result<()> {
    for sql in ["DELETE FROM recovery_lines WHERE ?1 IS NULL OR recovery_id = ?1", "DELETE FROM recovery WHERE ?1 IS NULL OR id = ?1"] {
        sqlx::query(sql).bind(id).execute(pool).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn recovery_put(state: State<'_, AppState>, id: String, data: Value) -> Result<(), String> {
    put_recovery(state.db_manager.pool(), &id, &data).await.map_err(text)
}

#[tauri::command]
pub async fn recovery_add_line(state: State<'_, AppState>, id: String, data: Value) -> Result<(), String> {
    sqlx::query("INSERT INTO recovery_lines (recovery_id, data) VALUES (?, ?)")
        .bind(id).bind(data.to_string()).execute(state.db_manager.pool()).await.map(|_| ()).map_err(text)
}

#[tauri::command]
pub async fn recovery_list(state: State<'_, AppState>) -> Result<Value, String> {
    rows(state.db_manager.pool(), "SELECT data FROM recovery WHERE ?1 = ''", "").await
}

#[tauri::command]
pub async fn recovery_lines(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    rows(state.db_manager.pool(), "SELECT data FROM recovery_lines WHERE recovery_id = ? ORDER BY id", &id).await
}

/// One recording, or all of them without an id.
#[tauri::command]
pub async fn recovery_delete(state: State<'_, AppState>, id: Option<String>) -> Result<(), String> {
    drop_recovery(state.db_manager.pool(), id.as_deref()).await.map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    async fn meeting(pool: &SqlitePool, id: &str, age: i64, folder: Option<&Path>) {
        let created = Utc::now() - Duration::days(age);
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at, folder_path) VALUES (?, 'Roof', ?, ?, ?)")
            .bind(id).bind(created).bind(created).bind(folder.map(|f| f.to_string_lossy().into_owned())).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO transcripts (id, meeting_id, transcript, timestamp) VALUES (?1 || '-t', ?1, 'It leaks.', '')")
            .bind(id).execute(pool).await.unwrap();
    }

    #[tokio::test]
    async fn deleting_removes_every_copy_and_respects_a_hold() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let old = dir.path().join("old");
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("transcripts.json"), "{}").unwrap();
        meeting(&pool, "meeting-aaaaaaaaaaaaaaaa", 1, Some(&old)).await;
        let id = "meeting-aaaaaaaaaaaaaaaa";
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        // The user changed the folder between these two.
        let one = notes::export_to(&pool, &first, id).await.unwrap();
        let two = notes::export_to(&pool, &second, id).await.unwrap();
        std::fs::write(second.join("mine.md"), "mine").unwrap();
        sqlx::query("UPDATE meetings SET on_hold = 1").execute(&pool).await.unwrap();
        assert!(delete(&pool, Some(&second), id, "").await.unwrap_err().contains("hold") && one.exists());
        sqlx::query("UPDATE meetings SET on_hold = 0").execute(&pool).await.unwrap();
        delete(&pool, Some(&second), id, "").await.unwrap();
        assert!(!one.exists() && !two.exists() && !old.exists() && second.join("mine.md").exists());
        let left: i64 = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM meetings) + (SELECT COUNT(*) FROM transcripts) + (SELECT COUNT(*) FROM note_files)")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(left, 0);
        assert_eq!(audit::about(&pool, id).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_old_meetings_without_a_hold_expire() {
        let pool = pool().await;
        for (id, age) in [("new", 29), ("old", 31), ("held", 400)] {
            meeting(&pool, id, age, None).await;
        }
        sqlx::query("UPDATE meetings SET on_hold = 1 WHERE id = 'held'").execute(&pool).await.unwrap();
        assert_eq!(expired(&pool, 30, Utc::now()).await.unwrap(), ["old"]);
        assert!(expired(&pool, 0, Utc::now()).await.unwrap().is_empty());
        assert_eq!((shortest(0, 30), shortest(90, 30), shortest(7, 30), shortest(7, 0), shortest(0, 0)), (30, 30, 7, 7, 0));
    }

    #[tokio::test]
    async fn old_transcript_files_go_only_if_the_database_has_as_much() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        for (id, lines) in [("whole", 1), ("longer", 2)] {
            let folder = dir.path().join(id);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("transcripts.json"), json!({ "segments": vec!["x"; lines] }).to_string()).unwrap();
            std::fs::write(folder.join("metadata.json"), r#"{"source": "import"}"#).unwrap();
            meeting(&pool, id, 1, Some(&folder)).await;
        }
        absorb_transcript_files(&pool).await.unwrap();
        assert!(!dir.path().join("whole").exists() && dir.path().join("longer/transcripts.json").exists());
        let source: Vec<(Option<String>, Option<String>)> = sqlx::query_as("SELECT source, folder_path FROM meetings ORDER BY id DESC").fetch_all(&pool).await.unwrap();
        assert_eq!(source[0], (Some("import".into()), None));
        assert!(source[1].1.is_some());
    }

    #[tokio::test]
    async fn a_record_has_everything_and_says_what_the_model_wrote() {
        let pool = pool().await;
        meeting(&pool, "m", 1, None).await;
        sqlx::query("INSERT INTO items (id, meeting_id, kind, suggested_kind, text, edited, status, created_at) VALUES ('i', 'm', 'action', 'action', 'Fix it', 1, 'accepted', '')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO meeting_notes (meeting_id, notes_markdown, created_at, updated_at) VALUES ('m', 'My \"note\"', '', '')").execute(&pool).await.unwrap();
        let record = meeting_record(&pool, "m").await.unwrap();
        assert_eq!(record["transcript"][0]["text"], "It leaks.");
        assert_eq!((&record["items"][0]["origin"], &record["items"][0]["edited_by_user"]), (&json!("ai"), &json!(1)));
        assert_eq!(record["typed_notes"][0], "My \"note\"");
        assert!(meeting_record(&pool, "x").await.is_err());
    }

    #[tokio::test]
    async fn recovery_text_is_kept_per_recording() {
        let pool = pool().await;
        put_recovery(&pool, "a", &json!({ "title": "A" })).await.unwrap();
        put_recovery(&pool, "a", &json!({ "title": "B" })).await.unwrap();
        put_recovery(&pool, "b", &json!({})).await.unwrap();
        sqlx::query("INSERT INTO recovery_lines (recovery_id, data) VALUES ('a', '{\"text\":\"hi\"}')").execute(&pool).await.unwrap();
        assert_eq!(rows(&pool, "SELECT data FROM recovery WHERE id = ?", "a").await.unwrap(), json!([{ "title": "B" }]));
        drop_recovery(&pool, Some("a")).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM recovery) * 10 + (SELECT COUNT(*) FROM recovery_lines)").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 10);
        drop_recovery(&pool, None).await.unwrap();
    }
}
