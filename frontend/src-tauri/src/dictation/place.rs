//! What kind of app the text goes to, to pick a style. Only asked while typing, and never saved or logged.
//!
//! The app's own name decides. For a browser the window title does, where the system gives it.
//! macOS and Wayland give no title here, and Wayland gives no name either.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Messages,
    Work,
    Email,
    Other,
}

const EMAIL: &[&str] = &["outlook", "olk", "hxoutlook", "thunderbird", "com.apple.mail", "com.microsoft.outlook", "org.mozilla.thunderbird", "geary", "evolution", "mailspring", "proton mail", "protonmail-bridge", "superhuman", "spark"];
const WORK: &[&str] = &["slack", "com.tinyspeck.slackmacgap", "teams", "ms-teams", "com.microsoft.teams2", "com.microsoft.teams", "teams-for-linux", "zoom", "us.zoom.xos", "webex", "ciscocollabhost", "mattermost", "rocket.chat", "zulip"];
const MESSAGES: &[&str] = &["whatsapp", "whatsapp.root", "net.whatsapp.whatsapp", "telegram", "telegramdesktop", "org.telegram.desktop", "ru.keepcoder.telegram", "signal", "org.whispersystems.signal-desktop", "discord", "com.hnc.discord", "messenger", "com.apple.mobilesms", "phoneexperiencehost", "beeper"];
/// Programs that show other apps or websites, so only the title tells.
const WINDOWS_TO_OTHERS: &[&str] = &["chrome", "google-chrome", "chromium", "chromium-browser", "msedge", "microsoft-edge", "firefox", "librewolf", "zen", "brave", "brave-browser", "vivaldi", "vivaldi-stable", "opera", "comet", "arc", "applicationframehost"];

const TITLES: &[(&str, Place)] = &[
    ("gmail", Place::Email), ("outlook", Place::Email), ("proton mail", Place::Email), ("yahoo mail", Place::Email), ("fastmail", Place::Email),
    ("slack", Place::Work), ("microsoft teams", Place::Work), ("google chat", Place::Work), ("linkedin", Place::Work),
    ("whatsapp", Place::Messages), ("messenger", Place::Messages), ("telegram web", Place::Messages), ("discord", Place::Messages), ("instagram", Place::Messages), ("google messages", Place::Messages),
];

fn place(app: &str, title: &str) -> Place {
    let app = app.to_lowercase();
    let app = app.strip_suffix(".exe").unwrap_or(&app);
    for (names, place) in [(EMAIL, Place::Email), (WORK, Place::Work), (MESSAGES, Place::Messages)] {
        if names.contains(&app) {
            return place;
        }
    }
    if !WINDOWS_TO_OTHERS.contains(&app) {
        return Place::Other;
    }
    // A page can be about one of these, so look at the site's name, which titles end with:
    // "Inbox - me@example.com - Gmail - Google Chrome". Some put it first: "Slack | general".
    let title = title.to_lowercase();
    let mut names = vec![title];
    for mark in [" - ", " | ", " — ", " – "] {
        names = names.iter().flat_map(|n| n.split(mark).map(|p| p.trim().to_string()).collect::<Vec<_>>()).collect();
    }
    names.iter().find_map(|name| {
        // "(3) WhatsApp" counts unread messages.
        let name = name.trim_start_matches(|c: char| c == '(' || c == ')' || c.is_ascii_digit() || c == '+' || c == ' ');
        TITLES.iter().find(|(site, _)| name == *site).map(|(_, place)| *place)
    }).unwrap_or(Place::Other)
}

pub fn current() -> Place {
    active().map_or(Place::Other, |(app, title)| place(&app, &title))
}

/// The program's name and the title of its window.
#[cfg(windows)]
fn active() -> Option<(String, String)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
    // SAFETY: each buffer is passed with its own length, and the process handle is closed.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut title = [0u16; 512];
        let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let (mut path, mut size) = ([0u16; 1024], 1024u32);
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if found == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..size as usize]);
        Some((path.rsplit('\\').next()?.to_string(), String::from_utf16_lossy(&title[..length])))
    }
}

#[cfg(target_os = "macos")]
fn active() -> Option<(String, String)> {
    use objc::runtime::Object;
    use objc::{class, msg_send, sel, sel_impl};
    // SAFETY: these methods take no arguments and may return nil, which is checked.
    objc::rc::autoreleasepool(|| unsafe {
        let workspace: *const Object = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *const Object = msg_send![workspace, frontmostApplication];
        if app.is_null() {
            return None;
        }
        let name: *const Object = msg_send![app, bundleIdentifier];
        if name.is_null() {
            return None;
        }
        let bytes: *const std::os::raw::c_char = msg_send![name, UTF8String];
        (!bytes.is_null()).then(|| (std::ffi::CStr::from_ptr(bytes).to_string_lossy().into_owned(), String::new()))
    })
}

#[cfg(target_os = "linux")]
fn active() -> Option<(String, String)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    if super::typing::wayland() {
        return None;
    }
    let (x, screen) = x11rb::connect(None).ok()?;
    let root = x.setup().roots.get(screen)?.root;
    let atom = |name: &str| Some(x.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let window = x.get_property(false, root, atom("_NET_ACTIVE_WINDOW")?, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next()?;
    // Two names, each ending in a zero. The second is the program's.
    let class = x.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256).ok()?.reply().ok()?.value;
    let class = class.split(|b| *b == 0).filter(|part| !part.is_empty()).last()?;
    let title = x.get_property(false, window, atom("_NET_WM_NAME")?, atom("UTF8_STRING")?, 0, 512).ok()?.reply().ok()?.value;
    Some((String::from_utf8_lossy(class).into_owned(), String::from_utf8_lossy(&title).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_and_websites_are_told_apart() {
        for (app, title, kind) in [
            ("OUTLOOK.EXE", "Inbox", Place::Email),
            ("olk.exe", "", Place::Email),
            ("com.apple.mail", "", Place::Email),
            ("ms-teams.exe", "Chat", Place::Work),
            ("Slack", "general", Place::Work),
            ("ApplicationFrameHost.exe", "WhatsApp", Place::Messages),
            ("chrome.exe", "Inbox (2) - me@example.com - Gmail - Google Chrome", Place::Email),
            ("firefox", "(3) WhatsApp — Mozilla Firefox", Place::Messages),
            ("msedge.exe", "Chat | Microsoft Teams - Work - Microsoft Edge", Place::Work),
            // A page about an app is not that app, and a document is not its name.
            ("chrome.exe", "How to leave Slack for good - Example News - Google Chrome", Place::Other),
            ("WINWORD.EXE", "Slack - Word", Place::Other),
            ("", "", Place::Other),
        ] {
            assert_eq!(place(app, title), kind, "{app} {title}");
        }
    }
}
