//! Local Markdown notes: one file per meeting, in a folder the user picks (e.g. an Obsidian vault).
//!
//! Only the text between the BEGIN and END markers belongs to the app. Everything outside
//! them (frontmatter, tags, the user's own notes) is preserved when a note is refreshed.
//! A meeting in a project has its note in a folder with the project's name.

use crate::database::models::MeetingModel;
use crate::items::{self, projects::folder_path, Item};
use crate::policy;
use crate::state::AppState;
use chrono::{DateTime, Local, Utc};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_store::StoreExt;

const BEGIN: &str = "<!-- zdr-note-taker:begin (text between these markers is rewritten by the app) -->";
const END: &str = "<!-- zdr-note-taker:end -->";
/// Notes written before 0.14 have these until they are next refreshed.
const OLD_BEGIN: &str = "<!-- zero-audio-notes:begin (text between these markers is rewritten by the app) -->";
const OLD_END: &str = "<!-- zero-audio-notes:end -->";
const STORE_FILE: &str = "notes_preferences.json";
const FOLDER_KEY: &str = "folder";
/// Off for a new install, because these files are not encrypted. Missing means on: before 0.15
/// every install wrote them.
const ENABLED_KEY: &str = "enabled";

static WRITE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(sqlx::FromRow)]
struct Line {
    transcript: String,
    timestamp: String,
    audio_start_time: Option<f64>,
    audio_end_time: Option<f64>,
    speaker: Option<String>,
}

fn clean(text: &str) -> String {
    // Text from a meeting or model must not be able to forge our markers.
    text.replace("<!-- zdr-note-taker:", "<!- zdr-note-taker:").replace("<!-- zero-audio-notes:", "<!- zero-audio-notes:")
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

const PROJECT: &str = "Project: ";

fn render_body(title: &str, project: Option<&str>, typed: &str, items: &[Item], lines: &[Line]) -> String {
    let title = clean(title).split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = format!("{BEGIN}\n# {title}\n\n");
    let label = policy::get().classification_label.trim();
    if !label.is_empty() {
        out.push_str(&format!("{}\n\n", clean(label)));
    }
    if let Some(project) = project {
        out.push_str(&format!("{PROJECT}{}\n\n", clean(project)));
    }
    if !typed.trim().is_empty() {
        out.push_str(&format!("## Notes\n\n{}\n\n", clean(typed.trim())));
    }
    if !items.is_empty() {
        out.push_str("## Items\n\n");
        for (depth, item) in items::nested(items) {
            out.push_str(&"    ".repeat(depth));
            out.push_str(&clean(&items::note_line(item)));
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str("## Transcript\n\n");
    if lines.is_empty() {
        out.push_str("_No speech was transcribed._\n");
    }
    for line in lines {
        let time = line.audio_start_time.map(clock).unwrap_or_else(|| clean(&line.timestamp));
        let text = clean(&line.transcript).split_whitespace().collect::<Vec<_>>().join(" ");
        let speaker = line.speaker.as_deref().map(|s| format!(" {}:", clean(s))).unwrap_or_default();
        out.push_str(&format!("**{time}{speaker}** {text}\n\n"));
    }
    out.push_str(END);
    out
}

fn render_new(meeting_id: &str, created: DateTime<Utc>, lines: &[Line], body: &str) -> String {
    let minutes = lines.iter().filter_map(|l| l.audio_end_time).fold(0.0_f64, f64::max) / 60.0;
    format!(
        "---\nmeeting_id: {}\ndate: {}\nduration_minutes: {:.1}\naudio_retained: false\ntags:\n  - meeting\n---\n\n{}\n\n## My notes\n\n",
        serde_json::Value::from(meeting_id),
        created.with_timezone(&Local).format("%Y-%m-%dT%H:%M:%S"),
        minutes,
        body
    )
}

/// Where the app-owned block starts and ends, markers included.
fn block(text: &str) -> Option<(usize, usize)> {
    [(BEGIN, END), (OLD_BEGIN, OLD_END)].into_iter().find_map(|(begin, end)| {
        let start = text.find(begin)?;
        Some((start, start + text[start..].find(end)? + end.len()))
    })
}

/// Replace the app-owned block. Returns None if the user removed the markers,
/// in which case the file is left alone.
fn refresh(existing: &str, body: &str) -> Option<String> {
    let (start, end) = block(existing)?;
    Some(format!("{}{}{}", &existing[..start], body, &existing[end..]))
}

/// How much of the title fits, so the whole path stays under the 260 characters Windows programs expect.
fn title_room(home: &Path) -> usize {
    220usize.saturating_sub(home.to_string_lossy().chars().count()).clamp(20, 80)
}

fn file_name(title: &str, meeting_id: &str, created: DateTime<Utc>, room: usize) -> String {
    // Also strips characters that break Obsidian links: # ^ [ ] |
    let safe: String = title
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*#^[]".contains(c) { ' ' } else { c })
        .collect();
    let safe: String = safe.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(room).collect();
    let safe = safe.trim_matches(|c: char| c == '.' || c == ' ');
    let safe = if safe.is_empty() { "Meeting" } else { safe };
    format!("{} {}{}", created.with_timezone(&Local).format("%Y-%m-%d"), safe, suffix(meeting_id))
}

fn suffix(meeting_id: &str) -> String {
    let id: String = meeting_id.trim_start_matches("meeting-").chars()
        .filter(|c| c.is_ascii_alphanumeric()).take(12).collect();
    format!(" ({id}).md")
}

/// Projects go 4 levels deep; look a little further for notes the user moved.
const DEEPEST: usize = 12;

/// Find this meeting's note even if its title changed, anywhere in the notes folder.
/// The full id must appear in the file. Hidden folders such as .obsidian are skipped.
pub(crate) fn find_existing(folder: &Path, meeting_id: &str) -> std::io::Result<Option<(PathBuf, String)>> {
    let ending = suffix(meeting_id);
    let mut folders = std::collections::VecDeque::from([(folder.to_path_buf(), 0)]);
    while let Some((folder, depth)) = folders.pop_front() {
        let entries = match std::fs::read_dir(&folder) {
            Err(e) if depth == 0 => return Err(e),
            Err(_) => continue, // A folder the user keeps private is not ours to complain about.
            Ok(entries) => entries,
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir() {
                if depth < DEEPEST && !name.starts_with('.') {
                    folders.push_back((entry.path(), depth + 1));
                }
            } else if name.ends_with(&ending) {
                let text = std::fs::read_to_string(entry.path())?;
                if text.contains(meeting_id) {
                    return Ok(Some((entry.path(), text)));
                }
            }
        }
    }
    Ok(None)
}

/// True if the app put the note in this folder for a project, so the app may move it again.
/// A note the user moved somewhere else stays where it is.
fn placed_by_app(existing: &str, folder: &Path, parent: &Path) -> bool {
    let ours = block(existing).map_or("", |(start, end)| &existing[start..end]);
    let project = ours.lines().find_map(|l| l.strip_prefix(PROJECT));
    project.and_then(folder_path).is_some_and(|path| folder.join(path) == parent)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or("Notes path has no parent folder")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) async fn export_to(pool: &SqlitePool, folder: &Path, meeting_id: &str) -> Result<PathBuf, String> {
    let meeting: MeetingModel = sqlx::query_as(
        "SELECT id, title, created_at, updated_at, folder_path FROM meetings WHERE id = ?")
        .bind(meeting_id).fetch_optional(pool).await.map_err(|e| e.to_string())?
        .ok_or_else(|| "Meeting not found".to_string())?;
    let lines: Vec<Line> = sqlx::query_as(
        "SELECT t.transcript, t.timestamp, t.audio_start_time, t.audio_end_time, COALESCE(p.name, t.speaker) AS speaker
         FROM transcripts t
         LEFT JOIN meeting_speakers s ON s.meeting_id = t.meeting_id AND s.speaker = t.speaker
         LEFT JOIN people p ON p.id = s.person_id
         WHERE t.meeting_id = ? ORDER BY t.audio_start_time, t.timestamp, t.rowid")
        .bind(meeting_id).fetch_all(pool).await.map_err(|e| e.to_string())?;

    let project: Option<String> = sqlx::query_scalar(
        "SELECT p.path FROM project_paths p JOIN meetings m ON m.project_id = p.id WHERE m.id = ?")
        .bind(meeting_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let items = items::confirmed(pool, meeting_id).await.map_err(|e| e.to_string())?;

    let typed = typed_notes(pool, meeting_id).await.map_err(|e| e.to_string())?;
    let created = meeting.created_at.0;
    let body = render_body(&meeting.title, project.as_deref(), &typed, &items, &lines);
    let _guard = WRITE_LOCK.lock().await;
    std::fs::create_dir_all(folder).map_err(|e| format!("Could not create notes folder: {e}"))?;
    let home = project.as_deref().and_then(folder_path).map_or(folder.to_path_buf(), |path| folder.join(path));
    let existing = find_existing(folder, meeting_id).map_err(|e| e.to_string())?;
    let parent = existing.as_ref().and_then(|(path, _)| path.parent()).map(Path::to_path_buf);
    let home = match (&existing, &parent) {
        (Some((_, text)), Some(parent)) if parent != folder && !placed_by_app(text, folder, parent) => parent.clone(),
        _ => home,
    };
    std::fs::create_dir_all(&home).map_err(|e| format!("Could not create the project's folder: {e}"))?;
    let target = home.join(file_name(&meeting.title, meeting_id, created, title_room(&home)));
    match existing {
        Some((path, existing)) => {
            let text = refresh(&existing, &body).ok_or(
                "This note's markers were removed, so the app left it unchanged. Delete or move the file to create a fresh one.")?;
            write_atomic(&path, &text)?;
            remember_file(pool, &path, meeting_id).await?;
            if path != target && !target.exists() {
                remember_file(pool, &target, meeting_id).await?;
                std::fs::rename(&path, &target).map_err(|e| format!("Could not rename note: {e}"))?;
                let mut old = parent.filter(|p| *p != home);
                while let Some(dir) = old.filter(|d| d != folder && d.starts_with(folder)) {
                    if std::fs::remove_dir(&dir).is_err() { // Only works if it is empty.
                        break;
                    }
                    old = dir.parent().map(Path::to_path_buf);
                }
                return Ok(target);
            }
            Ok(path)
        }
        None => {
            if target.exists() {
                return Err("A different file already uses this note's name".into());
            }
            remember_file(pool, &target, meeting_id).await?;
            write_atomic(&target, &render_new(meeting_id, created, &lines, &body))?;
            Ok(target)
        }
    }
}

/// Before the file is there, so a crash in between leaves no file the app forgot.
async fn remember_file(pool: &SqlitePool, path: &Path, meeting_id: &str) -> Result<(), String> {
    sqlx::query("INSERT OR REPLACE INTO note_files (path, meeting_id) VALUES (?, ?)")
        .bind(path.to_string_lossy().as_ref()).bind(meeting_id).execute(pool).await.map(|_| ()).map_err(|e| e.to_string())
}

/// Delete every note the app wrote about a meeting, with what the user added to it.
pub async fn delete_files(pool: &SqlitePool, folder: Option<&Path>, meeting_id: &str) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().await;
    let known: Vec<String> = sqlx::query_scalar("SELECT path FROM note_files WHERE meeting_id = ?")
        .bind(meeting_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let mut files: Vec<PathBuf> = known.into_iter().map(PathBuf::from).collect();
    // One the user moved within the folder, or an older version wrote.
    if let Some(folder) = folder.filter(|f| f.is_dir()) {
        while let Some((path, _)) = find_existing(folder, meeting_id).map_err(|e| format!("The notes folder could not be read: {e}"))? {
            remove_note(&path, meeting_id)?;
        }
    }
    files.dedup();
    for path in files {
        remove_note(&path, meeting_id)?;
    }
    sqlx::query("DELETE FROM note_files WHERE meeting_id = ?").bind(meeting_id).execute(pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

fn remove_note(path: &Path, meeting_id: &str) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("The note \"{}\" could not be deleted, so the meeting was kept. Close it in other programs and try again. ({e})", path.display());
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failed(e)),
        // The user may have put another file under this name.
        Ok(text) if !text.contains(meeting_id) => Ok(()),
        Ok(_) => std::fs::remove_file(path).map_err(failed),
    }
}

/// Every note the app wrote in a folder, with the meeting it is about.
fn app_notes(folder: &Path, meetings: &[String]) -> Vec<(PathBuf, String)> {
    let endings: std::collections::HashMap<String, &String> = meetings.iter().map(|id| (suffix(id), id)).collect();
    let mut out = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < DEEPEST && !name.starts_with('.') {
                    folders.push((entry.path(), depth + 1));
                }
            } else if let Some(id) = name.rfind(" (").and_then(|at| endings.get(&name[at..])) {
                if std::fs::read_to_string(entry.path()).is_ok_and(|text| text.contains(*id)) {
                    out.push((entry.path(), (*id).clone()));
                }
            }
        }
    }
    out
}

/// Older versions did not write down where their notes are.
pub async fn remember_all(pool: &SqlitePool, folder: &Path) -> Result<(), String> {
    let meetings: Vec<String> = sqlx::query_scalar("SELECT id FROM meetings").fetch_all(pool).await.map_err(|e| e.to_string())?;
    for (path, id) in app_notes(folder, &meetings) {
        remember_file(pool, &path, &id).await?;
    }
    Ok(())
}

/// Move the app's notes, and nothing else, to another folder. Returns how many stayed.
async fn move_notes(pool: &SqlitePool, from: &Path, to: &Path) -> Result<usize, String> {
    let meetings: Vec<String> = sqlx::query_scalar("SELECT id FROM meetings").fetch_all(pool).await.map_err(|e| e.to_string())?;
    let _guard = WRITE_LOCK.lock().await;
    let mut stayed = 0;
    for (path, id) in app_notes(from, &meetings) {
        let target = to.join(path.strip_prefix(from).unwrap_or(&path));
        if target.starts_with(from) && from.starts_with(to) || target == path {
            continue;
        }
        remember_file(pool, &target, &id).await?;
        let moved = target.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| crate::moved::move_file(&path, &target));
        if let Err(e) = moved {
            log::warn!("A note was not moved: {e}");
            stayed += 1;
            continue;
        }
        sqlx::query("DELETE FROM note_files WHERE path = ?").bind(path.to_string_lossy().as_ref()).execute(pool).await.map_err(|e| e.to_string())?;
        let mut old = path.parent().map(Path::to_path_buf);
        while let Some(dir) = old.filter(|d| d != from && d.starts_with(from)) {
            if std::fs::remove_dir(&dir).is_err() {
                break;
            }
            old = dir.parent().map(Path::to_path_buf);
        }
    }
    Ok(stayed)
}

/// The cloud service that copies this folder, if its path shows one.
fn synced_by(folder: &Path, cloud: &[(PathBuf, &'static str)]) -> Option<&'static str> {
    if let Some((_, name)) = cloud.iter().find(|(root, _)| !root.as_os_str().is_empty() && folder.starts_with(root)) {
        return Some(name);
    }
    folder.components().find_map(|part| {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        [("onedrive", "OneDrive"), ("dropbox", "Dropbox"), ("google drive", "Google Drive"), ("googledrive", "Google Drive"), ("my drive", "Google Drive"),
         ("icloud", "iCloud"), ("mobile documents", "iCloud"), ("cloudstorage", "a cloud service"), ("nextcloud", "Nextcloud"), ("pcloud", "pCloud")]
            .into_iter().find(|(start, _)| part.starts_with(start)).map(|(_, name)| name)
            .or_else(|| (part == "box" || part == "box sync").then_some("Box"))
    })
}

pub fn sync_service(folder: &Path) -> Option<&'static str> {
    let mut cloud: Vec<(PathBuf, &'static str)> = ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
        .into_iter().filter_map(|name| Some((PathBuf::from(std::env::var_os(name)?), "OneDrive"))).collect();
    // With "Desktop and Documents" on, iCloud leaves these in its own folder too.
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        for name in ["Documents", "Desktop"] {
            if home.join("Library/Mobile Documents/com~apple~CloudDocs").join(name).exists() {
                cloud.push((home.join(name), "iCloud"));
            }
        }
    }
    // A link can lead into a synced folder.
    let real = folder.ancestors().find_map(|f| f.canonicalize().ok()).unwrap_or_default();
    cloud.extend(cloud.clone().into_iter().filter_map(|(root, name)| Some((root.canonicalize().ok()?, name))));
    synced_by(folder, &cloud).or_else(|| synced_by(&real, &cloud))
}

fn enabled<R: Runtime>(app: &AppHandle<R>) -> bool {
    policy::allow_export().is_ok()
        && app.store(STORE_FILE).ok().and_then(|s| s.get(ENABLED_KEY)).and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Where a new install puts notes once the user turns them on: not in Documents, which often syncs.
pub fn start_private<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    if store.get(FOLDER_KEY).is_none() && store.get(ENABLED_KEY).is_none() {
        store.set(ENABLED_KEY, false);
        store.set(FOLDER_KEY, private_folder().to_string_lossy().into_owned());
        store.save().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn private_folder() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join("zdr-note-taker")
}

/// The folder to look for notes in, also when writing them is off.
pub fn current_folder<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    notes_folder(app).ok()
}

pub(crate) fn notes_folder<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let fixed = &policy::get().notes_folder;
    if !fixed.is_empty() {
        return Ok(policy::expand(fixed));
    }
    let saved = app.store(STORE_FILE).map_err(|e| e.to_string())?
        .get(FOLDER_KEY)
        .and_then(|v| v.as_str().map(PathBuf::from));
    Ok(saved.filter(|f| !crate::moved::is_old_home(f)).unwrap_or_else(crate::moved::home))
}

fn allowed_folder(folder: PathBuf) -> Result<PathBuf, String> {
    match sync_service(&folder).filter(|_| policy::get().block_synced_folders) {
        Some(service) => Err(format!("Your organization does not allow notes in a folder that {service} copies.")),
        None => Ok(folder),
    }
}

/// Export after a save. A failure is logged and never blocks the meeting itself from saving.
pub async fn auto_export<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, meeting_id: &str) {
    if meeting_id.is_empty() {
        return; // An item without a meeting has no note.
    }
    if !enabled(app) {
        return;
    }
    let result = match notes_folder(app).and_then(allowed_folder) {
        Ok(folder) => export_to(pool, &folder, meeting_id).await,
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        log::warn!("Markdown note not updated for {meeting_id}: {e}");
    }
}

/// What the user typed about a meeting in the app.
async fn typed_notes(pool: &SqlitePool, meeting_id: &str) -> sqlx::Result<String> {
    let text: Option<Option<String>> = sqlx::query_scalar("SELECT notes_markdown FROM meeting_notes WHERE meeting_id = ?")
        .bind(meeting_id).fetch_optional(pool).await?;
    Ok(text.flatten().unwrap_or_default())
}

async fn set_typed_notes(pool: &SqlitePool, meeting_id: &str, text: &str) -> Result<(), String> {
    if text.len() > 200_000 {
        return Err("These notes are too long. The limit is 200,000 characters.".into());
    }
    let saved = sqlx::query(
        "INSERT INTO meeting_notes (meeting_id, notes_markdown, created_at, updated_at)
         SELECT id, ?2, ?3, ?3 FROM meetings WHERE id = ?1
         ON CONFLICT (meeting_id) DO UPDATE SET notes_markdown = ?2, notes_json = NULL, updated_at = ?3")
        .bind(meeting_id).bind(text).bind(Utc::now()).execute(pool).await.map_err(|e| e.to_string())?;
    if saved.rows_affected() == 0 { Err("This meeting no longer exists.".into()) } else { Ok(()) }
}

#[tauri::command]
pub async fn get_typed_notes(state: tauri::State<'_, AppState>, meeting_id: String) -> Result<String, String> {
    typed_notes(state.db_manager.pool(), &meeting_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_typed_notes<R: Runtime>(
    app: AppHandle<R>, state: tauri::State<'_, AppState>, meeting_id: String, text: String,
) -> Result<(), String> {
    let pool = state.db_manager.pool();
    set_typed_notes(pool, &meeting_id, &text).await?;
    auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

#[derive(serde::Serialize)]
pub struct NotesSetting {
    enabled: bool,
    folder: String,
    /// The cloud service that copies the folder.
    synced: Option<&'static str>,
    /// Why notes cannot be written there.
    problem: Option<String>,
}

#[tauri::command]
pub async fn get_notes_setting<R: Runtime>(app: AppHandle<R>) -> Result<NotesSetting, String> {
    let folder = notes_folder(&app)?;
    Ok(NotesSetting {
        enabled: enabled(&app),
        folder: folder.to_string_lossy().into_owned(),
        synced: sync_service(&folder),
        problem: allowed_folder(folder).err(),
    })
}

#[tauri::command]
pub async fn set_notes_enabled<R: Runtime>(app: AppHandle<R>, state: tauri::State<'_, AppState>, on: bool) -> Result<(), String> {
    if on {
        policy::allow_export()?;
    }
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set(ENABLED_KEY, on);
    store.save().map_err(|e| e.to_string())?;
    crate::audit::note(&app, "markdown_notes", if on { "on=true" } else { "on=false" }).await;
    if on {
        // Meetings from while it was off.
        let pool = state.db_manager.pool();
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM meetings").fetch_all(pool).await.map_err(|e| e.to_string())?;
        for id in ids {
            auto_export(&app, pool, &id).await;
        }
    }
    Ok(())
}

/// The Markdown files of all meetings. The meetings stay in the app.
#[tauri::command]
pub async fn delete_note_files<R: Runtime>(app: AppHandle<R>, state: tauri::State<'_, AppState>) -> Result<(), String> {
    policy::allow_deletion()?;
    let pool = state.db_manager.pool();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM meetings WHERE on_hold = 0").fetch_all(pool).await.map_err(|e| e.to_string())?;
    let folder = current_folder(&app);
    for id in &ids {
        delete_files(pool, folder.as_deref(), id).await?;
    }
    crate::audit::note(&app, "markdown_notes_deleted", "").await;
    Ok(())
}

/// Pick a folder, or take the private one. The app's notes move along. Returns how many stayed
/// behind, or nothing if the user changed their mind.
#[tauri::command]
pub async fn change_notes_folder<R: Runtime>(app: AppHandle<R>, state: tauri::State<'_, AppState>, private: bool) -> Result<Option<usize>, String> {
    if !policy::get().notes_folder.is_empty() {
        return Err("Your organization chose the notes folder.".into());
    }
    let folder = if private {
        private_folder()
    } else {
        let Some(picked) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
        picked.into_path().map_err(|e| e.to_string())?
    };
    let folder = allowed_folder(folder)?;
    let old = notes_folder(&app)?;
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set(FOLDER_KEY, folder.to_string_lossy().into_owned());
    store.save().map_err(|e| e.to_string())?;
    crate::audit::note(&app, "notes_folder_changed", if sync_service(&folder).is_some() { "synced=true" } else { "synced=false" }).await;
    move_notes(state.db_manager.pool(), &old, &folder).await.map(Some)
}

#[tauri::command]
pub async fn open_notes_folder<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    let folder = notes_folder(&app)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    open::that(folder).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "meeting-1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed";

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1)
            .connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let now = Utc::now();
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at) VALUES (?, ?, ?, ?)")
            .bind(ID).bind("Budget: Q1 [draft]").bind(now).bind(now).execute(&pool).await.unwrap();
        for (i, (text, start)) in [("Second line", 65.0), ("First line", 1.0)].iter().enumerate() {
            sqlx::query("INSERT INTO transcripts (id, meeting_id, transcript, timestamp, audio_start_time, audio_end_time) VALUES (?, ?, ?, '', ?, ?)")
                .bind(format!("t{i}")).bind(ID).bind(text).bind(start).bind(start + 5.0)
                .execute(&pool).await.unwrap();
        }
        pool
    }

    fn files(dir: &Path) -> usize { std::fs::read_dir(dir).unwrap().count() }

    #[tokio::test]
    async fn creates_then_refreshes_and_keeps_user_edits() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let first = export_to(&pool, dir.path(), ID).await.unwrap();
        let text = std::fs::read_to_string(&first).unwrap();
        assert!(first.file_name().unwrap().to_str().unwrap().contains("Budget Q1 draft"));
        assert!(text.contains("audio_retained: false") && !text.contains("Summary"));
        assert!(text.find("**00:01** First line").unwrap() < text.find("**01:05** Second line").unwrap());

        std::fs::write(&first, text.replace("  - meeting\n", "  - meeting\n  - finance\n") + "Call Dana.\n").unwrap();
        sqlx::query("UPDATE transcripts SET speaker = 'Speaker 2' WHERE id = 't0'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE meetings SET title = 'Budget review' WHERE id = ?").bind(ID).execute(&pool).await.unwrap();
        let second = export_to(&pool, dir.path(), ID).await.unwrap();
        let text = std::fs::read_to_string(&second).unwrap();
        assert!(second.file_name().unwrap().to_str().unwrap().contains("Budget review"));
        assert!(!first.exists());
        assert_eq!(files(dir.path()), 1);
        assert!(text.contains("**01:05 Speaker 2:** Second line") && text.contains("  - finance") && text.ends_with("Call Dana.\n"));
    }

    #[tokio::test]
    async fn a_project_moves_the_note_but_not_one_the_user_moved() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let run = |sql: &'static str| { let pool = pool.clone(); async move { sqlx::query(sql).execute(&pool).await.unwrap(); } };
        let first = export_to(&pool, dir.path(), ID).await.unwrap();
        std::fs::write(&first, std::fs::read_to_string(&first).unwrap() + "Mine.\n").unwrap();
        run("INSERT INTO projects (id, name) VALUES (1, 'Fence: phase 2')").await;
        run("UPDATE meetings SET project_id = 1").await;
        run("INSERT INTO people (id, name) VALUES (1, 'Dana')").await;
        run("UPDATE transcripts SET speaker = 'Speaker 1' WHERE id = 't0'").await;
        run("INSERT INTO meeting_speakers SELECT id, 'Speaker 1', 1 FROM meetings").await;
        run("INSERT INTO items (id, meeting_id, kind, text, owner_speaker, due, at, status, created_at)
             SELECT 'i', id, 'action', 'Send the form', 'Speaker 1', '2027-01-05', 65.0, 'accepted', '' FROM meetings").await;
        run("INSERT INTO items (id, meeting_id, kind, text, status, created_at)
             SELECT 'j', id, 'fyi', 'Not confirmed', 'suggested', '' FROM meetings").await;
        let second = export_to(&pool, dir.path(), ID).await.unwrap();
        assert!(!first.exists() && second.parent().unwrap().ends_with("Fence phase 2"));
        let text = std::fs::read_to_string(&second).unwrap();
        assert!(text.contains("- [ ] **Action:** Send the form (Dana, due Jan 5, 2027) [01:05]"), "{text}");
        assert!(text.contains("**01:05 Dana:** Second line") && text.ends_with("Mine.\n") && !text.contains("Not confirmed"));

        run("UPDATE projects SET name = 'Roof'").await;
        let third = export_to(&pool, dir.path(), ID).await.unwrap();
        assert!(third.parent().unwrap().ends_with("Roof") && !second.parent().unwrap().exists());

        let mine = dir.path().join("Archive");
        std::fs::create_dir(&mine).unwrap();
        std::fs::rename(&third, mine.join(third.file_name().unwrap())).unwrap();
        assert_eq!(export_to(&pool, dir.path(), ID).await.unwrap().parent().unwrap(), mine);
        std::fs::rename(mine.join(third.file_name().unwrap()), &third).unwrap();

        run("UPDATE meetings SET project_id = NULL").await;
        assert_eq!(export_to(&pool, dir.path(), ID).await.unwrap(), first);
        assert_eq!(files(dir.path()), 2); // the note and Archive
    }

    #[tokio::test]
    async fn sub_items_become_folders_inside_folders() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let run = |sql: &'static str| { let pool = pool.clone(); async move { sqlx::query(sql).execute(&pool).await.unwrap(); } };
        run("INSERT INTO projects (id, name, parent_id) VALUES (1, 'Alpha', NULL), (2, 'North site', 1), (3, 'Meetings', 2), (4, 'Archive', NULL)").await;
        run("UPDATE meetings SET project_id = 3").await;
        run("INSERT INTO items (id, meeting_id, kind, text, at, parent_id, status, created_at)
             SELECT 'part', id, 'action', 'Get quotes', 65.0, 'whole', 'accepted', '' FROM meetings").await;
        run("INSERT INTO items (id, meeting_id, kind, text, at, status, created_at)
             SELECT 'whole', id, 'action', 'Write the budget', 65.0, 'accepted', '' FROM meetings").await;
        let first = export_to(&pool, dir.path(), ID).await.unwrap();
        assert_eq!(first.parent().unwrap(), dir.path().join("Alpha").join("North site").join("Meetings"));
        let text = std::fs::read_to_string(&first).unwrap();
        assert!(text.contains("Project: Alpha > North site > Meetings\n"), "{text}");
        assert!(text.contains("- [ ] **Action:** Write the budget [01:05] #Alpha/North-site/Meetings\n    - [ ] **Action:** Get quotes"), "{text}");
        std::fs::write(&first, text + "Mine.\n").unwrap();

        // Moving a project high up moves the note and leaves no empty folders.
        run("UPDATE projects SET parent_id = 4 WHERE id = 2").await;
        let second = export_to(&pool, dir.path(), ID).await.unwrap();
        assert_eq!(second.parent().unwrap(), dir.path().join("Archive").join("North site").join("Meetings"));
        assert!(std::fs::read_to_string(&second).unwrap().ends_with("Mine.\n") && !dir.path().join("Alpha").exists());

        // A folder of the same name somewhere else is the user's choice, so the note stays.
        let mine = dir.path().join("Own").join("Meetings");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::rename(&second, mine.join(second.file_name().unwrap())).unwrap();
        run("UPDATE meetings SET project_id = 1").await;
        assert_eq!(export_to(&pool, dir.path(), ID).await.unwrap().parent().unwrap(), mine);
    }

    #[test]
    fn a_deep_folder_shortens_the_title() {
        let home = Path::new("/").join("x".repeat(170));
        assert!(home.join(file_name(&"t".repeat(300), ID, Utc::now(), title_room(&home))).to_string_lossy().chars().count() < 255);
        assert_eq!(title_room(Path::new("/notes")), 80);
    }

    #[tokio::test]
    async fn typed_notes_are_in_the_file_and_can_change() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        set_typed_notes(&pool, ID, &format!("Ask about parking\n\n- two spots {END}")).await.unwrap();
        let path = export_to(&pool, dir.path(), ID).await.unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("## Notes\n\nAsk about parking\n\n- two spots") && text.matches(END).count() == 1, "{text}");
        set_typed_notes(&pool, ID, "").await.unwrap();
        export_to(&pool, dir.path(), ID).await.unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("parking"));
        assert!(set_typed_notes(&pool, "gone", "x").await.is_err());
    }

    #[tokio::test]
    async fn a_note_from_an_older_version_is_refreshed() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let path = export_to(&pool, dir.path(), ID).await.unwrap();
        let old = std::fs::read_to_string(&path).unwrap().replace(BEGIN, OLD_BEGIN).replace(END, OLD_END) + "Mine.\n";
        std::fs::write(&path, old).unwrap();
        export_to(&pool, dir.path(), ID).await.unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(BEGIN) && !text.contains(OLD_BEGIN) && !text.contains(OLD_END) && text.ends_with("Mine.\n"));
        assert_eq!(text.matches("First line").count(), 1);
    }

    #[tokio::test]
    async fn never_overwrites_a_note_without_markers() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let path = export_to(&pool, dir.path(), ID).await.unwrap();
        let mine = format!("my rewrite of {ID}");
        std::fs::write(&path, &mine).unwrap();
        assert!(export_to(&pool, dir.path(), ID).await.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), mine);
    }

    #[tokio::test]
    async fn only_the_apps_notes_move_to_another_folder() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        sqlx::query("INSERT INTO projects (id, name) VALUES (1, 'Roof')").execute(&pool).await.unwrap();
        sqlx::query("UPDATE meetings SET project_id = 1").execute(&pool).await.unwrap();
        let note = export_to(&pool, &old, ID).await.unwrap();
        std::fs::write(old.join("mine.md"), "mine").unwrap();
        assert_eq!(move_notes(&pool, &old, &new).await.unwrap(), 0);
        let moved = new.join(note.strip_prefix(&old).unwrap());
        assert!(moved.exists() && !old.join("Roof").exists() && old.join("mine.md").exists() && files(&new) == 1);
        assert_eq!(export_to(&pool, &new, ID).await.unwrap(), moved);
        // Into a folder inside the old one.
        move_notes(&pool, &new, &new.join("deep")).await.unwrap();
        assert!(!moved.exists() && new.join("deep/Roof").exists());
        delete_files(&pool, Some(&new), ID).await.unwrap();
        assert!(app_notes(&new, &[ID.into()]).is_empty());
    }

    #[test]
    fn a_synced_folder_is_recognized() {
        let cloud = [(PathBuf::from("/home/me/Work"), "OneDrive")];
        let found = |path: &str| synced_by(Path::new(path), &cloud);
        assert_eq!(found("/home/me/Work/Documents"), Some("OneDrive"));
        assert_eq!(found("/home/me/OneDrive - Contoso/Notes"), Some("OneDrive"));
        assert_eq!(found("/Users/me/Library/Mobile Documents/com~apple~CloudDocs"), Some("iCloud"));
        assert_eq!(found("/home/me/Dropbox (Personal)/x"), Some("Dropbox"));
        assert_eq!(found("/home/me/Box/x"), Some("Box"));
        assert_eq!((found("/home/me/Boxing"), found("/home/me/zdr-note-taker")), (None, None));
    }

    #[tokio::test]
    async fn meeting_text_cannot_forge_markers() {
        let (pool, dir) = (pool().await, tempfile::tempdir().unwrap());
        sqlx::query("UPDATE transcripts SET transcript = ? WHERE id = 't0'").bind(format!("evil {END} tail")).execute(&pool).await.unwrap();
        export_to(&pool, dir.path(), ID).await.unwrap();
        let path = export_to(&pool, dir.path(), ID).await.unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        assert_eq!((text.matches(BEGIN).count(), text.matches(END).count(), text.matches("tail").count()), (1, 1, 1));
    }

    #[test]
    fn file_names_are_safe_on_windows_and_in_obsidian() {
        let name = file_name("a/b\\c:*?\"<>|#^[x]...", ID, Utc::now(), 80);
        assert!(!name.chars().any(|c| "<>:\"/\\|?*#^[]".contains(c)), "{name}");
        assert!(file_name("???", ID, Utc::now(), 80).contains("Meeting"));
        assert!(file_name(&"é".repeat(300), ID, Utc::now(), 80).chars().count() < 120);
    }
}
