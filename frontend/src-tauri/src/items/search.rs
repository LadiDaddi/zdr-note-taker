//! Finds the parts of saved meetings that match a question. It reads the transcripts each
//! time instead of keeping an index, so there is no second copy of the text to clean or delete.

use crate::database::models::DateTimeUtc;
use anyhow::Result;
use std::collections::{HashMap, HashSet};

/// How much text one question may put in front of the model.
pub const ROOM: usize = 12_000;
const PASSAGE: usize = 700;

pub const COMMON: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be", "been", "before", "but", "by", "can",
    "could", "did", "do", "does", "for", "from", "get", "go", "going", "got", "had", "has", "have", "he", "her", "him", "his", "how",
    "i", "if", "in", "into", "is", "it", "its", "just", "let", "like", "ll", "me", "meeting", "meetings", "my", "need", "no", "not",
    "of", "okay", "on", "or", "our", "out", "please", "re", "s", "said", "say", "she", "should", "so", "some", "t", "tell", "that",
    "the", "their", "them", "then", "there", "they", "this", "to", "up", "us", "ve", "was", "we", "were", "what", "when", "where",
    "which", "who", "why", "will", "with", "would", "yeah", "yes", "you", "your", "speaker",
];

/// Lower-case words without common ones, with simple endings removed so "budgets" finds "budget".
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !COMMON.contains(w))
        .map(|w| {
            for ending in ["ing", "ed", "es", "s", "e"] {
                if let Some(stem) = w.strip_suffix(ending).filter(|s| s.chars().count() >= 3) {
                    return stem.to_string();
                }
            }
            w.to_string()
        })
        .collect()
}

/// True when two short texts are about the same thing.
pub fn alike(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let shared = a.intersection(b).count();
    shared >= 2 && 2 * shared >= a.union(b).count()
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Line {
    pub meeting_id: String,
    pub title: String,
    pub created_at: DateTimeUtc,
    pub line_id: String,
    pub text: String,
    pub at: Option<f64>,
    pub speaker: Option<String>,
    /// "Project > Sub-item"
    pub project: Option<String>,
    /// The user marked this moment, or an item from it, as important.
    #[sqlx(default)]
    pub important: bool,
    /// Typed by the user, not said.
    #[sqlx(default)]
    pub note: bool,
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct Passage {
    pub number: usize,
    pub meeting_id: String,
    pub title: String,
    pub project: Option<String>,
    pub date: String,
    pub line_id: String,
    pub at: Option<f64>,
    #[serde(skip)]
    pub text: String,
}

/// Transcript lines of one meeting, of a project and everything below it, or of all meetings.
pub async fn lines(pool: &sqlx::SqlitePool, meeting_id: Option<&str>, project_id: Option<i64>) -> Result<Vec<Line>> {
    let mut lines: Vec<Line> = sqlx::query_as(
        "SELECT t.meeting_id, m.title, m.created_at, t.id AS line_id, t.transcript AS text,
                t.audio_start_time AS at, COALESCE(p.name, t.speaker) AS speaker, pr.path AS project,
                EXISTS (SELECT 1 FROM items i WHERE i.line_id = t.id AND i.important = 1 AND i.status != 'dismissed') AS important
         FROM transcripts t
         JOIN meetings m ON m.id = t.meeting_id
         LEFT JOIN meeting_speakers s ON s.meeting_id = t.meeting_id AND s.speaker = t.speaker
         LEFT JOIN people p ON p.id = s.person_id
         LEFT JOIN project_paths pr ON pr.id = m.project_id
         WHERE (?1 IS NULL OR t.meeting_id = ?1)
           AND (?2 IS NULL OR m.project_id IN (SELECT id FROM project_branches WHERE root = ?2)
                OR EXISTS (SELECT 1 FROM items i WHERE i.line_id = t.id AND i.status != 'dismissed'
                           AND i.project_id IN (SELECT id FROM project_branches WHERE root = ?2)))
         ORDER BY m.created_at, t.meeting_id, t.audio_start_time, t.timestamp, t.rowid",
    )
    .bind(meeting_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let marked = super::marks::marked_lines(pool, meeting_id).await?;
    for line in &mut lines {
        line.important |= marked.contains(&line.line_id);
    }
    Ok(lines)
}

/// The same lines, each meeting followed by what the user typed about it: free notes and items
/// that are not a line of the transcript. Items without a meeting come last.
pub async fn lines_and_notes(pool: &sqlx::SqlitePool, meeting_id: Option<&str>, project_id: Option<i64>) -> Result<Vec<Line>> {
    let mut all = lines(pool, meeting_id, project_id).await?;
    let typed: Vec<Line> = sqlx::query_as(
        "SELECT n.meeting_id, m.title, m.created_at, '' AS line_id, n.notes_markdown AS text, NULL AS at, NULL AS speaker,
                pr.path AS project, 0 AS important, 1 AS note
         FROM meeting_notes n JOIN meetings m ON m.id = n.meeting_id
         LEFT JOIN project_paths pr ON pr.id = m.project_id
         WHERE trim(COALESCE(n.notes_markdown, '')) != '' AND (?1 IS NULL OR n.meeting_id = ?1)
           AND (?2 IS NULL OR m.project_id IN (SELECT id FROM project_branches WHERE root = ?2))
         UNION ALL
         SELECT i.meeting_id, COALESCE(m.title, 'Added by hand'), COALESCE(m.created_at, i.created_at), COALESCE(i.line_id, ''), i.text, i.at, NULL,
                pr.path, i.important, 1
         FROM items i LEFT JOIN meetings m ON m.id = i.meeting_id LEFT JOIN transcripts t ON t.id = i.line_id
         LEFT JOIN project_paths pr ON pr.id = COALESCE(i.project_id, m.project_id)
         WHERE i.status IN ('accepted', 'done') AND i.suggested_kind IS NULL AND instr(COALESCE(t.transcript, ''), i.text) = 0
           AND (?1 IS NULL OR i.meeting_id = ?1)
           AND (?2 IS NULL OR COALESCE(i.project_id, m.project_id) IN (SELECT id FROM project_branches WHERE root = ?2))",
    )
    .bind(meeting_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    // Free notes can be long, so each of their lines stands on its own.
    all.extend(typed.into_iter().flat_map(|note| {
        note.text.lines().filter(|t| !t.trim().is_empty()).map(|t| Line { text: t.to_string(), ..note.clone() }).collect::<Vec<_>>()
    }));
    // Stable, so transcript lines keep their order and notes stay behind them.
    all.sort_by(|a, b| (a.meeting_id.is_empty(), a.created_at.0, &a.meeting_id).cmp(&(b.meeting_id.is_empty(), b.created_at.0, &b.meeting_id)));
    Ok(all)
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn say(line: &Line) -> String {
    let at = line.at.map(|s| format!("[{}] ", clock(s))).unwrap_or_default();
    format!("{at}{}\n", content(line))
}

/// Who said it and what, with the user's mark. The user's own notes start with "Note".
pub fn content(line: &Line) -> String {
    let who = if line.note { "Note: ".into() } else { line.speaker.as_deref().map(|s| format!("{s}: ")).unwrap_or_default() };
    let mark = if line.important { " (marked important)" } else { "" };
    format!("{who}{}{mark}", line.text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn day(date: &DateTimeUtc) -> String {
    date.0.with_timezone(&chrono::Local).format("%b %-d, %Y").to_string()
}

/// The best passages for a question, oldest first. `decisions` are (line id, text) pairs the
/// user has confirmed; they count for more than ordinary talk. `latest` takes the newest passages
/// instead, for a question about everything.
pub fn best(lines: &[Line], decisions: &[(String, String)], question: &str, room: usize, latest: bool) -> Vec<Passage> {
    let wanted: HashSet<String> = words(question).into_iter().collect();
    let decided: HashMap<&str, &str> = decisions.iter().map(|(id, text)| (id.as_str(), text.as_str())).collect();
    let about_decisions = wanted.iter().any(|w| w.starts_with("decid") || w.starts_with("decision") || w.starts_with("agre"));
    let about_marks = wanted.iter().any(|w| w.starts_with("important") || w == "mark" || w.starts_with("highlight"));

    // Consecutive lines of one meeting, about a paragraph each.
    let mut groups: Vec<&[Line]> = Vec::new();
    let (mut from, mut size) = (0, 0);
    for i in 0..lines.len() {
        let apart = lines[i].meeting_id != lines[from].meeting_id || lines[i].meeting_id.is_empty();
        if i > from && (apart || size + lines[i].text.len() > PASSAGE) {
            groups.push(&lines[from..i]);
            (from, size) = (i, 0);
        }
        size += lines[i].text.len();
    }
    if from < lines.len() {
        groups.push(&lines[from..]);
    }

    let bags: Vec<Vec<String>> = groups
        .iter()
        .map(|g| {
            let mut bag = words(&g[0].title);
            bag.extend(g[0].project.iter().flat_map(|p| words(p)));
            for line in *g {
                bag.extend(words(&line.text));
                bag.extend(line.speaker.iter().flat_map(|s| words(s)));
                bag.extend(decided.get(line.line_id.as_str()).iter().flat_map(|d| words(d)));
            }
            bag
        })
        .collect();
    let average = bags.iter().map(Vec::len).sum::<usize>() as f64 / bags.len().max(1) as f64;
    let rarity: HashMap<&String, f64> = wanted
        .iter()
        .map(|w| {
            let found = bags.iter().filter(|b| b.contains(w)).count() as f64;
            (w, (1.0 + (bags.len() as f64 - found + 0.5) / (found + 0.5)).ln())
        })
        .collect();
    let mut scored: Vec<(f64, usize)> = bags
        .iter()
        .enumerate()
        .filter_map(|(i, bag)| {
            let mut score: f64 = wanted
                .iter()
                .map(|w| {
                    let n = bag.iter().filter(|b| *b == w).count() as f64;
                    rarity[w] * n * 2.2 / (n + 1.2 * (0.5 + 0.5 * bag.len() as f64 / average.max(1.0)))
                })
                .sum();
            if groups[i].iter().any(|l| decided.contains_key(l.line_id.as_str())) {
                score *= 1.5;
                if about_decisions {
                    score += 0.5;
                }
            }
            if about_marks && groups[i].iter().any(|l| l.important) {
                score += 2.0;
            }
            if latest {
                score = 1.0;
            }
            (score > 0.0).then_some((score, i))
        })
        .collect();
    // Newer first when equal.
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));

    let mut used = 0;
    let mut chosen: Vec<usize> = Vec::new();
    for (_, i) in scored {
        let size = groups[i].iter().map(|l| l.text.len() + 30).sum::<usize>() + 80;
        if used + size <= room {
            used += size;
            chosen.push(i);
        }
    }
    chosen.sort_unstable();
    chosen
        .into_iter()
        .enumerate()
        .map(|(n, i)| {
            let group = groups[i];
            // The link opens the line that matches best, not just the start of the passage.
            let hits = |l: &Line| {
                let both = words(&l.text).into_iter().collect::<HashSet<_>>().intersection(&wanted).count();
                both + 2 * decided.contains_key(l.line_id.as_str()) as usize + 3 * (about_marks && l.important) as usize
            };
            let line = group.iter().rev().max_by_key(|l| hits(l)).unwrap_or(&group[0]);
            let mut text: String = group.iter().map(say).collect();
            for d in group.iter().filter_map(|l| decided.get(l.line_id.as_str())) {
                text.push_str(&format!("(Confirmed decision: {d})\n"));
            }
            Passage {
                number: n + 1,
                meeting_id: line.meeting_id.clone(),
                title: line.title.clone(),
                project: line.project.clone(),
                date: day(&line.created_at),
                line_id: line.line_id.clone(),
                at: line.at,
                text,
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn line(meeting: &str, id: &str, at: f64, text: &str) -> Line {
    Line {
        meeting_id: meeting.into(),
        title: format!("Call {meeting}"),
        created_at: DateTimeUtc(chrono::DateTime::from_timestamp(1_796_000_000, 0).unwrap()),
        line_id: id.into(),
        text: text.into(),
        at: Some(at),
        speaker: Some("Speaker 1".into()),
        project: None,
        important: false,
        note: false,
    }
}

/// Two meetings where the later one changes the earlier decision.
#[cfg(test)]
pub fn sample_passages() -> Vec<Passage> {
    let passage = |number, date: &str, text: &str| Passage {
        number, meeting_id: number.to_string(), title: "Building call".into(), project: None, date: date.into(), line_id: String::new(), at: Some(60.0), text: text.into(),
    };
    vec![
        passage(1, "Nov 3, 2026", "[01:00] Speaker 1: Let us go with Baker for the roof.\n[01:10] Speaker 2: Agreed, Baker it is.\n"),
        passage(2, "Mar 4, 2026", "[01:00] Speaker 1: Baker cannot start until June, so we are switching the roof to Acme.\n[01:12] Speaker 2: Yes, Acme. Decided.\n"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_right_meeting_and_line() {
        let mut all: Vec<Line> = (0..40).map(|i| line("a", &format!("a{i}"), i as f64, "We talked about parking and the weather at length today.")).collect();
        all.push(line("b", "b0", 0.0, "Good morning everyone."));
        all.push(line("b", "b1", 65.0, "The roof budgets went up to nine thousand dollars."));
        all.push(line("c", "c0", 0.0, "Nothing much here."));
        let found = best(&all, &[], "What is the roof budget?", ROOM, false);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].meeting_id.as_str(), found[0].line_id.as_str(), found[0].number), ("b", "b1", 1));
        assert!(found[0].text.contains("[01:05] Speaker 1: The roof"));
        assert!(!found[0].text.contains("Nothing much")); // never mixes two meetings
        assert!(best(&all, &[], "helicopter", ROOM, false).is_empty());
    }

    #[test]
    fn stays_within_the_room_and_finds_confirmed_decisions() {
        let all: Vec<Line> = (0..400).map(|i| line("a", &format!("a{i}"), i as f64, "The vendor sent a new quote for the vendor portal.")).collect();
        let found = best(&all, &[], "vendor quote", 3000, false);
        assert!(!found.is_empty() && found.iter().map(|p| p.text.len()).sum::<usize>() <= 3000);
        let picked = best(&all, &[("a200".into(), "Use Acme".into())], "What did we decide?", ROOM, false);
        assert_eq!(picked.len(), 1);
        assert!(picked[0].text.contains("Confirmed decision: Use Acme") && picked[0].line_id == "a200");
    }

    #[test]
    fn finds_marked_lines_and_the_newest_ones() {
        let mut all: Vec<Line> = (0..400).map(|i| line("a", &format!("a{i}"), i as f64, "The vendor sent a new quote for the vendor portal.")).collect();
        all[100].important = true;
        let found = best(&all, &[], "What did I mark as important?", ROOM, false);
        assert_eq!((found.len(), found[0].line_id.as_str()), (1, "a100"));
        assert!(found[0].text.contains("portal. (marked important)"));
        let found = best(&all, &[], "Give me a summary", 3000, true);
        assert!(found.last().unwrap().text.contains("[06:39]"));
    }
}
