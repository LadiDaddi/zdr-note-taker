//! The small status window near the bottom of the screen. It never takes focus, or the words
//! would be typed into it instead of the user's app. It has no access to app commands.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "dictation";
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 44.0;

pub enum State {
    Hidden,
    Listening { hands_free: bool },
    Working,
    Problem(String),
}

static LISTENING: AtomicBool = AtomicBool::new(false);
static CHANGE: AtomicU64 = AtomicU64::new(0);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    if super::typing::wayland() {
        return Ok(());
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("indicator.html".into()))
        .title("ZDR Note Taker dictation")
        .inner_size(WIDTH, HEIGHT)
        // GTK gives a fixed-size window its own 200 px minimum height.
        .resizable(cfg!(target_os = "linux"))
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    Ok(())
}

pub fn show(app: &AppHandle, state: State) {
    LISTENING.store(matches!(state, State::Listening { .. }), Ordering::SeqCst);
    apply(app, state);
}

/// Report the end of an earlier dictation, unless a new one is already listening.
pub fn finish(app: &AppHandle, state: State) {
    if !LISTENING.load(Ordering::SeqCst) {
        apply(app, state);
    }
}

fn apply(app: &AppHandle, state: State) {
    let change = CHANGE.fetch_add(1, Ordering::SeqCst) + 1;
    #[cfg(target_os = "linux")]
    if super::typing::wayland() {
        return notify(change, state);
    }
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let (kind, text) = match &state {
        State::Hidden => {
            let _ = window.hide();
            return;
        }
        State::Listening { hands_free: false } => ("listening", "Listening. Let go to finish."),
        State::Listening { hands_free: true } => ("listening", "Listening. Tap to finish, Esc to cancel."),
        State::Working => ("working", "Writing"),
        State::Problem(text) => ("problem", text.as_str()),
    };
    let _ = window.eval(format!("show({}, {})", serde_json::json!(kind), serde_json::json!(text)));
    place(app, &window);
    let _ = window.show();
    if matches!(state, State::Problem(_)) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            if CHANGE.load(Ordering::SeqCst) == change {
                let _ = window.hide();
            }
            drop(app);
        });
    }
}

/// A new window would take focus on Wayland, so the desktop's notifications show the status.
#[cfg(target_os = "linux")]
fn notify(change: u64, state: State) {
    static SHOWN: std::sync::Mutex<Option<notify_rust::NotificationHandle>> = std::sync::Mutex::new(None);
    std::thread::spawn(move || {
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        if CHANGE.load(Ordering::SeqCst) != change {
            return;
        }
        let (text, time) = match state {
            State::Hidden => return drop(shown.take().map(|n| n.close())),
            State::Listening { .. } => ("Listening".to_string(), notify_rust::Timeout::Never),
            State::Working => ("Writing".to_string(), notify_rust::Timeout::Never),
            State::Problem(text) => (text, notify_rust::Timeout::Milliseconds(4000)),
        };
        let mut notification = notify_rust::Notification::new();
        notification.appname("ZDR Note Taker").summary(&text).timeout(time).hint(notify_rust::Hint::Transient(true));
        if let Some(earlier) = shown.as_ref() {
            notification.id(earlier.id());
        }
        match notification.show() {
            Ok(handle) => *shown = Some(handle),
            Err(e) => log::warn!("Could not show the dictation status: {e}"),
        }
    });
}

/// Bottom centre of the screen the mouse is on.
fn place(app: &AppHandle, window: &tauri::WebviewWindow) {
    let monitor = app.cursor_position().ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    let _ = window.set_position(PhysicalPosition::new(
        area.position.x + (area.size.width as i32 - (WIDTH * scale) as i32) / 2,
        area.position.y + area.size.height as i32 - ((HEIGHT + 24.0) * scale) as i32,
    ));
}
