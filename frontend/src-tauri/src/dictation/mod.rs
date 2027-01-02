//! Personal dictation: hold right Alt (right Command on a Mac), speak, and the words are typed
//! where the cursor is. Double-tap to keep listening, then tap once to finish.
//!
//! Audio stays in memory. Dictated text never goes to the log, and is saved in the encrypted
//! database only if the user turned that on. The latest dictation stays in memory for a few
//! minutes so it can be recovered, then it is dropped.

mod key;
mod microphone;
mod pill;
mod place;
pub mod text;
mod typing;
#[cfg(target_os = "linux")]
mod wayland;

use anyhow::{anyhow, Result};
use pill::State;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_store::StoreExt;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const STORE: &str = "dictation.json";
/// The microphone opens only after the key has been down this long, so a stray tap never opens it.
const HOLD: Duration = Duration::from_millis(150);
/// A press shorter than this is a tap.
const TAP: Duration = Duration::from_millis(300);
/// The second tap must start within this time after the first.
const DOUBLE_TAP: Duration = Duration::from_millis(400);
const MAX_LENGTH: Duration = Duration::from_secs(5 * 60);
const KEEP_LAST: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub remove_fillers: bool,
    pub replacements: Vec<text::Replacement>,
    pub styles: Styles,
    /// Days to keep dictated text, with today as the first. 0 keeps none.
    pub keep_days: u32,
}

/// One for each kind of app.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Styles {
    messages: text::Style,
    work: text::Style,
    email: text::Style,
    other: text::Style,
}

impl Styles {
    fn here(&self) -> text::Style {
        if *self == Self::default() {
            return text::Style::default(); // No need to look at the active app.
        }
        match place::current() {
            place::Place::Messages => self.messages,
            place::Place::Work => self.work,
            place::Place::Email => self.email,
            place::Place::Other => self.other,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { enabled: true, remove_fillers: true, replacements: Vec::new(), styles: Styles::default(), keep_days: 0 }
    }
}

#[derive(Serialize)]
pub struct Status {
    settings: Settings,
    /// The desktop provides the key, not the app.
    wayland: bool,
    /// Why dictation cannot work here, if it cannot.
    unsupported: Option<&'static str>,
    /// Why the dictation key does not work, if it does not.
    problem: Option<String>,
}

static SETTINGS: RwLock<Option<Settings>> = RwLock::new(None);
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);
static KEYS: Mutex<Option<UnboundedSender<Key>>> = Mutex::new(None);
static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn settings() -> Settings {
    SETTINGS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    Down(Instant),
    Up(Instant),
    /// Another key was pressed while the dictation key was down.
    Other,
    /// The desktop asked for this. Wayland only.
    Start(Instant),
    Stop,
    Toggle(Instant),
    /// Escape, or the feature was switched off.
    Cancel,
    /// The time set by `wait` has passed.
    Timer,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Idle,
    /// Down, but not long enough to know what the user wants.
    Pressed(Instant),
    /// Tapped once. A second tap starts hands-free listening.
    Tapped(Instant),
    /// Listening until the key is let go.
    Held(Instant),
    /// Listening until the next press.
    HandsFree(Instant),
}

#[derive(Debug, PartialEq)]
enum Action {
    Nothing,
    Start,
    Finish,
    Discard,
}

fn step(mode: Mode, key: Key) -> (Mode, Action) {
    match (mode, key) {
        (Mode::Tapped(up), Key::Down(at)) if at.saturating_duration_since(up) <= DOUBLE_TAP => (Mode::HandsFree(at), Action::Start),
        (Mode::Idle | Mode::Tapped(_), Key::Down(at)) => (Mode::Pressed(at), Action::Nothing),
        (Mode::Pressed(since), Key::Timer) => (Mode::Held(since), Action::Start),
        (Mode::Pressed(_), Key::Up(at)) => (Mode::Tapped(at), Action::Nothing),
        (Mode::Idle, Key::Start(at) | Key::Toggle(at)) => (Mode::HandsFree(at), Action::Start),
        (Mode::Held(_) | Mode::HandsFree(_), Key::Stop | Key::Toggle(_)) => (Mode::Idle, Action::Finish),
        (Mode::Pressed(_) | Mode::Tapped(_), Key::Timer | Key::Other | Key::Cancel) => (Mode::Idle, Action::Nothing),
        (Mode::Held(since), Key::Up(at)) if at.saturating_duration_since(since) < TAP => (Mode::Tapped(at), Action::Discard),
        (Mode::Held(_), Key::Up(_)) | (Mode::HandsFree(_), Key::Down(_)) => (Mode::Idle, Action::Finish),
        (Mode::Held(_) | Mode::HandsFree(_), Key::Timer) => (Mode::Idle, Action::Finish),
        (Mode::Held(_), Key::Other) | (Mode::Held(_) | Mode::HandsFree(_), Key::Cancel) => (Mode::Idle, Action::Discard),
        (mode, _) => (mode, Action::Nothing),
    }
}

/// When `Key::Timer` is due.
fn wait(mode: Mode) -> Option<Instant> {
    match mode {
        Mode::Idle => None,
        Mode::Pressed(at) => Some(at + HOLD),
        Mode::Tapped(at) => Some(at + DOUBLE_TAP),
        Mode::Held(at) | Mode::HandsFree(at) => Some(at + MAX_LENGTH),
    }
}

/// Call once at startup.
pub fn start(app: &AppHandle) {
    let stored = app.store(STORE).ok().and_then(|s| s.get("settings"))
        .and_then(|v| serde_json::from_value::<Settings>(v).ok())
        .unwrap_or_default();
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Some(stored.clone());
    if typing::unsupported().is_some() {
        return;
    }
    if let Err(e) = pill::create(app) {
        log::error!("Could not create the dictation indicator: {e}");
    }
    let (key_sender, keys) = unbounded_channel();
    *KEYS.lock().unwrap_or_else(|e| e.into_inner()) = Some(key_sender);
    let (jobs, recordings) = unbounded_channel();
    tauri::async_runtime::spawn(listen(app.clone(), keys, jobs));
    tauri::async_runtime::spawn(write_out(app.clone(), recordings));
    key::ON.store(stored.enabled, Ordering::Relaxed);
    if typing::wayland() {
        return;
    }
    if let Err(e) = key::watch() {
        log::error!("The dictation key is unavailable: {e}");
        set_problem(Some(format!("The dictation key does not work: {e}")));
    }
}

/// A request from the desktop, such as `--dictation start`. Returns false if this is not one.
pub fn command(args: &[String]) -> bool {
    let Some(at) = args.iter().position(|a| a == "--dictation") else { return false };
    if settings().enabled {
        match args.get(at + 1).map(String::as_str) {
            Some("start") => send(Key::Start(Instant::now())),
            Some("stop") => send(Key::Stop),
            Some("toggle") => send(Key::Toggle(Instant::now())),
            _ => {}
        }
    }
    true
}

/// Load the speech model early, so the first dictation does not wait for it.
pub async fn preload(app: &AppHandle) {
    if typing::unsupported().is_none() && settings().enabled {
        let _lifecycle = crate::audio::common::acquire_engine_lifecycle_lock().await;
        if let Err(e) = load_model(app).await {
            log::info!("Speech model not preloaded for dictation: {e}");
        }
    }
}

fn set_problem(problem: Option<String>) {
    *PROBLEM.lock().unwrap_or_else(|e| e.into_inner()) = problem;
}

fn send(key: Key) {
    if let Some(keys) = KEYS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = keys.send(key);
    }
}

/// Follows the dictation key and owns the microphone. Finished recordings go to `write_out`, so a new
/// dictation can start while the last one is still being transcribed.
async fn listen(app: AppHandle, mut keys: UnboundedReceiver<Key>, jobs: UnboundedSender<Vec<f32>>) {
    let mut mode = Mode::Idle;
    let mut microphone: Option<microphone::Microphone> = None;
    loop {
        let due = wait(mode);
        let key = tokio::select! {
            // Opening the microphone takes time. Keys pressed meanwhile come before the timer.
            biased;
            key = keys.recv() => match key { Some(key) => key, None => return },
            _ = tokio::time::sleep_until(due.unwrap_or_else(Instant::now).into()), if due.is_some() => Key::Timer,
        };
        let (next, action) = step(mode, key);
        mode = next;
        match action {
            Action::Nothing => {}
            Action::Start => {
                let opened = if let Err(e) = crate::policy::allow_dictation() {
                    Err(anyhow!(e))
                } else if crate::audio::recording_commands::is_recording().await {
                    Err(anyhow!("Dictation is off during a recording"))
                } else if crate::audio::import::is_import_in_progress() {
                    Err(anyhow!("Dictation is off during an import"))
                } else if let Err(e) = typing::check_permission() {
                    Err(e)
                } else {
                    microphone::Microphone::open(&app).await
                };
                match opened {
                    Ok(opened) => {
                        microphone = Some(opened);
                        let hands_free = matches!(mode, Mode::HandsFree(_));
                        // While the key is held, any other key cancels.
                        if hands_free {
                            escape(&app, true);
                        }
                        pill::show(&app, State::Listening { hands_free });
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move { preload(&app).await });
                    }
                    Err(e) => {
                        mode = Mode::Idle;
                        log::warn!("Dictation did not start: {e}");
                        pill::show(&app, State::Problem(e.to_string()));
                    }
                }
            }
            Action::Finish | Action::Discard => {
                escape(&app, false);
                let Some(open) = microphone.take() else { continue };
                if action == Action::Finish {
                    // People let go of the key on the last syllable.
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    pill::show(&app, State::Working);
                    match open.finish().await {
                        Ok(samples) => drop(jobs.send(samples)),
                        Err(e) => {
                            log::error!("Dictation microphone failed: {e}");
                            pill::show(&app, State::Problem("The microphone stopped working".into()));
                        }
                    }
                } else {
                    let _ = open.finish().await;
                    pill::show(&app, State::Hidden);
                }
            }
        }
    }
}

async fn write_out(app: AppHandle, mut recordings: UnboundedReceiver<Vec<f32>>) {
    while let Some(samples) = recordings.recv().await {
        let clock = Instant::now();
        let seconds = samples.len() as f64 / 16_000.0;
        let state = match write_one(&app, samples).await {
            Ok(true) => State::Hidden,
            Ok(false) => State::Problem("No speech heard".into()),
            Err(e) => {
                log::error!("Dictation failed: {e:#}");
                State::Problem(e.to_string())
            }
        };
        log::info!("Dictation: {seconds:.1}s of audio handled in {:.1}s", clock.elapsed().as_secs_f64());
        pill::finish(&app, state);
    }
}

/// Returns false when there was no speech.
async fn write_one(app: &AppHandle, samples: Vec<f32>) -> Result<bool> {
    let pieces = tokio::task::spawn_blocking(move || speech(&samples)).await??;
    if pieces.is_empty() {
        return Ok(false);
    }
    let raw = {
        let _lifecycle = crate::audio::common::acquire_engine_lifecycle_lock().await;
        load_model(app).await?;
        let engine = crate::parakeet_engine::commands::PARAKEET_ENGINE.lock().unwrap_or_else(|e| e.into_inner()).clone()
            .ok_or_else(|| anyhow!("The speech model is not ready"))?;
        transcribe(&engine, pieces).await?
    };
    let settings = settings();
    let styles = settings.styles.clone();
    let style = tokio::task::spawn_blocking(move || styles.here()).await?;
    let text = text::tidy(&raw, settings.remove_fillers, style, &settings.replacements);
    if text.is_empty() {
        return Ok(false);
    }
    remember(&text);
    // A space lets the next dictation follow on.
    let typed = format!("{text} ");
    let result = tokio::task::spawn_blocking(move || typing::type_text(&typed)).await?;
    // Also if typing failed. Then it is most useful.
    crate::scratchpad::keep(app, &text, settings.keep_days).await;
    result.map(|_| true)
}

async fn load_model(app: &AppHandle) -> Result<()> {
    crate::parakeet_engine::commands::parakeet_validate_model_ready_with_config(app).await
        .map(|_| ())
        .map_err(|e| {
            log::warn!("Speech model unavailable: {e}");
            anyhow!("The speech model is not installed or not ready yet")
        })
}

/// Keep the parts with speech, in pieces the speech model can handle.
fn speech(samples: &[f32]) -> Result<Vec<Vec<f32>>> {
    // Resampling loud speech can overshoot full volume, which speech detection does not accept.
    let samples: Vec<f32> = samples.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
    let segments = crate::audio::vad::get_speech_chunks(&samples, 2000)?;
    Ok(segments.iter()
        .flat_map(|s| crate::audio::common::split_segment_at_silence(s, 25 * 16_000))
        .map(|s| s.samples)
        .filter(|s| s.len() >= 1600)
        .collect())
}

async fn transcribe(engine: &crate::parakeet_engine::ParakeetEngine, pieces: Vec<Vec<f32>>) -> Result<String> {
    let mut out = Vec::new();
    for piece in pieces {
        out.push(engine.transcribe_audio(piece).await?.trim().to_string());
    }
    Ok(out.join(" "))
}

fn remember(text: &str) {
    let now = Instant::now();
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((text.to_string(), now));
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(KEEP_LAST).await;
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref().is_some_and(|(_, at)| *at == now) {
            *last = None;
        }
    });
}

/// Escape cancels hands-free listening. Other apps get it the rest of the time.
fn escape(app: &AppHandle, on: bool) {
    const ESCAPE: Shortcut = Shortcut { mods: Modifiers::empty(), key: Code::Escape, id: Code::Escape as u32 };
    if typing::wayland() {
        return;
    }
    let keys = app.global_shortcut();
    if on == keys.is_registered(ESCAPE) {
        return;
    }
    let result = if on {
        keys.on_shortcut(ESCAPE, |_, _, event| {
            if event.state == ShortcutState::Pressed {
                send(Key::Cancel);
            }
        })
    } else {
        keys.unregister(ESCAPE)
    };
    if let Err(e) = result {
        log::warn!("Escape shortcut: {e}");
    }
}

#[tauri::command]
pub async fn get_dictation() -> Status {
    Status {
        settings: settings(),
        wayland: typing::wayland(),
        unsupported: typing::unsupported(),
        problem: PROBLEM.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

#[tauri::command]
pub async fn set_dictation(app: AppHandle, settings: Settings) -> Result<(), String> {
    if let Some(reason) = typing::unsupported() {
        return Err(reason.into());
    }
    if settings.enabled {
        crate::policy::allow_dictation()?;
    }
    if settings.enabled != self::settings().enabled {
        crate::audit::note(&app, "dictation", if settings.enabled { "on=true" } else { "on=false" }).await;
    }
    let kept = self::settings().keep_days;
    if settings.keep_days != kept {
        crate::policy::allow_dictation_history().or_else(|e| if settings.keep_days == 0 { Ok(()) } else { Err(e) })?;
        crate::audit::note(&app, "dictation_history", &format!("days={}", settings.keep_days)).await;
    }
    key::ON.store(settings.enabled, Ordering::Relaxed);
    if !settings.enabled {
        send(Key::Cancel);
    }
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Some(settings.clone());
    let store = app.store(STORE).map_err(|e| e.to_string())?;
    store.set("settings", serde_json::to_value(&settings).map_err(|e| e.to_string())?);
    store.save().map_err(|e| e.to_string())?;
    if settings.keep_days < kept {
        crate::records::clean_up(&app).await;
    }
    Ok(())
}

/// The latest dictation, if it is less than ten minutes old. Held in memory only.
#[tauri::command]
pub async fn get_last_dictation() -> Option<String> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(text, _)| text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(keys: &[Key]) -> Vec<Action> {
        let mut mode = Mode::Idle;
        keys.iter().map(|key| {
            let (next, action) = step(mode, *key);
            mode = next;
            action
        }).filter(|a| *a != Action::Nothing).collect()
    }

    #[test]
    fn hold_double_tap_and_cancel() {
        use Action::{Discard, Finish, Start};
        let t = Instant::now();
        let down = |n| Key::Down(t + Duration::from_millis(n));
        let up = |n| Key::Up(t + Duration::from_millis(n));
        // Hold to talk.
        assert_eq!(run(&[down(0), Key::Timer, up(900)]), [Start, Finish]);
        // One tap never opens the microphone.
        assert_eq!(run(&[down(0), up(80), Key::Timer]), []);
        // Two taps listen until the next press. That press's release does nothing.
        assert_eq!(run(&[down(0), up(80), down(250), up(330)]), [Start]);
        assert_eq!(run(&[down(0), up(80), down(250), up(330), down(9000), up(9080), Key::Timer]), [Start, Finish]);
        // Ending with a double tap must not start again.
        assert_eq!(run(&[down(0), up(80), down(250), up(330), down(9000), up(9080), down(9200), up(9280), Key::Timer]), [Start, Finish]);
        // A slow first tap still counts.
        assert_eq!(run(&[down(0), Key::Timer, up(250), down(450), up(500)]), [Start, Discard, Start]);
        // Two taps far apart are two single taps.
        assert_eq!(run(&[down(0), up(80), down(900), up(980)]), []);
        // Alt with another key is not dictation, before or after listening starts.
        assert_eq!(run(&[down(0), Key::Other, Key::Timer, up(900)]), []);
        assert_eq!(run(&[down(0), Key::Timer, Key::Other, up(900)]), [Start, Discard]);
        assert_eq!(run(&[down(0), up(80), down(250), up(330), Key::Cancel]), [Start, Discard]);
        // The maximum length.
        assert_eq!(run(&[down(0), Key::Timer, Key::Timer, up(900)]), [Start, Finish]);
        // The desktop's own key. A second start changes nothing.
        assert_eq!(run(&[Key::Start(t), Key::Start(t), Key::Stop, Key::Stop]), [Start, Finish]);
        assert_eq!(run(&[Key::Toggle(t), Key::Toggle(t)]), [Start, Finish]);
        assert_eq!(run(&[Key::Cancel, Key::Timer, Key::Other, up(0)]), []);
    }

    #[test]
    fn settings_saved_by_an_older_version_still_load() {
        let old = serde_json::json!({ "enabled": false, "shortcut": "F9", "remove_fillers": false, "replacements": [] });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(!settings.enabled && !settings.remove_fillers && settings.keep_days == 0);
        assert_eq!(settings.styles, Styles::default());
    }

    /// Real speech model, then real key presses into a real text box.
    /// Same variables as `real_end_to_end`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn real_dictation() {
        let models = std::path::PathBuf::from(std::env::var("E2E_MODELS").unwrap());
        let engine = crate::parakeet_engine::ParakeetEngine::new_with_models_dir(Some(models)).unwrap();
        engine.discover_models().await.unwrap();
        engine.load_model("parakeet-tdt-0.6b-v3-int8").await.unwrap();
        let wav = std::env::var("E2E_WAV").unwrap();
        let samples = crate::audio::decoder::decode_audio_file(std::path::Path::new(&wav)).unwrap().to_speech_format();
        for seconds in [5, 30] {
            let part = samples[..samples.len().min(seconds * 16_000)].to_vec();
            let clock = Instant::now();
            let raw = transcribe(&engine, speech(&part).unwrap()).await.unwrap();
            let text = text::tidy(&raw, true, text::Style::Formal, &[]);
            println!("{seconds}s of audio in {:?}: {text}", clock.elapsed());
            assert!(text.to_lowercase().contains("budget"));
            assert_eq!(typing::tests::type_into_text_box(&text), text);
        }
        assert!(speech(&vec![0.0; 32_000]).unwrap().is_empty());
    }
}
