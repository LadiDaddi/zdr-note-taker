use log::{error, info};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

use super::manager::DatabaseManager;
use crate::state::AppState;
use crate::{audit, notes, records, vault};

pub fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| format!("Failed to get app data dir: {e}"))?.join(vault::DATABASE))
}

/// Open the database if there is one. If it cannot be opened the app still starts, and the
/// interface asks for the recovery key.
pub async fn initialize_database_on_startup(app: &AppHandle) -> Result<(), String> {
    let path = path(app)?;
    if !vault::exists(&path) {
        info!("First launch: no database yet");
        return Ok(());
    }
    try_open(app).await;
    Ok(())
}

async fn try_open(app: &AppHandle) {
    let result = match path(app) {
        Ok(path) => vault::open(&path).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(db) => opened(app, db).await,
        Err(reason) => {
            error!("The database stays closed: {reason}");
            vault::set_locked(Some(reason));
        }
    }
}

/// What must happen each time before the interface shows meetings.
pub async fn opened(app: &AppHandle, db_manager: DatabaseManager) {
    let pool = db_manager.pool().clone();
    app.manage(AppState { db_manager });
    vault::set_locked(None);
    crate::moved::move_files(Some(&pool)).await;
    if let Err(e) = records::absorb_transcript_files(&pool).await {
        error!("Old transcript files were not checked: {e}");
    }
    if let Some(folder) = notes::current_folder(app) {
        if let Err(e) = notes::remember_all(&pool, &folder).await {
            error!("The notes folder was not checked: {e}");
        }
    }
    audit::record(&pool, "app_started", "", concat!("version=", env!("CARGO_PKG_VERSION"))).await;
    if let Some(problem) = crate::policy::problem() {
        error!("The organization's policy could not be read: {problem}");
        audit::record(&pool, "policy_unreadable", "", "").await;
    }
}

#[derive(Serialize)]
pub struct Lock {
    /// Why the database is closed. Empty if it is open or not there yet.
    reason: Option<String>,
}

#[tauri::command]
pub fn get_database_lock() -> Lock {
    Lock { reason: vault::locked() }
}

/// After the system's key store is available again, or with the key the user typed.
#[tauri::command]
pub async fn unlock_database(app: AppHandle, recovery_key: Option<String>) -> Result<(), String> {
    if app.try_state::<AppState>().is_some() {
        return Ok(());
    }
    match recovery_key {
        Some(written) => {
            let db = vault::recover(&path(&app)?, &written).await?;
            opened(&app, db).await;
            audit::note(&app, "recovery_key_used", "").await;
        }
        None => try_open(&app).await,
    }
    vault::locked().map_or(Ok(()), Err)
}

/// Keep the locked database under another name and start empty.
#[tauri::command]
pub async fn start_over(app: AppHandle) -> Result<(), String> {
    if app.try_state::<AppState>().is_some() {
        return Err("The database is open.".into());
    }
    vault::set_aside(&path(&app)?)?;
    try_open(&app).await;
    vault::locked().map_or(Ok(()), Err)?;
    audit::note(&app, "started_over", "").await;
    Ok(())
}

#[derive(Serialize)]
pub struct Protection {
    key_in_system_store: bool,
}

#[tauri::command]
pub fn get_protection(app: AppHandle) -> Result<Protection, String> {
    Ok(Protection { key_in_system_store: vault::key_is_protected(&path(&app)?) })
}

#[tauri::command]
pub async fn get_recovery_key(app: AppHandle) -> Result<String, String> {
    let key = vault::recovery_key(&path(&app)?).await?;
    audit::note(&app, "recovery_key_shown", "").await;
    Ok(key)
}
