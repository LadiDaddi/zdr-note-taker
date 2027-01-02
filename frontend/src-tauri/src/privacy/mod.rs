//! Removes personal information before text is shown, emitted or saved.
//!
//! Fails closed: if the check cannot run, the text is dropped, never passed through.
//! No detector finds everything. This lowers risk; it does not certify a transcript as clean.

pub mod cleanup;
pub mod models;
pub mod rules;

use crate::speakers::Word;
use anyhow::{anyhow, Result};
use ndarray::Array2;
use ort::execution_providers::CPUExecutionProvider;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::TensorRef;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;
use tokenizers::Tokenizer;

pub const BLOCKED: &str = "[Text removed: the privacy check could not run]";

/// Removal is on unless the user turned it off. A missing or unreadable setting means on.
static OFF: AtomicBool = AtomicBool::new(false);
const STORE: &str = "privacy.json";
const REMOVE: &str = "remove_personal_information";

pub fn removal_is_on() -> bool {
    !OFF.load(Ordering::SeqCst) || crate::policy::get().require_name_removal
}

pub fn load_setting<R: Runtime>(app: &AppHandle<R>) {
    let off = app.store(STORE).ok().and_then(|s| s.get(REMOVE)).and_then(|v| v.as_bool()) == Some(false);
    OFF.store(off, Ordering::SeqCst);
}

#[tauri::command]
pub async fn get_name_removal() -> bool {
    removal_is_on()
}

#[tauri::command]
pub async fn set_name_removal<R: Runtime>(app: AppHandle<R>, on: bool) -> Result<(), String> {
    if crate::audio::recording_commands::is_recording().await || crate::audio::import::is_import_in_progress() {
        return Err("Stop the recording or import first.".into());
    }
    if !on && crate::policy::get().require_name_removal {
        return Err("Your organization requires this.".into());
    }
    let store = app.store(STORE).map_err(|e| e.to_string())?;
    store.set(REMOVE, on);
    let saved = store.save().map_err(|e| e.to_string());
    // If the choice could not be saved, stay on the safe side.
    OFF.store(!on && saved.is_ok(), Ordering::SeqCst);
    crate::audit::note(&app, "name_removal", if on { "on=true" } else { "on=false" }).await;
    saved
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub label: &'static str,
}

/// Model classes in id order, and the placeholder for each. None is left in the text:
/// a city, an ordinary date or a company name does not identify a person by itself.
const CLASSES: [Option<&str>; 29] = [
    Some("ACCOUNT"), Some("AGE"), Some("ACCOUNT"), Some("LOCATION"), Some("CARD"), Some("CARD"),
    None, Some("DATE OF BIRTH"), Some("DEVICE ID"), Some("LICENSE"), Some("EMAIL"), Some("IP ADDRESS"),
    Some("LICENSE"), None, Some("DEVICE ID"), Some("MEDICAL ID"), Some("ID NUMBER"), None,
    Some("PASSPORT"), Some("PASSWORD"), Some("NAME"), Some("PHONE"), Some("POSTCODE"), Some("SECRET"),
    Some("ADDRESS"), Some("ID NUMBER"), None, Some("USERNAME"), Some("VEHICLE ID"),
];
/// Lower than the usual 0.5: here a missed name is worse than an extra blank.
const THRESHOLD: f32 = 0.35;
/// Product names the model mistakes for people. Only an exact match is kept, so plain "Claude" is
/// still removed: it is also a person's name.
const PRODUCTS: [&str; 5] = [
    "parakeet", "nemotron", "claude code", "claude opus", "claude sonnet",
];
const WINDOW: usize = 384;
const OVERLAP: usize = 96;
const CLS: i64 = 2;
const SEP: i64 = 1;

struct Engine {
    session: Session,
    tokenizer: Tokenizer,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// Hashes of text this run already cleaned, so saving does not run the model twice.
static CLEANED: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Default::default);

fn key(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Engine {
    fn load() -> Result<Self> {
        crate::ensure_onnx_runtime_available().map_err(|e| anyhow!("{e}"))?;
        let (model, tokenizer) = models::privacy_model()?;
        let session = Session::builder()?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_execution_providers([CPUExecutionProvider::default().build()])?
            .with_intra_threads(2)?
            .with_intra_op_spinning(false)?
            .commit_from_file(model)?;
        let mut tokenizer = Tokenizer::from_file(tokenizer).map_err(|_| anyhow!("Privacy tokenizer is unreadable"))?;
        // The file asks for a cut at 512 tokens. Anything past the cut would go unchecked.
        tokenizer.with_truncation(None).map_err(|_| anyhow!("Privacy tokenizer is unusable"))?;
        Ok(Self { session, tokenizer })
    }

    fn find(&mut self, text: &str) -> Result<Vec<Span>> {
        let encoded = self.tokenizer.encode(text, false).map_err(|_| anyhow!("Privacy tokenizer failed"))?;
        let ids = encoded.get_ids();
        let mut spans = Vec::new();
        let mut from = 0;
        while from < ids.len() {
            let to = (from + WINDOW).min(ids.len());
            let mut row = vec![CLS];
            row.extend(ids[from..to].iter().map(|&id| id as i64));
            row.push(SEP);
            let input = Array2::from_shape_vec((1, row.len()), row)?;
            let mask = Array2::<i64>::ones(input.raw_dim());
            let outputs = self.session.run(ort::inputs![
                "input_ids" => TensorRef::from_array_view(input.view())?,
                "attention_mask" => TensorRef::from_array_view(mask.view())?
            ])?;
            let (shape, logits) = outputs[0].try_extract_tensor::<f32>()?;
            let classes = shape[2] as usize;
            if classes != CLASSES.len() * 2 + 1 {
                return Err(anyhow!("Privacy model has an unexpected output shape"));
            }
            for (i, &(start, end)) in encoded.get_offsets()[from..to].iter().enumerate() {
                let row = &logits[(i + 1) * classes..(i + 2) * classes];
                if row.iter().any(|v| !v.is_finite()) {
                    return Err(anyhow!("Privacy model returned an invalid score"));
                }
                let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let sum: f32 = row.iter().map(|v| (v - max).exp()).sum();
                // Score the masked classes together, so doubt about which kind does not save it.
                let mut total = 0.0;
                let mut best = (0.0, "");
                for (class, label) in CLASSES.iter().enumerate() {
                    let Some(label) = label else { continue };
                    let p = ((row[class * 2 + 1] - max).exp() + (row[class * 2 + 2] - max).exp()) / sum;
                    total += p;
                    if p > best.0 {
                        best = (p, label);
                    }
                }
                if total >= THRESHOLD {
                    spans.push(Span { start, end, label: best.1 });
                }
            }
            if to == ids.len() {
                break;
            }
            from = to - OVERLAP;
        }
        Ok(spans)
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '@'
}

/// Widen every span to whole words, then join spans that touch.
fn tidy(text: &str, spans: Vec<Span>) -> Vec<Span> {
    let spans = spans.into_iter().filter_map(|mut s| {
        let piece = &text[s.start..s.end];
        s.start += piece.len() - piece.trim_start_matches(|c: char| !is_word(c)).len();
        s.end -= piece.len() - piece.trim_end_matches(|c: char| !is_word(c)).len();
        if s.start >= s.end {
            return None;
        }
        s.start -= text[..s.start].chars().rev().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        s.end += text[s.end..].chars().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        // Keep the possessive out of the blank: "[NAME]'s".
        Some(s)
    }).collect();
    let mut out: Vec<Span> = Vec::new();
    for span in merge(spans) {
        match out.last_mut() {
            Some(last) if last.label == span.label
                && !text[last.end..span.start].chars().any(|c| c.is_alphanumeric() || ".?!;".contains(c))
                && span.start - last.end <= 3 => last.end = span.end,
            _ => out.push(span),
        }
    }
    out
}

/// Sort and join overlapping spans. The first (longest from the left) names the blank.
pub(crate) fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let mut out: Vec<Span> = Vec::new();
    for span in spans {
        match out.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => out.push(span),
        }
    }
    out
}

pub(crate) fn apply(text: &str, spans: &[Span]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for span in spans {
        out.push_str(&text[at..span.start]);
        out.push_str(&format!("[{}]", span.label));
        at = span.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Load the model now, so a recording or import can refuse to start without it.
pub fn ensure_ready() -> Result<()> {
    if !removal_is_on() {
        return Ok(());
    }
    let mut engine = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if engine.is_none() {
        *engine = Some(Engine::load()?);
    }
    Ok(())
}

pub async fn ready() -> Result<(), String> {
    tokio::task::spawn_blocking(ensure_ready).await.map_err(|e| e.to_string())?.map_err(|e| {
        log::error!("Privacy check unavailable: {e}");
        "The privacy model is not ready, so nothing can be transcribed. Open Settings > Privacy to install it.".to_string()
    })
}

fn detect(text: &str) -> Result<Vec<Span>> {
    if text.trim().is_empty() || !removal_is_on() {
        return Ok(Vec::new());
    }
    ensure_ready()?;
    let mut engine = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let mut spans = engine.as_mut().ok_or_else(|| anyhow!("Privacy model is not loaded"))?.find(text)?;
    // Placeholders from an earlier pass stay as they are.
    spans.retain(|s| {
        let open = text[..s.start].rfind('[');
        !(open.is_some_and(|o| !text[o..s.start].contains(']')) && text[s.end..].contains(']'))
    });
    let mut spans = tidy(text, spans);
    spans.retain(|s| s.label != "NAME" || !PRODUCTS.contains(&text[s.start..s.end].to_lowercase().as_str()));
    spans.extend(rules::find(text));
    Ok(merge(spans))
}

/// Clean one piece of text. Safe to call on text that is already clean.
pub fn redact(text: &str) -> Result<String> {
    if rules::is_automatic_title(text) || CLEANED.lock().unwrap_or_else(|e| e.into_inner()).contains(&key(text)) {
        return Ok(text.to_string());
    }
    let clean = apply(text, &detect(text)?);
    remember(&clean);
    Ok(clean)
}

fn remember(clean: &str) {
    // Text kept as spoken must still be checked if removal is turned on later.
    if !removal_is_on() {
        return;
    }
    CLEANED.lock().unwrap_or_else(|e| e.into_inner()).insert(key(clean));
}

pub async fn redact_all(texts: Vec<String>) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || texts.iter().map(|t| redact(t)).collect::<Result<Vec<_>>>())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| {
            log::error!("Privacy check failed: {e}");
            "The privacy check could not run, so nothing was saved.".to_string()
        })
}

/// A run of words by one speaker, already clean.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub speaker: Option<usize>,
    pub text: String,
    pub start: f64,
    pub end: f64,
}

fn turns(words: &[Word], first: usize, spans: &[Span], offsets: &[usize]) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let start = offsets[first + i];
        let end = start + word.text.len();
        let mut piece = String::new();
        let mut at = start;
        for span in spans.iter().filter(|s| s.start < end && s.end > start) {
            if span.start > at {
                piece.push_str(&word.text[at - start..span.start - start]);
            }
            // A blank covering several words is written once, where it begins. If it began in
            // text that has already been released, it is written at the start of this one.
            if span.start >= start || i == 0 {
                piece.push_str(&format!("[{}]", span.label));
            }
            at = span.end.min(end).max(at);
        }
        piece.push_str(&word.text[at - start..]);
        match out.last_mut() {
            Some(turn) if turn.speaker == word.speaker => {
                if !piece.is_empty() {
                    if !turn.text.is_empty() && piece.starts_with(|c: char| c.is_alphanumeric() || !c.is_ascii_punctuation() || "[($\"'".contains(c)) {
                        turn.text.push(' ');
                    }
                    turn.text.push_str(&piece);
                }
                turn.end = word.end;
            }
            _ => out.push(Turn { speaker: word.speaker, text: piece, start: word.start, end: word.end }),
        }
    }
    out.retain(|t| t.text.chars().any(char::is_alphanumeric));
    for turn in &out {
        remember(&turn.text);
    }
    out
}

/// Words that must follow before a sentence is shown. Enough for a phone number said digit by digit.
const AHEAD: usize = 12;
/// Speech with no end of a sentence is split anyway once this many words wait.
const MOST_HELD: usize = 45;
const CONTEXT: usize = 40;

/// Shows finished sentences and holds back the last words until more speech arrives, so a phone
/// number or name split by a pause is still recognised as one. Unreleased text stays in memory only.
#[derive(Default)]
pub struct Gate {
    context: Vec<Word>,
    held: Vec<Word>,
}

impl Gate {
    /// Add new speech; returns the sentences that are complete, cleaned with both sides in view.
    pub fn push(&mut self, words: Vec<Word>) -> Vec<Turn> {
        self.held.extend(words);
        let all = self.held.len();
        if !removal_is_on() {
            return self.release(vec![all]);
        }
        let ends = (1..(all + 1).saturating_sub(AHEAD)).filter(|&i| {
            all > MOST_HELD || self.held[i - 1].text.ends_with(['.', '?', '!']) || self.held[i - 1].speaker != self.held[i].speaker
        });
        self.release(ends.collect())
    }

    /// Release what is held, because nobody has spoken for a while or the recording ended.
    pub fn flush(&mut self) -> Vec<Turn> {
        self.release(vec![self.held.len()])
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Release up to the last of these places that is not inside a blank.
    fn release(&mut self, ends: Vec<usize>) -> Vec<Turn> {
        let all = self.held.len();
        if all == 0 || ends.is_empty() {
            return Vec::new();
        }
        let mut text = String::new();
        let mut offsets = Vec::new();
        for word in self.context.iter().chain(&self.held) {
            if !text.is_empty() {
                text.push(' ');
            }
            offsets.push(text.len());
            text.push_str(&word.text);
        }
        let before = self.context.len();
        let (end, out) = match detect(&text) {
            Ok(spans) => {
                let whole = |&i: &usize| i == all || !spans.iter().any(|s| s.start < offsets[before + i] && s.end > offsets[before + i]);
                let Some(end) = ends.into_iter().rev().find(whole) else { return Vec::new() };
                (end, turns(&self.held[..end], before, &spans, &offsets))
            }
            Err(error) => {
                log::error!("Privacy check failed; a segment was dropped: {error}");
                let end = ends[ends.len() - 1];
                let blocked = Turn { speaker: None, text: BLOCKED.to_string(), start: self.held[0].start, end: self.held[end - 1].end };
                (end, vec![blocked])
            }
        };
        self.context.extend(self.held.drain(..end));
        self.context.drain(..self.context.len().saturating_sub(CONTEXT));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[(&str, usize)]) -> Vec<Word> {
        list.iter().enumerate().map(|(i, (text, speaker))| Word {
            text: text.to_string(), start: i as f64, end: i as f64 + 0.5, speaker: Some(*speaker),
        }).collect()
    }

    fn layout(words: &[Word]) -> (String, Vec<usize>) {
        let mut text = String::new();
        let mut offsets = Vec::new();
        for w in words {
            if !text.is_empty() { text.push(' '); }
            offsets.push(text.len());
            text.push_str(&w.text);
        }
        (text, offsets)
    }

    #[test]
    fn number_split_between_segments_is_blanked_on_both_sides() {
        let all = words(&[("Call", 0), ("202", 0), ("555", 0), ("0142,", 1), ("please.", 1)]);
        let (text, offsets) = layout(&all);
        let spans = merge(rules::find(&text));
        assert_eq!(turns(&all[..3], 0, &spans, &offsets)[0].text, "Call [NUMBER]");
        assert_eq!(turns(&all[3..], 3, &spans, &offsets)[0].text, "[NUMBER], please.");
    }

    /// Tests that depend on the switch take turns.
    static SWITCH: Mutex<()> = Mutex::new(());

    #[test]
    fn switched_off_text_is_kept_but_never_counted_as_clean() {
        if std::env::var_os("PRIVACY_MODELS").is_some() { return; }
        let _turn = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
        OFF.store(true, Ordering::SeqCst);
        let kept = redact("Dana wrote this down");
        let mut gate = Gate::default();
        let turn = gate.push(words(&[("Dana", 0), ("agreed", 0)])); // nothing to check, so nothing to wait for
        OFF.store(false, Ordering::SeqCst);
        assert_eq!(kept.unwrap(), "Dana wrote this down");
        assert_eq!(turn[0].text, "Dana agreed");
        assert!(redact("Dana wrote this down").is_err());
        assert!(redact("Dana agreed").is_err());
    }

    #[test]
    fn without_a_model_text_is_blocked_not_passed_through() {
        let _turn = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
        // Unit tests never install the model, so detection must fail.
        if std::env::var_os("PRIVACY_MODELS").is_some() { return; }
        assert!(redact("Samuel called").is_err());
        let mut gate = Gate::default();
        assert!(gate.push(words(&[("Samuel", 0), ("called", 0)])).is_empty());
        let out = gate.flush();
        assert_eq!(out[0].text, BLOCKED);
        assert!(gate.is_empty());
    }

    #[test]
    fn finished_sentences_do_not_wait_for_the_next_speech() {
        if std::env::var_os("PRIVACY_MODELS").is_some() { return; }
        let _turn = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
        let mut gate = Gate::default();
        let said = |text: &str| -> Vec<Word> { words(&text.split(' ').map(|w| (w, 0)).collect::<Vec<_>>()) };
        // No model in unit tests, so a release shows up as one blocked piece. Its end tells how far it went.
        assert!(gate.push(said("This is done. But this part is not")).is_empty()); // only 5 words follow
        assert_eq!(gate.push(said("and it goes on for quite a bit more"))[0].end, 2.5);
        assert_eq!(gate.held[0].text, "But");
        assert!(gate.push(said("still")).is_empty());
        let long = vec!["word"; 50].join(" ");
        assert_eq!(gate.push(said(&long)).len(), 1); // no sentence ends, but it does not wait forever
        assert_eq!(gate.held.len(), AHEAD);
        gate.flush();
        assert!(gate.is_empty() && gate.context.len() == CONTEXT);
    }

    #[test]
    fn spans_grow_to_whole_words() {
        let text = "ask Samuel's team";
        let spans = tidy(text, vec![Span { start: 5, end: 7, label: "NAME" }]);
        assert_eq!(apply(text, &spans), "ask [NAME]'s team");
    }

    /// Real model check: PRIVACY_MODELS=folder cargo test real_privacy -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_privacy() {
        models::set_directory_for_test(std::env::var("PRIVACY_MODELS").unwrap().into());
        let clock = std::time::Instant::now();
        ensure_ready().unwrap();
        println!("load {:?}", clock.elapsed());
        for line in std::fs::read_to_string(std::env::var("PRIVACY_TEXT").unwrap()).unwrap().lines() {
            let clock = std::time::Instant::now();
            let out = redact(line).unwrap();
            println!("{:>4}ms  {out}", clock.elapsed().as_millis());
            assert_eq!(apply(&out, &detect(&out).unwrap()), out, "second pass must change nothing");
        }
    }
}
