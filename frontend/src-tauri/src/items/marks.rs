//! "Mark this as important" during a recording, with a key or a button. A mark is only a time.

use super::{add_line, write_item};
use crate::state::AppState;
use crate::audio::recording_commands::get_recording_state;
use anyhow::Result;
use sqlx::SqlitePool;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Listener, Runtime, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

static MARKS: Mutex<Vec<f64>> = Mutex::new(Vec::new());
/// Items typed during this recording, and when. They are saved at once, without a meeting, so
/// nothing typed is lost if the recording is.
static TYPED: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());
/// People press the key just after hearing something.
const REACTION: f64 = 3.0;

fn marks() -> std::sync::MutexGuard<'static, Vec<f64>> {
    MARKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn typed() -> std::sync::MutexGuard<'static, Vec<(String, f64)>> {
    TYPED.lock().unwrap_or_else(|e| e.into_inner())
}

fn key() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyI)
}

/// Seconds since the start on the transcript's clock. On Linux that clock skips pauses.
async fn now() -> Option<f64> {
    let state = get_recording_state().await;
    if state["is_recording"] != true {
        return None;
    }
    state[if cfg!(target_os = "linux") { "active_duration" } else { "recording_duration" }].as_f64()
}

/// Returns how many marks this recording has.
#[tauri::command]
pub async fn mark_important<R: Runtime>(app: AppHandle<R>) -> Result<usize, String> {
    let at = now().await.ok_or("Nothing is being recorded.")?;
    let count = {
        let mut marks = marks();
        // A key held down or pressed twice is one mark.
        if marks.last().is_none_or(|last| at - last > 1.0) {
            marks.push(at);
        }
        marks.len()
    };
    let _ = app.emit("marked-important", count);
    Ok(count)
}

/// Save a note typed while recording. It joins the meeting when the recording is saved.
#[tauri::command]
pub async fn note_while_recording(state: State<'_, AppState>, text: String) -> Result<(), String> {
    let at = now().await.ok_or("Nothing is being recorded.")?;
    let id = write_item(state.db_manager.pool(), "fyi", &text, "", None).await.map_err(|e| e.to_string())?;
    typed().push((id, at));
    Ok(())
}

/// The key only belongs to the app while it records.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    app.listen_any("recording-started", move |_| {
        marks().clear();
        typed().clear();
        let result = handle.global_shortcut().on_shortcut(key(), |app, _, event| {
            if event.state == ShortcutState::Pressed {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = mark_important(app).await;
                });
            }
        });
        if let Err(e) = result {
            log::warn!("The mark key is not available: {e}");
        }
    });
    let handle = app.clone();
    app.listen_any("recording-stopped", move |_| {
        let _ = handle.global_shortcut().unregister(key());
    });
}

/// Attach this recording's marks to the meeting that was just saved.
pub async fn save(pool: &SqlitePool, meeting_id: &str) {
    let taken = std::mem::take(&mut *marks());
    if let Err(e) = store(pool, meeting_id, &taken).await {
        log::error!("Marks were not saved: {e}");
    }
    let taken = std::mem::take(&mut *typed());
    if let Err(e) = attach(pool, meeting_id, &taken).await {
        log::error!("Notes typed while recording were not added to the meeting: {e}");
    }
}

/// Move typed notes into the meeting, each beside the line being said at the time.
pub(super) async fn attach(pool: &SqlitePool, meeting_id: &str, typed: &[(String, f64)]) -> Result<()> {
    for (id, at) in typed {
        sqlx::query(
            "UPDATE items SET meeting_id = ?1, at = ?2, line_id = (SELECT id FROM transcripts
                WHERE meeting_id = ?1 AND audio_start_time IS NOT NULL
                ORDER BY audio_start_time > ?2, abs(audio_start_time - ?2) LIMIT 1)
             WHERE id = ?3 AND meeting_id = ''",
        )
        .bind(meeting_id).bind(at).bind(id).execute(pool).await?;
    }
    Ok(())
}

pub(super) async fn store(pool: &SqlitePool, meeting_id: &str, marks: &[f64]) -> Result<()> {
    for at in marks {
        sqlx::query("INSERT INTO meeting_marks (meeting_id, at) VALUES (?, ?)").bind(meeting_id).bind(at).execute(pool).await?;
    }
    apply(pool, meeting_id).await
}

/// The transcript line being said at each mark, unless the user dismissed it.
pub(super) async fn marked_lines(pool: &SqlitePool, meeting_id: Option<&str>) -> Result<std::collections::HashSet<String>> {
    let lines: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT (SELECT CASE WHEN EXISTS (SELECT 1 FROM items i WHERE i.line_id = t.id AND i.status = 'dismissed') THEN NULL ELSE t.id END
                 FROM transcripts t WHERE t.meeting_id = k.meeting_id AND t.audio_start_time IS NOT NULL
                 ORDER BY t.audio_start_time > max(k.at - ?2, 0), abs(t.audio_start_time - max(k.at - ?2, 0)) LIMIT 1)
         FROM meeting_marks k WHERE ?1 IS NULL OR k.meeting_id = ?1",
    )
    .bind(meeting_id)
    .bind(REACTION)
    .fetch_all(pool)
    .await?;
    Ok(lines.into_iter().flatten().collect())
}

/// Flag the item said at each mark, or suggest the line itself if there is none.
pub(super) async fn apply(pool: &SqlitePool, meeting_id: &str) -> Result<()> {
    let marks: Vec<f64> = sqlx::query_scalar("SELECT at FROM meeting_marks WHERE meeting_id = ? ORDER BY at").bind(meeting_id).fetch_all(pool).await?;
    for at in marks {
        let line: Option<(String, f64)> = sqlx::query_as(
            "SELECT id, audio_start_time FROM transcripts WHERE meeting_id = ?1 AND audio_start_time IS NOT NULL
             ORDER BY audio_start_time > ?2, abs(audio_start_time - ?2) LIMIT 1",
        )
        .bind(meeting_id)
        .bind((at - REACTION).max(0.0))
        .fetch_optional(pool)
        .await?;
        let Some((line, said)) = line else { continue };
        let item: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM items WHERE meeting_id = ?1 AND (line_id = ?2 OR abs(at - ?3) <= 15.0) AND status != 'dismissed'
             ORDER BY line_id = ?2 DESC, abs(at - ?3) LIMIT 1",
        )
        .bind(meeting_id)
        .bind(&line)
        .bind(said)
        .fetch_optional(pool)
        .await?;
        match item {
            Some((id,)) => {
                sqlx::query("UPDATE items SET important = 1 WHERE id = ?").bind(id).execute(pool).await?;
            }
            None => {
                let dismissed: Option<(i64,)> =
                    sqlx::query_as("SELECT 1 FROM items WHERE line_id = ? AND status = 'dismissed'").bind(&line).fetch_optional(pool).await?;
                if dismissed.is_none() {
                    add_line(pool, &line, "fyi", "suggested", true).await?;
                }
            }
        }
    }
    Ok(())
}
