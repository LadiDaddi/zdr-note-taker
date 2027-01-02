//! Projects, which can hold other projects. Choosing one always means it and everything below it.

use super::*;

const DEEPEST: i64 = 4;
/// Windows programs struggle with paths over 260 characters, so folders may use this much.
const LONGEST: usize = 120;
/// Between the names in a path. Names cannot contain it.
const STEP: &str = " > ";

#[derive(sqlx::FromRow, Serialize)]
pub struct Project {
    id: i64,
    name: String,
    parent_id: Option<i64>,
    /// Directly in this project, not counting the ones below.
    meetings: i64,
}

#[tauri::command]
pub async fn get_projects(state: State<'_, AppState>) -> Result<Vec<Project>, String> {
    // Oldest first, so outline numbers stay put when a project is added.
    sqlx::query_as("SELECT id, name, parent_id, (SELECT COUNT(*) FROM meetings WHERE project_id = projects.id) AS meetings FROM projects ORDER BY id")
        .fetch_all(state.db_manager.pool()).await.map_err(told)
}

/// Which project each meeting is in, for the meeting list.
#[tauri::command]
pub async fn get_meeting_projects(state: State<'_, AppState>) -> Result<HashMap<String, i64>, String> {
    let rows: Vec<(String, i64)> = sqlx::query_as("SELECT id, project_id FROM meetings WHERE project_id IS NOT NULL")
        .fetch_all(state.db_manager.pool()).await.map_err(told)?;
    Ok(rows.into_iter().collect())
}

#[derive(sqlx::FromRow, Serialize)]
pub struct OutlineMeeting {
    id: String,
    title: String,
    created_at: DateTimeUtc,
    project_id: i64,
}

#[derive(Serialize)]
pub struct Outline {
    pub(super) meetings: Vec<OutlineMeeting>,
    pub(super) items: Vec<Item>,
}

/// Every meeting in a project and every confirmed item, oldest first. The interface numbers them.
pub(super) async fn outline(pool: &SqlitePool) -> Result<Outline> {
    Ok(Outline {
        meetings: sqlx::query_as("SELECT id, title, created_at, project_id FROM meetings WHERE project_id IS NOT NULL ORDER BY created_at, id")
            .fetch_all(pool).await?,
        items: fetch(
            pool,
            "WHERE i.status IN ('accepted', 'done') AND COALESCE(i.project_id, m.project_id) IS NOT NULL ORDER BY COALESCE(m.created_at, i.created_at), i.at, i.rowid",
            &[],
        ).await?,
    })
}

#[tauri::command]
pub async fn get_outline(state: State<'_, AppState>) -> Result<Outline, String> {
    outline(state.db_manager.pool()).await.map_err(told)
}

/// The notes folder for a project. None if the name leaves nothing usable.
pub(crate) fn folder_name(project: &str) -> Option<String> {
    let safe: String = project.chars().map(|c| if c.is_control() || "<>:\"/\\|?*#^[]".contains(c) { ' ' } else { c }).collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = safe.trim_matches(|c| c == '.' || c == ' ').to_string();
    // Windows refuses these as folder names.
    let base = safe.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit()));
    (!safe.is_empty() && !device).then_some(safe)
}

/// "Project > Sub-item" as Project/Sub-item.
pub(crate) fn folder_path(path: &str) -> Option<std::path::PathBuf> {
    path.split(STEP).map(folder_name).collect()
}

/// "Main plan > Part A" as #Main-plan/Part-A, a nested tag in Obsidian.
pub(super) fn tag(path: &str) -> String {
    let parts: Vec<String> = path.split(STEP).map(|p| p.split_whitespace().collect::<Vec<_>>().join("-")).collect();
    format!("#{}", parts.join("/"))
}

fn project_name(text: &str) -> Result<String, String> {
    let name = name(text)?;
    folder_name(&name).ok_or("That name cannot be used for a folder. Try another.")?;
    Ok(name)
}

fn taken_here(e: sqlx::Error) -> String {
    match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => "That name is already used at this level.".into(),
        _ => told(e),
    }
}

/// Refuse a tree that would make folders too deep or too long for Windows.
async fn check_size(tx: &mut sqlx::SqliteConnection, branch: i64) -> Result<(), String> {
    let paths: Vec<(String, i64)> = sqlx::query_as(
        "SELECT path, depth FROM project_paths WHERE id IN (SELECT id FROM project_branches WHERE root = ?)")
        .bind(branch).fetch_all(tx).await.map_err(told)?;
    if paths.iter().any(|(_, depth)| *depth > DEEPEST) {
        return Err(format!("Projects can go {DEEPEST} levels deep."));
    }
    if paths.iter().any(|(path, _)| path.chars().count() > LONGEST) {
        return Err("Together these names are too long for a folder. Use shorter ones.".into());
    }
    Ok(())
}

pub(super) async fn add(pool: &SqlitePool, new_name: &str, parent_id: Option<i64>) -> Result<i64, String> {
    let name = project_name(new_name)?;
    let mut tx = pool.begin().await.map_err(told)?;
    if let Some(parent) = parent_id {
        let found: Option<i64> = sqlx::query_scalar("SELECT id FROM projects WHERE id = ?").bind(parent)
            .fetch_optional(&mut *tx).await.map_err(told)?;
        found.ok_or("That project no longer exists.")?;
    }
    let id = sqlx::query("INSERT INTO projects (name, parent_id) VALUES (?, ?)").bind(name).bind(parent_id)
        .execute(&mut *tx).await.map_err(taken_here)?.last_insert_rowid();
    check_size(&mut tx, id).await?;
    tx.commit().await.map_err(told)?;
    Ok(id)
}

pub(super) async fn rename(pool: &SqlitePool, id: i64, new_name: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(told)?;
    sqlx::query("UPDATE projects SET name = ? WHERE id = ?").bind(project_name(new_name)?).bind(id)
        .execute(&mut *tx).await.map_err(taken_here)?;
    check_size(&mut tx, id).await?;
    tx.commit().await.map_err(told)
}

/// Put a project, with everything in it, inside another one. None makes it a main project.
pub(super) async fn relocate(pool: &SqlitePool, id: i64, parent_id: Option<i64>) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(told)?;
    if let Some(parent) = parent_id {
        let inside: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM project_branches WHERE root = ? AND id = ?)")
            .bind(id).bind(parent).fetch_one(&mut *tx).await.map_err(told)?;
        if inside {
            return Err("A project cannot go inside itself.".into());
        }
        let found: Option<i64> = sqlx::query_scalar("SELECT id FROM projects WHERE id = ?").bind(parent)
            .fetch_optional(&mut *tx).await.map_err(told)?;
        found.ok_or("That project no longer exists.")?;
    }
    sqlx::query("UPDATE projects SET parent_id = ? WHERE id = ?").bind(parent_id).bind(id)
        .execute(&mut *tx).await.map_err(taken_here)?;
    check_size(&mut tx, id).await?;
    tx.commit().await.map_err(told)
}

/// Nothing inside is lost: sub-items, meetings and items move up one level.
pub(super) async fn delete(pool: &SqlitePool, id: i64) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(told)?;
    let parent: Option<i64> = sqlx::query_scalar("SELECT parent_id FROM projects WHERE id = ?").bind(id)
        .fetch_optional(&mut *tx).await.map_err(told)?.flatten();
    // First, so a sub-item may take over the name.
    sqlx::query("DELETE FROM projects WHERE id = ?").bind(id).execute(&mut *tx).await.map_err(told)?;
    sqlx::query("UPDATE projects SET parent_id = ? WHERE parent_id = ?").bind(parent).bind(id).execute(&mut *tx).await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.is_unique_violation() =>
                "A sub-item has the same name as something one level up. Rename one of them first.".into(),
            _ => told(e),
        })?;
    for sql in ["UPDATE meetings SET project_id = ? WHERE project_id = ?", "UPDATE items SET project_id = ? WHERE project_id = ?"] {
        sqlx::query(sql).bind(parent).bind(id).execute(&mut *tx).await.map_err(told)?;
    }
    tx.commit().await.map_err(told)
}

/// Meetings whose notes name this project or one below it.
pub(super) async fn meetings_of(pool: &SqlitePool, id: i64) -> Result<Vec<String>, String> {
    sqlx::query_scalar(
        "SELECT id FROM meetings WHERE project_id IN (SELECT id FROM project_branches WHERE root = ?1)
         UNION SELECT meeting_id FROM items WHERE project_id IN (SELECT id FROM project_branches WHERE root = ?1)")
        .bind(id).fetch_all(pool).await.map_err(told)
}

#[tauri::command]
pub async fn add_project(state: State<'_, AppState>, new_name: String, parent_id: Option<i64>) -> Result<i64, String> {
    add(state.db_manager.pool(), &new_name, parent_id).await
}

#[tauri::command]
pub async fn rename_project<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: i64, new_name: String) -> Result<(), String> {
    let pool = state.db_manager.pool();
    rename(pool, id, &new_name).await?;
    refresh_notes(&app, pool, meetings_of(pool, id).await?).await;
    Ok(())
}

#[tauri::command]
pub async fn move_project<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: i64, parent_id: Option<i64>) -> Result<(), String> {
    let pool = state.db_manager.pool();
    relocate(pool, id, parent_id).await?;
    refresh_notes(&app, pool, meetings_of(pool, id).await?).await;
    Ok(())
}

#[tauri::command]
pub async fn delete_project<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let pool = state.db_manager.pool();
    let meetings = meetings_of(pool, id).await?;
    delete(pool, id).await?;
    refresh_notes(&app, pool, meetings).await;
    Ok(())
}

#[tauri::command]
pub async fn set_meeting_project<R: Runtime>(
    app: AppHandle<R>, state: State<'_, AppState>, meeting_id: String, project_id: Option<i64>,
) -> Result<(), String> {
    let pool = state.db_manager.pool();
    sqlx::query("UPDATE meetings SET project_id = ? WHERE id = ?").bind(project_id).bind(&meeting_id).execute(pool).await.map_err(told)?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}
