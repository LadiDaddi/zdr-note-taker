use super::*;

async fn pool() -> SqlitePool {
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    for (id, day) in [("old", "2026-12-12"), ("new", "2026-12-30")] {
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at) VALUES (?1, 'Weekly ' || ?1, ?2, ?2)")
            .bind(id).bind(format!("{day}T15:00:00+00:00")).execute(&pool).await.unwrap();
        for (i, text) in ["Hello.", "I'll send the budget by Friday.", "Fine, and the roof leaks again."].iter().enumerate() {
            sqlx::query("INSERT INTO transcripts (id, meeting_id, transcript, timestamp, audio_start_time, speaker) VALUES (?, ?, ?, '', ?, ?)")
                .bind(format!("{id}{i}")).bind(id).bind(text).bind(i as f64 * 30.0).bind(format!("Speaker {}", i % 2 + 1))
                .execute(&pool).await.unwrap();
        }
    }
    pool
}

fn found(line: usize, kind: &str, text: &str, due: Option<&str>) -> extract::Found {
    extract::Found { line, kind: kind.into(), text: text.into(), owner: Some("Speaker 2".into()), due_said: due.map(String::from), mentions: 1 }
}

async fn tag(pool: &SqlitePool, meeting: &str, items: Vec<extract::Found>) {
    let lines = labelled_lines(pool, meeting).await.unwrap();
    let base = lines[0].created_at.0.date_naive();
    store(pool, meeting, &lines, items, base, false).await.unwrap();
}

async fn items(pool: &SqlitePool, meeting: &str) -> Vec<Item> {
    meeting_items(pool, meeting).await.unwrap().items
}

fn edit(item: &Item, status: &str) -> Edit {
    Edit {
        kind: item.kind.clone(), text: item.text.clone(), owner_key: item.owner_key.clone(),
        due: item.due.clone(), project_id: item.project_id, status: status.into(),
    }
}

async fn fixes(pool: &SqlitePool) -> Vec<(String, String)> {
    sqlx::query_as("SELECT said, kind FROM item_fixes ORDER BY created_at").fetch_all(pool).await.unwrap()
}

#[tokio::test]
async fn suggest_confirm_and_learn_from_fixes() {
    let pool = pool().await;
    tag(&pool, "old", vec![found(1, "action", "Send the budget", Some("by Friday")), found(2, "fyi", "The roof leaks", None)]).await;
    let all = items(&pool, "old").await;
    assert_eq!((all.len(), all[0].due.as_deref(), all[0].at), (2, Some("2026-12-18"), Some(30.0)));
    assert_eq!((all[0].owner.as_deref(), all[0].owner_key.as_str()), (Some("Speaker 2"), "speaker:Speaker 2"));

    save(&pool, &all[0].id, &Edit { kind: "commitment".into(), ..edit(&all[0], "accepted") }).await.unwrap();
    save(&pool, &all[1].id, &edit(&all[1], "dismissed")).await.unwrap();
    assert_eq!(fixes(&pool).await, [
        ("I'll send the budget by Friday.".to_string(), "commitment".to_string()),
        ("Fine, and the roof leaks again.".to_string(), "none".to_string()),
    ]);

    // Tagging again keeps both decisions.
    tag(&pool, "old", vec![found(1, "action", "Send the budget", None), found(2, "fyi", "The roof leaks", None)]).await;
    let again = items(&pool, "old").await;
    assert_eq!((again.len(), again[0].kind.as_str(), again[0].status.as_str()), (1, "commitment", "accepted"));

    // Undoing the fix removes the example.
    save(&pool, &all[0].id, &edit(&all[0], "accepted")).await.unwrap();
    assert_eq!(fixes(&pool).await.len(), 1);
    assert!(save(&pool, &all[0].id, &Edit { due: Some("Friday".into()), ..edit(&all[0], "accepted") }).await.is_err());
    assert!(save(&pool, &all[0].id, &Edit { kind: "gossip".into(), ..edit(&all[0], "accepted") }).await.is_err());
}

#[tokio::test]
async fn open_items_carry_forward_to_the_same_people_or_project() {
    let pool = pool().await;
    tag(&pool, "old", vec![found(1, "commitment", "Send the budget", Some("by Friday")), found(2, "decision", "Fix the roof", None)]).await;
    assert!(meeting_items(&pool, "new").await.unwrap().carried.is_empty());
    for item in items(&pool, "old").await {
        save(&pool, &item.id, &edit(&item, "accepted")).await.unwrap();
    }
    assert!(meeting_items(&pool, "new").await.unwrap().carried.is_empty()); // nobody in common yet

    // Being in both meetings yourself is not enough.
    set_speaker(&pool, "old", "Speaker 1", "Robin").await.unwrap();
    set_speaker(&pool, "new", "Speaker 1", "robin").await.unwrap();
    sqlx::query("UPDATE people SET is_me = 1").execute(&pool).await.unwrap();
    assert!(meeting_items(&pool, "new").await.unwrap().carried.is_empty());

    set_speaker(&pool, "old", "Speaker 2", "Dana").await.unwrap();
    set_speaker(&pool, "new", "Speaker 2", " dana ").await.unwrap();
    let carried = meeting_items(&pool, "new").await.unwrap().carried;
    assert_eq!((carried.len(), carried[0].text.as_str(), carried[0].owner.as_deref()), (1, "Send the budget", Some("Dana")));
    assert!(meeting_items(&pool, "old").await.unwrap().carried.is_empty()); // never backwards

    let dana: i64 = sqlx::query_scalar("SELECT id FROM people WHERE name = 'Dana'").fetch_one(&pool).await.unwrap();
    let before = brief(&pool, &[dana], None).await.unwrap();
    assert_eq!((before.open.len(), before.decisions.len()), (1, 1));
    assert!(brief(&pool, &[], None).await.unwrap().open.is_empty());

    save(&pool, &carried[0].id, &edit(&carried[0], "done")).await.unwrap();
    assert!(meeting_items(&pool, "new").await.unwrap().carried.is_empty());

    save(&pool, &carried[0].id, &edit(&carried[0], "accepted")).await.unwrap();
    set_speaker(&pool, "new", "Speaker 2", "").await.unwrap();
    sqlx::query("INSERT INTO projects (id, name) VALUES (7, 'Roof')").execute(&pool).await.unwrap();
    sqlx::query("UPDATE meetings SET project_id = 7").execute(&pool).await.unwrap();
    assert_eq!(meeting_items(&pool, "new").await.unwrap().carried.len(), 1);
    assert_eq!(brief(&pool, &[], Some(7)).await.unwrap().open.len(), 1);
}

#[tokio::test]
async fn one_item_can_go_to_another_project() {
    let pool = pool().await;
    sqlx::query("INSERT INTO projects (id, name) VALUES (1, 'Roof'), (2, 'Budget')").execute(&pool).await.unwrap();
    sqlx::query("UPDATE meetings SET project_id = 1 WHERE id = 'old'").execute(&pool).await.unwrap();
    tag(&pool, "old", vec![found(1, "action", "Send the budget", None), found(2, "risk", "The roof leaks", None)]).await;
    let all = items(&pool, "old").await;
    save(&pool, &all[0].id, &Edit { project_id: Some(2), ..edit(&all[0], "accepted") }).await.unwrap();
    save(&pool, &all[1].id, &edit(&all[1], "accepted")).await.unwrap();
    sqlx::query("UPDATE meetings SET project_id = NULL WHERE id = 'old'").execute(&pool).await.unwrap();
    let all = items(&pool, "old").await;
    assert_eq!((all[0].project.as_deref(), all[1].project.as_deref()), (Some("Budget"), None));
}

#[tokio::test]
async fn yours_due_soon_and_repeated_come_first() {
    let pool = pool().await;
    set_speaker(&pool, "old", "Speaker 2", "Robin").await.unwrap();
    sqlx::query("UPDATE people SET is_me = 1").execute(&pool).await.unwrap();
    let mut plain = found(2, "risk", "Parking spaces run out", None);
    plain.owner = None;
    tag(&pool, "old", vec![plain, found(1, "action", "Send the budget", Some("by Friday"))]).await;
    tag(&pool, "new", vec![found(1, "action", "Send budget", None)]).await;
    for item in items(&pool, "old").await {
        save(&pool, &item.id, &edit(&item, "accepted")).await.unwrap();
    }
    let open = fetch(&pool, &format!("WHERE {OPEN}"), &[]).await.unwrap();
    let ranked = rank(&pool, open, "2026-12-15".parse().unwrap()).await.unwrap();
    assert_eq!((ranked[0].text.as_str(), ranked[0].mine, ranked[0].mentions, ranked[0].score), ("Send the budget", true, 2, 75));
    assert_eq!(ranked[1].score, 0);
}

#[tokio::test]
async fn marks_flag_an_item_or_suggest_the_line() {
    let pool = pool().await;
    marks::store(&pool, "old", &[34.0, 500.0]).await.unwrap();
    let all = items(&pool, "old").await;
    assert_eq!(all.iter().map(|i| (i.line_id.as_deref().unwrap(), i.important)).collect::<Vec<_>>(), [("old1", true), ("old2", true)]);
    // Once tagged, the mark sits on the real item.
    tag(&pool, "old", vec![found(1, "commitment", "Send the budget", None)]).await;
    let all = items(&pool, "old").await;
    assert_eq!(all.iter().map(|i| (i.kind.as_str(), i.important)).collect::<Vec<_>>(), [("commitment", true), ("fyi", true)]);
    save(&pool, &all[1].id, &edit(&all[1], "dismissed")).await.unwrap();
    assert!(fixes(&pool).await.is_empty()); // the model never suggested it
    tag(&pool, "old", vec![]).await;
    assert_eq!(items(&pool, "old").await.len(), 1); // the dismissed line stays away
}

#[tokio::test]
async fn deleting_a_meeting_deletes_what_was_found_in_it() {
    let pool = pool().await;
    marks::store(&pool, "old", &[34.0]).await.unwrap();
    tag(&pool, "old", vec![found(2, "risk", "The roof leaks", None)]).await;
    set_speaker(&pool, "old", "Speaker 1", "Dana").await.unwrap();
    let all = items(&pool, "old").await;
    save(&pool, &all[1].id, &edit(&all[1], "dismissed")).await.unwrap();
    assert!(crate::database::repositories::meeting::MeetingsRepository::delete_meeting(&pool, "old").await.unwrap());
    for table in ["items", "item_fixes", "meeting_speakers", "meeting_marks"] {
        let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}"))).fetch_one(&pool).await.unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

#[tokio::test]
async fn a_recap_has_only_confirmed_items() {
    let pool = pool().await;
    tag(&pool, "old", vec![found(1, "action", "Send the budget", Some("by Friday")), found(2, "decision", "Fix the roof", None)]).await;
    assert!(recap(&pool, "old").await.is_err());
    let all = items(&pool, "old").await;
    save(&pool, &all[0].id, &edit(&all[0], "accepted")).await.unwrap();
    let (subject, body) = recap(&pool, "old").await.unwrap();
    assert_eq!(subject, "Recap: Weekly old");
    assert!(body.contains("\nActions\n- Send the budget (Speaker 2, due Dec 18, 2026) (AI)\n\nAI: ") && !body.contains("roof"), "{body}");
    // The user's own wording, and then an item that no model suggested.
    let mut words = edit(&all[0], "accepted");
    words.text = "Send the whole budget".into();
    save(&pool, &all[0].id, &words).await.unwrap();
    assert!(recap(&pool, "old").await.unwrap().1.contains("2026) (AI, edited)\n"));
    let link = mail_link(&subject, "A & B?\nnext=1 é").unwrap();
    assert_eq!(link, "mailto:?subject=Recap%3A%20Weekly%20old&body=A%20%26%20B%3F%0D%0Anext%3D1%20%C3%A9");
    assert!(mail_link(&subject, &"x".repeat(5000)).is_none());
}

#[test]
fn names_that_could_break_a_folder_or_a_prompt_are_refused() {
    assert_eq!(name("  Dana   Lee ").unwrap(), "Dana Lee");
    assert!(name("").is_err() && name("[03:20]").is_err() && name(&"x".repeat(61)).is_err());
    use projects::folder_name;
    assert_eq!(folder_name("Plans: a/b..").as_deref(), Some("Plans a b"));
    assert!(folder_name("con").is_none() && folder_name("LPT1").is_none() && folder_name("..").is_none() && folder_name("com port").is_some());
}

async fn projects_of(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT path FROM project_paths ORDER BY id").fetch_all(pool).await.unwrap()
}

#[tokio::test]
async fn projects_inside_projects() {
    use projects::*;
    let pool = pool().await;
    let alpha = add(&pool, "Alpha", None).await.unwrap();
    let north = add(&pool, "North", Some(alpha)).await.unwrap();
    let south = add(&pool, "South", Some(alpha)).await.unwrap();
    let meetings = add(&pool, "Meetings", Some(north)).await.unwrap();
    add(&pool, "Meetings", Some(south)).await.unwrap(); // the same name is fine elsewhere
    assert!(add(&pool, "meetings", Some(south)).await.is_err() && add(&pool, "ALPHA", None).await.is_err());
    assert!(add(&pool, "Lost", Some(999)).await.is_err());
    assert_eq!(projects_of(&pool).await, ["Alpha", "Alpha > North", "Alpha > South", "Alpha > North > Meetings", "Alpha > South > Meetings"]);

    assert!(relocate(&pool, alpha, Some(meetings)).await.is_err() && relocate(&pool, north, Some(north)).await.is_err());
    sqlx::query("UPDATE meetings SET project_id = ? WHERE id = 'old'").bind(meetings).execute(&pool).await.unwrap();
    assert_eq!(meetings_of(&pool, alpha).await.unwrap(), ["old"]);
    assert!(meetings_of(&pool, south).await.unwrap().is_empty());

    // Refused as a whole: moving up would put two called Meetings side by side.
    add(&pool, "Meetings", Some(alpha)).await.unwrap();
    assert!(delete(&pool, north).await.is_err());
    assert_eq!(projects_of(&pool).await.len(), 6);
    rename(&pool, meetings, "North").await.unwrap(); // may take over the deleted project's own name
    delete(&pool, north).await.unwrap();
    assert!(projects_of(&pool).await.contains(&"Alpha > North".to_string()));
    delete(&pool, meetings).await.unwrap();
    let now: Option<i64> = sqlx::query_scalar("SELECT project_id FROM meetings WHERE id = 'old'").fetch_one(&pool).await.unwrap();
    assert_eq!(now, Some(alpha));

    let mut deepest = south;
    for n in 3..=4 {
        deepest = add(&pool, &format!("L{n}"), Some(deepest)).await.unwrap();
    }
    assert!(add(&pool, "L5", Some(deepest)).await.is_err());
    let other = add(&pool, "Other", None).await.unwrap();
    assert!(relocate(&pool, alpha, Some(other)).await.is_err()); // would push the lowest too deep
    let long = add(&pool, &"x".repeat(60), None).await.unwrap();
    assert!(add(&pool, &"y".repeat(60), Some(long)).await.is_err());
}

#[tokio::test]
async fn a_project_covers_everything_below_it_and_nothing_beside_it() {
    let pool = pool().await;
    sqlx::query("INSERT INTO projects (id, name, parent_id) VALUES (1, 'Alpha', NULL), (2, 'North', 1), (3, 'Meetings', 2), (4, 'South', 1)")
        .execute(&pool).await.unwrap();
    sqlx::query("UPDATE meetings SET project_id = CASE id WHEN 'old' THEN 3 ELSE 1 END").execute(&pool).await.unwrap();
    tag(&pool, "old", vec![found(1, "action", "Send the budget", None)]).await;
    let item = items(&pool, "old").await.remove(0);
    save(&pool, &item.id, &edit(&item, "accepted")).await.unwrap();
    assert_eq!(item.project.as_deref(), Some("Alpha > North > Meetings"));

    for (project, count) in [(1, 6), (2, 3), (3, 3), (4, 0)] {
        assert_eq!(search::lines(&pool, None, Some(project)).await.unwrap().len(), count, "project {project}");
    }
    assert_eq!(brief(&pool, &[], Some(2)).await.unwrap().open.len(), 1);
    assert!(brief(&pool, &[], Some(4)).await.unwrap().open.is_empty());

    // A meeting about all of Alpha shows what is open in each; one about South does not show North.
    assert_eq!(meeting_items(&pool, "new").await.unwrap().carried.len(), 1);
    sqlx::query("UPDATE meetings SET project_id = 4 WHERE id = 'new'").execute(&pool).await.unwrap();
    assert!(meeting_items(&pool, "new").await.unwrap().carried.is_empty());

    let lines = search::lines(&pool, None, Some(1)).await.unwrap();
    let passages = search::best(&lines, &[], "budget for north", search::ROOM, false);
    assert_eq!(passages[0].project.as_deref(), Some("Alpha > North > Meetings"));
}

#[tokio::test]
async fn an_item_can_be_broken_down() {
    let pool = pool().await;
    sqlx::query("INSERT INTO projects (id, name) VALUES (1, 'Alpha')").execute(&pool).await.unwrap();
    sqlx::query("UPDATE meetings SET project_id = 1 WHERE id = 'old'").execute(&pool).await.unwrap();
    tag(&pool, "old", vec![found(1, "action", "Send the budget", None), found(2, "decision", "Fix the roof", None)]).await;
    let all = items(&pool, "old").await;
    assert!(add_part(&pool, &all[0].id, "Get quotes").await.is_err()); // still only a suggestion
    for item in &all {
        save(&pool, &item.id, &edit(item, "accepted")).await.unwrap();
    }
    assert_eq!(add_part(&pool, &all[0].id, " Get  quotes ").await.unwrap(), "old");
    let part = items(&pool, "old").await.into_iter().find(|i| i.text == "Get quotes").unwrap();
    assert_eq!((part.part_of.as_deref(), part.line_id.as_deref()), (Some("Send the budget"), Some("old1")));
    add_part(&pool, &part.id, "Call Acme").await.unwrap();

    let outline = projects::outline(&pool).await.unwrap();
    assert_eq!((outline.meetings.len(), outline.items.len()), (1, 4));
    let shape = |items: &[Item]| nested(items).iter().map(|(depth, i)| format!("{depth} {}", i.text)).collect::<Vec<_>>();
    assert_eq!(shape(&outline.items), ["0 Send the budget", "1 Get quotes", "2 Call Acme", "0 Fix the roof"]);

    // Finding items again keeps the parts, and dismissing the whole leaves them standing.
    tag(&pool, "old", vec![found(1, "action", "Send the budget", None)]).await;
    save(&pool, &all[0].id, &edit(&all[0], "dismissed")).await.unwrap();
    assert_eq!(shape(&items(&pool, "old").await), ["0 Get quotes", "1 Call Acme", "0 Fix the roof"]);
}

/// Someone may already have projects from 0.12.0.
#[tokio::test]
async fn upgrading_keeps_existing_projects() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    let mut all = sqlx::migrate!("./migrations");
    let whole = all.migrations.clone();
    all.migrations = whole.iter().filter(|m| m.version < 20261231000000).cloned().collect::<Vec<_>>().into();
    all.run(&pool).await.unwrap();
    sqlx::query("INSERT INTO projects (id, name) VALUES (3, 'Roof'), (8, 'Budget')").execute(&pool).await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    assert_eq!(projects_of(&pool).await, ["Roof", "Budget"]);
    assert_eq!(projects::add(&pool, "Quotes", Some(3)).await.unwrap(), 9);
}

#[tokio::test]
async fn typed_items_need_no_meeting() {
    let pool = pool().await;
    sqlx::query("INSERT INTO projects (id, name) VALUES (90, 'Typed')").execute(&pool).await.unwrap();
    write_item(&pool, "action", "  Order   the chairs ", "", Some(90)).await.unwrap();
    write_item(&pool, "action", "Book the room", "old", None).await.unwrap();
    assert!(write_item(&pool, "action", "x", "gone", None).await.is_err());
    assert!(write_item(&pool, "nonsense", "x", "", None).await.is_err());
    assert!(write_item(&pool, "action", "  ", "", None).await.is_err());

    let loose = fetch(&pool, "WHERE i.meeting_id = ''", &[]).await.unwrap();
    assert_eq!((loose[0].text.as_str(), loose[0].meeting_title.as_str(), loose[0].project.as_deref()), ("Order the chairs", "", Some("Typed")));
    assert!(items(&pool, "old").await.iter().any(|i| i.text == "Book the room" && i.status == "accepted"));
    let edit = Edit { kind: "risk".into(), text: "Chairs are late".into(), owner_key: "".into(), due: None, project_id: Some(90), status: "accepted".into() };
    save(&pool, &loose[0].id, &edit).await.unwrap();
    assert!(projects::outline(&pool).await.unwrap().items.iter().any(|i| i.text == "Chairs are late"));
    assert!(brief(&pool, &[], Some(90)).await.unwrap().open.iter().any(|i| i.text == "Chairs are late"));
    let found = search::lines_and_notes(&pool, None, Some(90)).await.unwrap();
    assert!(found.iter().any(|l| l.text == "Chairs are late" && l.meeting_id.is_empty()));
}

#[tokio::test]
async fn a_note_typed_while_recording_joins_the_meeting() {
    let pool = pool().await;
    let id = write_item(&pool, "fyi", "Ask about parking", "", None).await.unwrap();
    marks::attach(&pool, "old", &[(id.clone(), 34.0)]).await.unwrap();
    let note = items(&pool, "old").await.into_iter().find(|i| i.id == id).unwrap();
    assert_eq!((note.at, note.status.as_str()), (Some(34.0), "accepted"));
    assert!(note.line_id.is_some());
}
