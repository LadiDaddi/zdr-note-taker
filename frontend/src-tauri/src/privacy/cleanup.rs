//! Cleans meetings saved before personal information was removed automatically.
//! Runs only when the user asks. It rewrites files in place and cannot be undone.

use crate::state::AppState;
use serde::Serialize;
use sqlx::SqlitePool;
use std::path::Path;
use tauri::{AppHandle, Emitter, Runtime};

#[derive(Serialize, Default, Debug)]
pub struct CleanupReport {
    pub meetings: usize,
    pub changed: usize,
    /// Meetings whose files could not be rewritten; the database copy is still clean.
    pub file_problems: Vec<String>,
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

async fn clean_database(pool: &SqlitePool, id: &str, title: &str) -> Result<(String, bool), String> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT id, transcript FROM transcripts WHERE meeting_id = ?")
        .bind(id).fetch_all(pool).await.map_err(text)?;
    let items: Vec<(String, String)> = sqlx::query_as("SELECT id, text FROM items WHERE meeting_id = ?")
        .bind(id).fetch_all(pool).await.map_err(text)?;
    let fixes: Vec<(String, String)> = sqlx::query_as("SELECT item_id, said FROM item_fixes WHERE meeting_id = ?")
        .bind(id).fetch_all(pool).await.map_err(text)?;
    let typed: Vec<(String, String)> =
        sqlx::query_as("SELECT meeting_id, notes_markdown FROM meeting_notes WHERE meeting_id = ? AND notes_markdown IS NOT NULL")
            .bind(id).fetch_all(pool).await.map_err(text)?;
    let old: Vec<String> = std::iter::once(title.to_string())
        .chain(rows.iter().chain(&items).chain(&fixes).chain(&typed).map(|r| r.1.clone()))
        .collect();
    let mut clean = super::redact_all(old.clone()).await?;
    let changed = clean != old;
    let new_title = clean.remove(0);
    let mut tx = pool.begin().await.map_err(text)?;
    sqlx::query("UPDATE meetings SET title = ? WHERE id = ?").bind(&new_title).bind(id).execute(&mut *tx).await.map_err(text)?;
    for ((row, _), new) in rows.iter().zip(&clean) {
        sqlx::query("UPDATE transcripts SET transcript = ?, summary = NULL, action_items = NULL, key_points = NULL WHERE id = ?")
            .bind(new).bind(row).execute(&mut *tx).await.map_err(text)?;
    }
    let rest = &clean[rows.len()..];
    for ((item, _), new) in items.iter().zip(rest) {
        sqlx::query("UPDATE items SET text = ? WHERE id = ?").bind(new).bind(item).execute(&mut *tx).await.map_err(text)?;
    }
    for ((item, _), new) in fixes.iter().zip(&rest[items.len()..]) {
        sqlx::query("UPDATE item_fixes SET said = ? WHERE item_id = ?").bind(new).bind(item).execute(&mut *tx).await.map_err(text)?;
    }
    for ((meeting, _), new) in typed.iter().zip(&rest[items.len() + fixes.len()..]) {
        sqlx::query("UPDATE meeting_notes SET notes_markdown = ?, notes_json = NULL WHERE meeting_id = ?")
            .bind(new).bind(meeting).execute(&mut *tx).await.map_err(text)?;
    }
    tx.commit().await.map_err(text)?;
    Ok((new_title, changed))
}

/// Rewrite one JSON file, replacing whole text fields by name.
fn rewrite_json(path: &Path, edit: impl Fn(&mut serde_json::Value) -> Result<(), String>) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let mut value = serde_json::from_str(&std::fs::read_to_string(path).map_err(text)?).map_err(text)?;
    edit(&mut value)?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("No parent folder")?).map_err(text)?;
    std::io::Write::write_all(&mut temp, serde_json::to_string_pretty(&value).map_err(text)?.as_bytes()).map_err(text)?;
    temp.persist(path).map_err(text)?;
    Ok(())
}

fn clean_folder(folder: &Path, title: &str) -> Result<(), String> {
    rewrite_json(&folder.join("transcripts.json"), |v| {
        for segment in v["segments"].as_array_mut().into_iter().flatten() {
            if let Some(old) = segment["text"].as_str() {
                segment["text"] = super::redact(old).map_err(text)?.into();
            }
        }
        Ok(())
    })?;
    rewrite_json(&folder.join("metadata.json"), |v| {
        v["meeting_name"] = title.into();
        if v.get("devices").is_some() {
            v["devices"] = serde_json::json!({ "microphone": null, "system_audio": null });
        }
        Ok(())
    })
}

pub async fn clean_all(
    pool: &SqlitePool,
    notes: Option<&Path>,
    progress: impl Fn(usize, usize),
) -> Result<CleanupReport, String> {
    super::ready().await?;
    let meetings: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT id, title, folder_path FROM meetings WHERE on_hold = 0").fetch_all(pool).await.map_err(text)?;
    let mut report = CleanupReport { meetings: meetings.len(), ..Default::default() };
    for (i, (id, title, folder)) in meetings.iter().enumerate() {
        progress(i, meetings.len());
        let (new_title, changed) = clean_database(pool, id, title).await?;
        report.changed += changed as usize;

        let mut problem = None;
        if let Some(folder) = folder.as_deref().map(Path::new).filter(|f| f.is_dir()) {
            let (path, name) = (folder.to_path_buf(), new_title.clone());
            problem = tokio::task::spawn_blocking(move || clean_folder(&path, &name)).await.map_err(text)?.err();
            // The folder is named after the meeting, so a cleaned title needs a new folder name.
            if problem.is_none() && new_title != *title {
                let old_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let safe_old = crate::audio::audio_processing::sanitize_filename(title);
                let safe_new = crate::audio::audio_processing::sanitize_filename(&new_title);
                if let Some(rest) = old_name.strip_prefix(&safe_old) {
                    let target = folder.with_file_name(format!("{safe_new}{rest}"));
                    if target.exists() {
                        problem = Some("a folder with the cleaned name already exists".into());
                    } else if let Err(e) = std::fs::rename(folder, &target) {
                        problem = Some(e.to_string());
                    } else {
                        sqlx::query("UPDATE meetings SET folder_path = ? WHERE id = ?")
                            .bind(target.to_string_lossy().as_ref()).bind(id).execute(pool).await.map_err(text)?;
                    }
                }
            }
        }
        if let Some(notes) = notes.filter(|n| n.is_dir()) {
            match crate::notes::find_existing(notes, id) {
                Ok(Some(_)) => if let Err(e) = crate::notes::export_to(pool, notes, id).await {
                    problem = Some(e);
                },
                Ok(None) => {}
                Err(e) => problem = Some(e.to_string()),
            }
        }
        if let Some(problem) = problem {
            report.file_problems.push(format!("{new_title}: {problem}"));
        }
    }
    clean_database(pool, "", "").await?; // Items typed without a meeting.
    let mut conn = pool.acquire().await.map_err(text)?;
    for statement in [
        "PRAGMA secure_delete = ON",
        "DELETE FROM summary_processes",
        "DELETE FROM transcript_chunks",
        "DELETE FROM meeting_notes WHERE notes_markdown IS NULL",
        // Overwrites the old text that SQLite would otherwise leave in free pages.
        "VACUUM",
        "PRAGMA wal_checkpoint(TRUNCATE)",
    ] {
        sqlx::query(statement).execute(&mut *conn).await.map_err(text)?;
    }
    progress(meetings.len(), meetings.len());
    Ok(report)
}

#[tauri::command]
pub async fn clean_saved_meetings<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> Result<CleanupReport, String> {
    if !super::removal_is_on() {
        return Err("Turn on name and number removal first.".into());
    }
    if crate::audio::recording_commands::is_recording().await || crate::audio::import::is_import_in_progress() {
        return Err("Stop the recording or import first.".into());
    }
    // It replaces what was said, which a hold forbids.
    crate::policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    let report = clean_all(pool, crate::notes::current_folder(&app).as_deref(), |done, total| {
        let _ = app.emit("cleanup-progress", serde_json::json!({ "done": done, "total": total }));
    })
    .await?;
    crate::audit::record(pool, "saved_meetings_cleaned", "", &format!("changed={}", report.changed)).await;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PRIVACY_MODELS=folder cargo test real_cleanup -- --ignored
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn real_cleanup() {
        crate::privacy::models::set_directory_for_test(std::env::var("PRIVACY_MODELS").unwrap().into());
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("t.sqlite");
        let pool = SqlitePool::connect(&format!("sqlite://{}?mode=rwc", db.display())).await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let folder = dir.path().join("Call with Dana Whitfield_2026-01-01_10-00");
        std::fs::create_dir(&folder).unwrap();
        let line = "Dana Whitfield said her number is 202-555-0142.";
        std::fs::write(folder.join("transcripts.json"), serde_json::json!({"segments":[{"text":line}]}).to_string()).unwrap();
        std::fs::write(folder.join("metadata.json"), r#"{"meeting_name":"Call with Dana Whitfield","devices":{"microphone":"Dana's AirPods"}}"#).unwrap();
        let now = chrono::Utc::now();
        sqlx::query("INSERT INTO meetings (id,title,created_at,updated_at,folder_path) VALUES ('meeting-1','Call with Dana Whitfield',?,?,?)")
            .bind(now).bind(now).bind(folder.to_str().unwrap()).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO transcripts (id,meeting_id,transcript,timestamp) VALUES ('a','meeting-1',?,'')").bind(line).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO summary_processes (meeting_id,status,created_at,updated_at,result) VALUES ('meeting-1','completed','','','Dana Whitfield')").execute(&pool).await.unwrap();
        let notes = dir.path().join("notes");
        crate::notes::export_to(&pool, &notes, "meeting-1").await.unwrap();

        let report = clean_all(&pool, Some(&notes), |_, _| {}).await.unwrap();
        assert_eq!((report.meetings, report.changed, report.file_problems.len()), (1, 1, 0), "{report:?}");
        pool.close().await;
        for entry in walk(dir.path()) {
            assert!(!entry.to_string_lossy().contains("Dana"), "{entry:?}");
            let bytes = std::fs::read(&entry).unwrap();
            for secret in ["Dana", "Whitfield", "0142"] {
                assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "{secret} left in {entry:?}");
            }
        }
    }

    fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir).unwrap().flat_map(|e| {
            let p = e.unwrap().path();
            if p.is_dir() { walk(&p) } else { vec![p] }
        }).collect()
    }
}
