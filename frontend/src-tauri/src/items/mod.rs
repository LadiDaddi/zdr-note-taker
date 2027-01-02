//! Tagged items (actions, decisions, risks...), the people behind "Speaker N", and projects.
//!
//! The model suggests, the user confirms. Everything stays in the local database.

mod dates;
mod extract;
pub mod marks;
pub mod projects;
pub mod search;

use crate::ask;
use crate::database::models::DateTimeUtc;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use chrono::{Local, NaiveDate, Utc};
use extract::{Fix, KINDS};
use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use tauri::{ipc::Channel, AppHandle, Runtime, State};

/// Types that stay open until someone finishes them.
const OPEN: &str = "i.status = 'accepted' AND i.kind NOT IN ('decision', 'fyi')";
const EXAMPLES: i64 = 8;

const SELECT: &str = "SELECT i.id, i.meeting_id, COALESCE(m.title, '') AS meeting_title, COALESCE(m.created_at, i.created_at) AS meeting_date,
        i.kind, i.text,
        CASE WHEN p.id IS NOT NULL THEN p.name ELSE i.owner_speaker END AS owner,
        CASE WHEN i.owner_person IS NOT NULL THEN 'person:' || i.owner_person
             WHEN i.owner_speaker IS NOT NULL THEN 'speaker:' || i.owner_speaker ELSE '' END AS owner_key,
        COALESCE(p.is_me, 0) AS mine, i.due, i.due_said, i.line_id, i.at, i.mentions, i.important, i.status,
        COALESCE(i.project_id, m.project_id) AS project_id, pr.path AS project,
        up.id AS parent_id, up.text AS part_of, i.suggested_kind IS NOT NULL AS from_ai, i.edited
    FROM items i
    LEFT JOIN meetings m ON m.id = i.meeting_id
    LEFT JOIN meeting_speakers s ON s.meeting_id = i.meeting_id AND s.speaker = i.owner_speaker
    LEFT JOIN people p ON p.id = COALESCE(i.owner_person, s.person_id)
    LEFT JOIN project_paths pr ON pr.id = COALESCE(i.project_id, m.project_id)
    LEFT JOIN items up ON up.id = i.parent_id AND up.status != 'dismissed'";

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    /// Empty for an item typed on its own, without a meeting.
    pub meeting_id: String,
    pub meeting_title: String,
    pub meeting_date: DateTimeUtc,
    pub kind: String,
    pub text: String,
    pub owner: Option<String>,
    pub owner_key: String,
    pub mine: bool,
    pub due: Option<String>,
    pub due_said: Option<String>,
    pub line_id: Option<String>,
    pub at: Option<f64>,
    pub mentions: i64,
    pub important: bool,
    pub status: String,
    pub project_id: Option<i64>,
    /// With the projects above it: "Project > Sub-item".
    pub project: Option<String>,
    /// The larger item this one is part of.
    pub parent_id: Option<String>,
    pub part_of: Option<String>,
    /// A model suggested it. If the user changed the words or the type after that, it is edited.
    pub from_ai: bool,
    pub edited: bool,
    #[sqlx(skip)]
    pub score: i64,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Person {
    id: i64,
    name: String,
    is_me: bool,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Speaker {
    speaker: String,
    person_id: Option<i64>,
    name: Option<String>,
}

#[derive(Serialize)]
pub struct MeetingItems {
    items: Vec<Item>,
    /// Open items from earlier meetings with the same people, or in this project or below it.
    carried: Vec<Item>,
    speakers: Vec<Speaker>,
    project_id: Option<i64>,
    tagged: bool,
}

/// Which items to fetch. `rest` is always text from this file, never from the user.
async fn fetch(pool: &SqlitePool, rest: &str, binds: &[&str]) -> Result<Vec<Item>> {
    let sql = format!("{SELECT} {rest}");
    let mut query = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql));
    for bind in binds {
        query = query.bind(bind.to_string());
    }
    Ok(query.fetch_all(pool).await?)
}

fn told(e: impl std::fmt::Display) -> String {
    log::error!("Items: {e}");
    e.to_string()
}

/// Confirmed decisions as (line id, text), so Ask can use them.
pub async fn confirmed_decisions(pool: &SqlitePool) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT line_id, text FROM items WHERE kind = 'decision' AND status = 'accepted' AND line_id IS NOT NULL",
    )
    .fetch_all(pool)
    .await?)
}

/// Yours, due soon and mentioned twice go to the top.
fn score(item: &Item, today: NaiveDate) -> i64 {
    let mut score = 0;
    if item.mine {
        score += 40;
    }
    if let Some(due) = item.due.as_deref().and_then(|d| d.parse::<NaiveDate>().ok()) {
        score += match (due - today).num_days() {
            i64::MIN..=2 => 30,
            3..=7 => 15,
            _ => 0,
        };
    }
    if item.mentions >= 2 {
        score += 20;
    }
    if item.important {
        score += 10;
    }
    score
}

/// Add mentions from other meetings, then sort by priority.
async fn rank(pool: &SqlitePool, mut open: Vec<Item>, today: NaiveDate) -> Result<Vec<Item>> {
    let others: Vec<(String, String)> =
        sqlx::query_as("SELECT meeting_id, text FROM items WHERE status != 'dismissed'").fetch_all(pool).await?;
    let others: Vec<(String, HashSet<String>)> =
        others.into_iter().map(|(id, text)| (id, search::words(&text).into_iter().collect())).collect();
    for item in &mut open {
        let said: HashSet<String> = search::words(&item.text).into_iter().collect();
        item.mentions += others.iter().filter(|(id, bag)| *id != item.meeting_id && search::alike(bag, &said)).count() as i64;
        item.score = score(item, today);
    }
    open.sort_by(|a, b| {
        let due = |i: &Item| i.due.clone().unwrap_or_else(|| "9999".into());
        b.score.cmp(&a.score).then(due(a).cmp(&due(b))).then(a.meeting_date.0.cmp(&b.meeting_date.0))
    });
    Ok(open)
}

async fn carried(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Item>> {
    let open = fetch(
        pool,
        &format!(
            "WHERE {OPEN} AND i.meeting_id != ?1
               AND COALESCE(m.created_at, i.created_at) < (SELECT created_at FROM meetings WHERE id = ?1)
               AND (COALESCE(i.project_id, m.project_id) IN
                        (SELECT id FROM project_branches WHERE root = (SELECT project_id FROM meetings WHERE id = ?1))
                    OR EXISTS (SELECT 1 FROM meeting_speakers a JOIN meeting_speakers b ON a.person_id = b.person_id
                               JOIN people who ON who.id = a.person_id AND who.is_me = 0
                               WHERE a.meeting_id = ?1 AND b.meeting_id = i.meeting_id))"
        ),
        &[meeting_id],
    )
    .await?;
    rank(pool, open, Local::now().date_naive()).await
}

async fn meeting_items(pool: &SqlitePool, meeting_id: &str) -> Result<MeetingItems> {
    let (project_id, tagged_at): (Option<i64>, Option<String>) =
        sqlx::query_as("SELECT project_id, tagged_at FROM meetings WHERE id = ?").bind(meeting_id).fetch_one(pool).await?;
    Ok(MeetingItems {
        items: fetch(pool, "WHERE i.meeting_id = ?1 AND i.status != 'dismissed' ORDER BY i.at, i.rowid", &[meeting_id]).await?,
        carried: carried(pool, meeting_id).await?,
        speakers: sqlx::query_as(
            "SELECT DISTINCT t.speaker, p.id AS person_id, p.name FROM transcripts t
             LEFT JOIN meeting_speakers s ON s.meeting_id = t.meeting_id AND s.speaker = t.speaker
             LEFT JOIN people p ON p.id = s.person_id
             WHERE t.meeting_id = ? AND t.speaker IS NOT NULL ORDER BY length(t.speaker), t.speaker",
        )
        .bind(meeting_id)
        .fetch_all(pool)
        .await?,
        project_id,
        tagged: tagged_at.is_some(),
    })
}

#[tauri::command]
pub async fn get_meeting_items(state: State<'_, AppState>, meeting_id: String) -> Result<MeetingItems, String> {
    meeting_items(state.db_manager.pool(), &meeting_id).await.map_err(told)
}

/// Save what the model found. Items the user already decided on are left alone.
async fn store(pool: &SqlitePool, meeting_id: &str, lines: &[search::Line], found: Vec<extract::Found>, base: NaiveDate, fixed_only: bool) -> Result<()> {
    let kept: Vec<(Option<String>, String)> =
        sqlx::query_as("SELECT line_id, text FROM items WHERE meeting_id = ? AND status != 'suggested'")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    let bag = |text: &str| search::words(text).into_iter().collect::<HashSet<String>>();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM items WHERE meeting_id = ? AND status = 'suggested'").bind(meeting_id).execute(&mut *tx).await?;
    for item in found {
        let line = &lines[item.line];
        let known = kept.iter().any(|(id, text)| {
            (id.as_ref() == Some(&line.line_id) && !bag(text).is_disjoint(&bag(&item.text))) || search::alike(&bag(text), &bag(&item.text))
        });
        if known {
            continue;
        }
        let due = item.due_said.as_deref().and_then(|said| dates::resolve(said, base, fixed_only));
        sqlx::query(
            "INSERT INTO items (id, meeting_id, kind, suggested_kind, text, owner_speaker, due, due_said, line_id, at, mentions, status, created_at, model)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'suggested', ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(meeting_id)
        .bind(&item.kind)
        .bind(&item.kind)
        .bind(&item.text)
        .bind(&item.owner)
        .bind(due.map(|d| d.to_string()))
        .bind(&item.due_said)
        .bind(&line.line_id)
        .bind(line.at)
        .bind(item.mentions)
        .bind(Utc::now())
        .bind(crate::privacy::models::answer_model_name())
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE meetings SET tagged_at = ? WHERE id = ?").bind(Utc::now()).bind(meeting_id).execute(&mut *tx).await?;
    tx.commit().await?;
    marks::apply(pool, meeting_id).await
}

/// Speaker labels, not names: the owner is stored as a label, so a later rename carries over.
async fn labelled_lines(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<search::Line>> {
    let mut lines = search::lines(pool, Some(meeting_id), None).await?;
    let labels: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, speaker FROM transcripts WHERE meeting_id = ?").bind(meeting_id).fetch_all(pool).await?;
    let labels: HashMap<String, Option<String>> = labels.into_iter().collect();
    for line in &mut lines {
        line.speaker = labels.get(&line.line_id).cloned().flatten();
    }
    Ok(lines)
}

/// Find the items in one meeting. Returns false if it was stopped before the end.
#[tauri::command]
pub async fn tag_meeting<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    meeting_id: String,
    on_progress: Channel<(usize, usize)>,
) -> Result<bool, String> {
    crate::policy::allow_ai()?;
    let turn = ask::take_turn(None).await?;
    let pool = state.db_manager.pool();
    let run = async {
        let lines = labelled_lines(pool, &meeting_id).await?;
        if lines.is_empty() {
            return Err(anyhow!("This meeting has no transcript."));
        }
        // An imported file was saved on the day of the import, which need not be the day of the meeting.
        let imported: bool =
            sqlx::query_scalar("SELECT COALESCE(source, '') = 'import' FROM meetings WHERE id = ?").bind(&meeting_id).fetch_one(pool).await?;
        // Newest first, one of each kind of mistake is not guaranteed; eight fit easily.
        let fixes: Vec<Fix> = sqlx::query_as("SELECT said, kind FROM item_fixes ORDER BY created_at DESC LIMIT ?")
            .bind(EXAMPLES)
            .fetch_all(pool)
            .await?;
        let (engine, model) = ask::engine(&app).await?;
        let found = extract::find((&engine, &model), &lines, &fixes, &turn.0, |done, all| {
            let _ = on_progress.send((done, all));
        })
        .await?;
        let Some(found) = found else { return Ok(false) };
        let base = lines[0].created_at.0.with_timezone(&Local).date_naive();
        store(pool, &meeting_id, &lines, found, base, imported).await?;
        crate::audit::record(pool, "ai_items_suggested", &meeting_id, "").await;
        Ok(true)
    };
    run.await.map_err(told)
}

/// Everything the user can change on an item.
#[derive(serde::Deserialize)]
pub struct Edit {
    kind: String,
    text: String,
    /// "speaker:Speaker 1", "person:3" or empty.
    owner_key: String,
    due: Option<String>,
    project_id: Option<i64>,
    status: String,
}

fn checked_text(text: &str) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > 1000 {
        return Err(anyhow!("Write a text of up to 1,000 characters."));
    }
    Ok(text)
}

async fn save(pool: &SqlitePool, id: &str, edit: &Edit) -> Result<String> {
    let text = checked_text(&edit.text)?;
    if !KINDS.contains(&edit.kind.as_str()) || !["suggested", "accepted", "dismissed", "done"].contains(&edit.status.as_str()) {
        return Err(anyhow!("Unknown type or status."));
    }
    let due = match edit.due.as_deref().filter(|d| !d.is_empty()) {
        Some(due) => Some(due.parse::<NaiveDate>().map_err(|_| anyhow!("That is not a date."))?.to_string()),
        None => None,
    };
    let speaker = edit.owner_key.strip_prefix("speaker:");
    let person: Option<i64> = edit.owner_key.strip_prefix("person:").and_then(|p| p.parse().ok());
    let (meeting_id, suggested, said): (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT i.meeting_id, i.suggested_kind, t.transcript FROM items i LEFT JOIN transcripts t ON t.id = i.line_id WHERE i.id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("This item no longer exists."))?;
    let mut tx = pool.begin().await?;
    // Same project as the meeting: store nothing, so the item follows the meeting if it moves.
    sqlx::query(
        "UPDATE items SET edited = edited OR (suggested_kind IS NOT NULL AND (kind != ?1 OR text != ?2)), kind = ?1, text = ?2, owner_speaker = ?3, owner_person = ?4, due = ?5, status = ?6,
           project_id = NULLIF(?7, (SELECT COALESCE(project_id, -1) FROM meetings WHERE id = items.meeting_id))
         WHERE id = ?8",
    )
    .bind(&edit.kind).bind(&text).bind(speaker).bind(person).bind(&due).bind(&edit.status).bind(edit.project_id).bind(id)
    .execute(&mut *tx)
    .await?;
    if let (Some(suggested), Some(said)) = (suggested, said) {
        let right = if edit.status == "dismissed" { "none" } else { &edit.kind };
        if right == suggested {
            sqlx::query("DELETE FROM item_fixes WHERE item_id = ?").bind(id).execute(&mut *tx).await?;
        } else if edit.status != "suggested" {
            let said: String = said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            sqlx::query("INSERT OR REPLACE INTO item_fixes (item_id, meeting_id, said, kind, created_at) VALUES (?, ?, ?, ?, ?)")
                .bind(id).bind(&meeting_id).bind(said).bind(right).bind(Utc::now())
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(meeting_id)
}

#[tauri::command]
pub async fn save_item<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: String, edit: Edit) -> Result<(), String> {
    let pool = state.db_manager.pool();
    let meeting_id = save(pool, &id, &edit).await.map_err(told)?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

/// Add an item by hand, from a transcript line.
#[tauri::command]
pub async fn add_item<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, line_id: String, kind: String) -> Result<(), String> {
    if !KINDS.contains(&kind.as_str()) {
        return Err("Unknown type.".into());
    }
    let pool = state.db_manager.pool();
    let meeting_id = add_line(pool, &line_id, &kind, "accepted", false).await.map_err(told)?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

/// An item in the user's own words, with or without a meeting. Returns its id.
async fn write_item(pool: &SqlitePool, kind: &str, text: &str, meeting_id: &str, project_id: Option<i64>) -> Result<String> {
    if !KINDS.contains(&kind) {
        return Err(anyhow!("Unknown type."));
    }
    let id = uuid::Uuid::new_v4().to_string();
    // Same project as the meeting: store nothing, so the item follows the meeting if it moves.
    let added = sqlx::query(
        "INSERT INTO items (id, meeting_id, kind, text, project_id, status, created_at)
         SELECT ?1, ?2, ?3, ?4, NULLIF(?5, (SELECT COALESCE(project_id, -1) FROM meetings WHERE id = ?2)), 'accepted', ?6
         WHERE ?2 = '' OR EXISTS (SELECT 1 FROM meetings WHERE id = ?2)",
    )
    .bind(&id).bind(meeting_id).bind(kind).bind(checked_text(text)?).bind(project_id).bind(Utc::now())
    .execute(pool)
    .await?;
    if added.rows_affected() == 0 {
        return Err(anyhow!("This meeting no longer exists."));
    }
    Ok(id)
}

#[tauri::command]
pub async fn add_typed_item<R: Runtime>(
    app: AppHandle<R>, state: State<'_, AppState>, kind: String, text: String, meeting_id: Option<String>, project_id: Option<i64>,
) -> Result<(), String> {
    let pool = state.db_manager.pool();
    let meeting_id = meeting_id.unwrap_or_default();
    write_item(pool, &kind, &text, &meeting_id, project_id).await.map_err(told)?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

async fn add_line(pool: &SqlitePool, line_id: &str, kind: &str, status: &str, important: bool) -> Result<String> {
    let (meeting_id, text, at): (String, String, Option<f64>) =
        sqlx::query_as("SELECT meeting_id, transcript, audio_start_time FROM transcripts WHERE id = ?").bind(line_id).fetch_one(pool).await?;
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
    sqlx::query(
        "INSERT INTO items (id, meeting_id, kind, text, line_id, at, important, status, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&meeting_id).bind(kind).bind(text).bind(line_id).bind(at).bind(important).bind(status).bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(meeting_id)
}

/// Break an item down: a smaller item in the same meeting, at the same moment.
async fn add_part(pool: &SqlitePool, parent_id: &str, text: &str) -> Result<String> {
    let text = checked_text(text)?;
    sqlx::query_scalar(
        "INSERT INTO items (id, meeting_id, kind, text, line_id, at, project_id, parent_id, status, created_at)
         SELECT ?1, meeting_id, 'action', ?2, line_id, at, project_id, id, 'accepted', ?3 FROM items
         WHERE id = ?4 AND status IN ('accepted', 'done')
         RETURNING meeting_id",
    )
    .bind(uuid::Uuid::new_v4().to_string()).bind(text).bind(Utc::now()).bind(parent_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("Accept the item before breaking it down."))
}

#[tauri::command]
pub async fn add_item_part<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, parent_id: String, text: String) -> Result<(), String> {
    let pool = state.db_manager.pool();
    let meeting_id = add_part(pool, &parent_id, &text).await.map_err(told)?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

#[tauri::command]
pub async fn get_open_items(state: State<'_, AppState>) -> Result<Vec<Item>, String> {
    let pool = state.db_manager.pool();
    // A note typed without a meeting has no other place to be found.
    let open = fetch(pool, &format!("WHERE ({OPEN}) OR (i.meeting_id = '' AND i.kind = 'fyi' AND i.status = 'accepted')"), &[]).await.map_err(told)?;
    rank(pool, open, Local::now().date_naive()).await.map_err(told)
}

#[tauri::command]
pub async fn get_decisions(state: State<'_, AppState>) -> Result<Vec<Item>, String> {
    let rest = "WHERE i.kind = 'decision' AND i.status = 'accepted' ORDER BY COALESCE(m.created_at, i.created_at) DESC, i.at";
    fetch(state.db_manager.pool(), rest, &[]).await.map_err(told)
}

#[derive(Serialize)]
pub struct Brief {
    open: Vec<Item>,
    decisions: Vec<Item>,
}

/// What to know before meeting these people, or about this project.
async fn brief(pool: &SqlitePool, people: &[i64], project_id: Option<i64>) -> Result<Brief> {
    let people = serde_json::to_string(people)?;
    let project = project_id.unwrap_or(-1).to_string();
    let about = "(COALESCE(i.project_id, m.project_id) IN (SELECT id FROM project_branches WHERE root = CAST(?2 AS INTEGER))
        OR i.owner_person IN (SELECT value FROM json_each(?1))
        OR EXISTS (SELECT 1 FROM meeting_speakers x WHERE x.meeting_id = i.meeting_id AND x.person_id IN (SELECT value FROM json_each(?1))))";
    let binds = [people.as_str(), project.as_str()];
    let open = fetch(pool, &format!("WHERE {OPEN} AND {about}"), &binds).await?;
    let last = "ORDER BY COALESCE(m.created_at, i.created_at) DESC, i.at LIMIT 10";
    Ok(Brief {
        open: rank(pool, open, Local::now().date_naive()).await?,
        decisions: fetch(pool, &format!("WHERE i.kind = 'decision' AND i.status = 'accepted' AND {about} {last}"), &binds).await?,
    })
}

#[tauri::command]
pub async fn get_brief(state: State<'_, AppState>, people: Vec<i64>, project_id: Option<i64>) -> Result<Brief, String> {
    brief(state.db_manager.pool(), &people, project_id).await.map_err(told)
}

// People

fn name(text: &str) -> Result<String, String> {
    let name: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(|c| c.is_control() || "[]<>|".contains(c)) {
        return Err("Use a name of up to 60 characters, without brackets.".into());
    }
    Ok(name)
}

fn taken(e: sqlx::Error) -> String {
    match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => "That name is already used.".into(),
        _ => told(e),
    }
}

/// Notes show names, so rewrite those of every meeting a change touches.
async fn refresh_notes<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, meetings: Vec<String>) {
    for id in meetings {
        crate::notes::auto_export(app, pool, &id).await;
    }
}

async fn meetings_of_person(pool: &SqlitePool, id: i64) -> Result<Vec<String>, String> {
    sqlx::query_scalar("SELECT meeting_id FROM meeting_speakers WHERE person_id = ?1 UNION SELECT meeting_id FROM items WHERE owner_person = ?1")
        .bind(id).fetch_all(pool).await.map_err(told)
}

#[tauri::command]
pub async fn get_people(state: State<'_, AppState>) -> Result<Vec<Person>, String> {
    sqlx::query_as("SELECT id, name, is_me FROM people ORDER BY is_me DESC, name")
        .fetch_all(state.db_manager.pool()).await.map_err(told)
}

/// Say who a speaker is in one meeting. An empty name takes it back.
#[tauri::command]
pub async fn name_speaker<R: Runtime>(
    app: AppHandle<R>, state: State<'_, AppState>, meeting_id: String, speaker: String, person: String,
) -> Result<(), String> {
    let pool = state.db_manager.pool();
    set_speaker(pool, &meeting_id, &speaker, &person).await?;
    crate::notes::auto_export(&app, pool, &meeting_id).await;
    Ok(())
}

async fn set_speaker(pool: &SqlitePool, meeting_id: &str, speaker: &str, person: &str) -> Result<(), String> {
    if person.trim().is_empty() {
        sqlx::query("DELETE FROM meeting_speakers WHERE meeting_id = ? AND speaker = ?")
            .bind(meeting_id).bind(speaker).execute(pool).await.map_err(told)?;
        return Ok(());
    }
    let person = name(person)?;
    let mut tx = pool.begin().await.map_err(told)?;
    sqlx::query("INSERT INTO people (name) VALUES (?) ON CONFLICT (name) DO NOTHING")
        .bind(&person).execute(&mut *tx).await.map_err(told)?;
    sqlx::query("INSERT OR REPLACE INTO meeting_speakers (meeting_id, speaker, person_id) SELECT ?, ?, id FROM people WHERE name = ?")
        .bind(meeting_id).bind(speaker).bind(&person).execute(&mut *tx).await.map_err(told)?;
    tx.commit().await.map_err(told)
}

#[tauri::command]
pub async fn rename_person<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: i64, new_name: String) -> Result<(), String> {
    let pool = state.db_manager.pool();
    sqlx::query("UPDATE people SET name = ? WHERE id = ?").bind(name(&new_name)?).bind(id).execute(pool).await.map_err(taken)?;
    refresh_notes(&app, pool, meetings_of_person(pool, id).await?).await;
    Ok(())
}

/// Mark which person is the user. At most one.
#[tauri::command]
pub async fn set_me(state: State<'_, AppState>, id: Option<i64>) -> Result<(), String> {
    sqlx::query("UPDATE people SET is_me = (id = ?)").bind(id.unwrap_or(-1))
        .execute(state.db_manager.pool()).await.map_err(told)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_person<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let pool = state.db_manager.pool();
    let meetings = meetings_of_person(pool, id).await?;
    let mut tx = pool.begin().await.map_err(told)?;
    for sql in [
        "DELETE FROM meeting_speakers WHERE person_id = ?",
        "UPDATE items SET owner_person = NULL WHERE owner_person = ?",
        "DELETE FROM people WHERE id = ?",
    ] {
        sqlx::query(sql).bind(id).execute(&mut *tx).await.map_err(told)?;
    }
    tx.commit().await.map_err(told)?;
    refresh_notes(&app, pool, meetings).await;
    Ok(())
}

// Recap

pub(crate) fn kind_name(kind: &str) -> &'static str {
    match kind {
        "action" => "Action",
        "decision" => "Decision",
        "follow_up" => "Follow-up",
        "question" => "Open question",
        "risk" => "Risk",
        "commitment" => "Commitment",
        _ => "FYI",
    }
}

/// " (Dana, due Jan 5, 2027)"
fn details(item: &Item) -> String {
    let due = item.due.as_deref().and_then(|d| d.parse::<NaiveDate>().ok()).map(|d| format!("due {}", d.format("%b %-d, %Y")));
    let parts: Vec<String> = item.owner.clone().into_iter().chain(due).collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
}

pub(crate) async fn confirmed(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Item>> {
    fetch(pool, "WHERE i.meeting_id = ?1 AND i.status IN ('accepted', 'done') ORDER BY i.at, i.rowid", &[meeting_id]).await
}

/// Items with their parts right after them, and how deep each one is.
pub(crate) fn nested(items: &[Item]) -> Vec<(usize, &Item)> {
    fn under<'a>(items: &'a [Item], parent: Option<&str>, depth: usize, out: &mut Vec<(usize, &'a Item)>) {
        for item in items {
            // A part whose larger item is not in this list stands on its own.
            let above = item.parent_id.as_deref().filter(|id| items.iter().any(|i| i.id == *id));
            if above == parent {
                out.push((depth, item));
                under(items, Some(&item.id), depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    under(items, None, 0, &mut out);
    out
}

/// A line for the Markdown note: a checkbox for things to do, a bullet for the rest.
pub(crate) fn note_line(item: &Item) -> String {
    let mark = match (item.kind.as_str(), item.status.as_str()) {
        ("decision" | "fyi", _) => "-",
        (_, "done") => "- [x]",
        _ => "- [ ]",
    };
    let at = item.at.map(|s| format!(" [{}]", search::clock(s))).unwrap_or_default();
    let project = item.project.as_deref().map(|p| format!(" {}", projects::tag(p))).unwrap_or_default();
    format!("{mark} **{}:** {}{}{at}{project}{}", kind_name(&item.kind), item.text, details(item), origin(item))
}

/// Everything here was confirmed by the user; this says who wrote it first.
fn origin(item: &Item) -> &'static str {
    match (item.from_ai, item.edited) {
        (true, false) => " (AI)",
        (true, true) => " (AI, edited)",
        _ => "",
    }
}

async fn recap(pool: &SqlitePool, meeting_id: &str) -> Result<(String, String)> {
    let (title, created): (String, DateTimeUtc) =
        sqlx::query_as("SELECT title, created_at FROM meetings WHERE id = ?").bind(meeting_id).fetch_one(pool).await?;
    let items = confirmed(pool, meeting_id).await?;
    if items.is_empty() {
        return Err(anyhow!("Accept at least one item first. A recap has only items you confirmed."));
    }
    let mut out = format!("{title}, {}\n", search::day(&created));
    for (heading, kinds) in [
        ("Decisions", &["decision"][..]),
        ("Actions", &["action", "commitment", "follow_up"][..]),
        ("Open questions", &["question"][..]),
        ("Risks", &["risk"][..]),
        ("For your information", &["fyi"][..]),
    ] {
        let mut listed = items.iter().filter(|i| kinds.contains(&i.kind.as_str())).peekable();
        if listed.peek().is_some() {
            out.push_str(&format!("\n{heading}\n"));
            for item in listed {
                let done = if item.status == "done" { " - done" } else { "" };
                out.push_str(&format!("- {}{}{done}{}\n", item.text, details(item), origin(item)));
            }
        }
    }
    if items.iter().any(|i| i.from_ai) {
        out.push_str("\nAI: suggested by a local AI model from the transcript, then confirmed by a person.\n");
    }
    let label = crate::policy::get().classification_label.trim();
    if !label.is_empty() {
        out.insert_str(0, &format!("{label}\n\n"));
    }
    Ok((format!("Recap: {title}"), out))
}

#[tauri::command]
pub async fn get_recap(state: State<'_, AppState>, meeting_id: String) -> Result<String, String> {
    crate::policy::allow_export()?;
    let pool = state.db_manager.pool();
    let text = recap(pool, &meeting_id).await.map_err(|e| e.to_string())?.1;
    crate::audit::record(pool, "recap_made", &meeting_id, "").await;
    Ok(text)
}

/// Windows cuts off longer links.
const LONGEST_LINK: usize = 1900;

fn mail_link(subject: &str, body: &str) -> Option<String> {
    let encode = |text: &str| {
        text.bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect::<String>()
    };
    let link = format!("mailto:?subject={}&body={}", encode(subject), encode(&body.replace('\n', "\r\n")));
    (link.len() <= LONGEST_LINK).then_some(link)
}

/// Open a draft in the user's mail program. Nothing is sent. False means the recap was too
/// long for that, so the draft is empty and the interface puts the text on the clipboard.
#[tauri::command]
pub async fn draft_recap_email(state: State<'_, AppState>, meeting_id: String) -> Result<bool, String> {
    crate::policy::allow_export()?;
    crate::audit::record(state.db_manager.pool(), "recap_mail_drafted", &meeting_id, "").await;
    let (subject, body) = recap(state.db_manager.pool(), &meeting_id).await.map_err(|e| e.to_string())?;
    let full = mail_link(&subject, &body);
    let whole = full.is_some();
    let link = full.or_else(|| mail_link(&subject, "")).unwrap_or_else(|| "mailto:".into());
    open::that(link).map_err(|e| format!("No mail program opened: {e}"))?;
    Ok(whole)
}

#[cfg(test)]
mod tests;
