//! Types text into the active app with simulated key presses.
//!
//! The clipboard is not used, so nothing lands in clipboard history or cloud clipboard sync.
//! Windows blocks this for apps running as administrator, and does not report that it did.

use anyhow::{anyhow, Result};
use std::time::{Duration, Instant};

const STUCK: &str = "A Ctrl, Alt, Shift or similar key is stuck down";

/// Why dictation cannot work on this computer at all, if it cannot.
pub fn unsupported() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        static CAN_TYPE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let can_type = *CAN_TYPE.get_or_init(|| if wayland() { super::wayland::can_type() } else { std::env::var_os("DISPLAY").is_some() });
        if !can_type {
            return Some("Dictation does not work in this Wayland session, because the desktop does not let apps type. GNOME and KDE are like this. Use an X11 (Xorg) session, or a desktop such as Hyprland or Sway. Meeting notes still work.");
        }
    }
    None
}

pub fn wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Checks permission to type before listening, so nobody dictates into nothing.
pub fn check_permission() -> Result<()> {
    #[cfg(target_os = "macos")]
    if !platform::trusted(true) {
        return Err(anyhow!("Allow this app in Accessibility settings"));
    }
    Ok(())
}

pub fn type_text(text: &str) -> Result<()> {
    platform::type_text(text)
}

/// With Ctrl or Alt still down, typed letters would act as shortcuts in the user's app.
fn wait_until_released(mut held: impl FnMut() -> Result<bool>) -> Result<()> {
    // Longer than one dictation, because the next one may already be held down.
    let limit = Instant::now() + super::MAX_LENGTH + Duration::from_secs(10);
    while held()? {
        if Instant::now() > limit {
            return Err(anyhow!(STUCK));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    pub fn type_text(text: &str) -> Result<()> {
        let key = |unit: u16, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: unit, dwFlags: KEYEVENTF_UNICODE | flags, time: 0, dwExtraInfo: 0 } },
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        // Small groups with short gaps: some apps lose keys that arrive all at once.
        for group in units.chunks(16) {
            // SAFETY: GetAsyncKeyState takes any key code and has no other requirements.
            wait_until_released(|| Ok([VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|&k| unsafe { GetAsyncKeyState(k as i32) } < 0)))?;
            let inputs: Vec<INPUT> = group.iter().flat_map(|&u| [key(u, 0), key(u, KEYEVENTF_KEYUP)]).collect();
            // SAFETY: `inputs` is a valid array of `inputs.len()` INPUT values for the whole call.
            let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
            if sent as usize != inputs.len() {
                return Err(anyhow!("Windows blocked typing. Copy the text from Settings > Dictation."));
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use objc::runtime::{Object, YES};
    use objc::{class, msg_send, sel, sel_impl};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: *const Object;
        fn AXIsProcessTrustedWithOptions(options: *const Object) -> u8;
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }

    /// macOS drops simulated keys, without an error, unless the user allows the app under
    /// System Settings > Privacy & Security > Accessibility. `ask` shows the system's request.
    pub fn trusted(ask: bool) -> bool {
        // SAFETY: the key is a constant CFString, which is also an NSString. The dictionary is
        // released by the pool after the call that reads it.
        objc::rc::autoreleasepool(|| unsafe {
            let ask: *const Object = msg_send![class!(NSNumber), numberWithBool: if ask { YES } else { objc::runtime::NO }];
            let options: *const Object = msg_send![class!(NSDictionary), dictionaryWithObject: ask forKey: kAXTrustedCheckOptionPrompt];
            AXIsProcessTrustedWithOptions(options) != 0
        })
    }

    pub fn type_text(text: &str) -> Result<()> {
        if !trusted(false) {
            return Err(anyhow!("macOS blocked typing. Copy the text from Settings > Dictation."));
        }
        let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| anyhow!("macOS refused a keyboard source"))?;
        let held = CGEventFlags::CGEventFlagShift | CGEventFlags::CGEventFlagControl | CGEventFlags::CGEventFlagAlternate | CGEventFlags::CGEventFlagCommand;
        let characters: Vec<char> = text.chars().collect();
        // One event carries at most 20 UTF-16 units. Eight characters stay under that.
        for group in characters.chunks(8) {
            // SAFETY: 0 is the combined session state, and the call has no other requirements.
            wait_until_released(|| Ok(unsafe { CGEventSourceFlagsState(0) } & held.bits() != 0))?;
            let group: String = group.iter().collect();
            for down in [true, false] {
                let event = CGEvent::new_keyboard_event(source.clone(), 0, down).map_err(|_| anyhow!("macOS refused a key event"))?;
                event.set_flags(CGEventFlags::CGEventFlagNull);
                event.set_string(&group);
                event.post(CGEventTapLocation::HID);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;
    use x11rb::NONE;

    const CAPS_LOCK: u32 = 0xffe5;
    /// Time for apps to read a changed keyboard map.
    const SETTLE: Duration = Duration::from_millis(60);

    /// X11 has no "type this character" call. Characters are put on keys the user's keyboard does
    /// not have, those keys are pressed, and they are emptied again at the end.
    struct SpareKeys {
        x: RustConnection,
        codes: Vec<u8>,
        width: u8,
        /// Set while Caps Lock is switched off for us. It would turn everything into capitals.
        caps_lock: Option<u8>,
    }

    impl SpareKeys {
        fn open() -> Result<Self> {
            let (x, _) = x11rb::connect(None).map_err(|e| anyhow!("X11 is not available: {e}"))?;
            x.xtest_get_version(2, 2)?.reply().map_err(|_| anyhow!("This X11 server does not allow simulated typing"))?;
            let (low, high) = (x.setup().min_keycode, x.setup().max_keycode);
            let map = x.get_keyboard_mapping(low, high - low + 1)?.reply()?;
            let width = map.keysyms_per_keycode;
            let codes: Vec<u8> = map.keysyms.chunks(width as usize).enumerate()
                .filter(|(_, symbols)| symbols.iter().all(|&s| s == 0))
                .map(|(i, _)| low + i as u8)
                .collect();
            if codes.is_empty() {
                return Err(anyhow!("The keyboard layout has no spare keys. Copy the text from Settings > Dictation."));
            }
            let caps_lock = map.keysyms.chunks(width as usize).position(|symbols| symbols.contains(&CAPS_LOCK)).map(|i| low + i as u8);
            let mut keys = Self { x, codes, width, caps_lock: None };
            if let (Some(code), true) = (caps_lock, keys.state()?.contains(KeyButMask::LOCK)) {
                keys.tap(code)?;
                keys.caps_lock = Some(code);
            }
            Ok(keys)
        }

        fn assign(&self, characters: &[char]) -> Result<()> {
            for (&code, &c) in self.codes.iter().zip(characters) {
                // The same symbol at every level, so Shift and layout do not matter.
                self.x.change_keyboard_mapping(1, code, self.width, &vec![keysym(c); self.width as usize])?;
            }
            self.x.sync()?;
            std::thread::sleep(SETTLE);
            Ok(())
        }

        fn state(&self) -> Result<KeyButMask> {
            let root = self.x.setup().roots[0].root;
            Ok(self.x.query_pointer(root)?.reply()?.mask)
        }

        fn tap(&self, code: u8) -> Result<()> {
            self.x.xtest_fake_input(KEY_PRESS_EVENT, code, 0, NONE, 0, 0, 0)?;
            self.x.xtest_fake_input(KEY_RELEASE_EVENT, code, 0, NONE, 0, 0, 0)?;
            self.x.sync()?;
            Ok(())
        }
    }

    impl Drop for SpareKeys {
        fn drop(&mut self) {
            // Let apps read the last keys before their meaning goes away.
            std::thread::sleep(SETTLE * 3);
            for &code in &self.codes {
                let _ = self.x.change_keyboard_mapping(1, code, self.width, &vec![0; self.width as usize]);
            }
            if let Some(code) = self.caps_lock {
                let _ = self.tap(code);
            }
            let _ = self.x.sync();
        }
    }

    fn keysym(c: char) -> u32 {
        match c as u32 {
            0x0a => 0xff0d, // Return
            0x09 => 0xff09, // Tab
            c @ (0x20..=0x7e | 0xa0..=0xff) => c,
            c => 0x0100_0000 | c,
        }
    }

    pub fn type_text(text: &str) -> Result<()> {
        if wayland() {
            return crate::dictation::wayland::type_text(text);
        }
        let keys = SpareKeys::open()?;
        let held = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
        let mut assigned: Vec<char> = Vec::new();
        let characters: Vec<char> = text.chars().collect();
        for (i, &c) in characters.iter().enumerate() {
            if !assigned.contains(&c) {
                // Load as many upcoming characters as there are spare keys, so the map changes rarely.
                if i > 0 {
                    std::thread::sleep(SETTLE * 3);
                }
                assigned.clear();
                for &next in &characters[i..] {
                    if !assigned.contains(&next) {
                        if assigned.len() == keys.codes.len() {
                            break;
                        }
                        assigned.push(next);
                    }
                }
                keys.assign(&assigned)?;
            }
            wait_until_released(|| Ok(keys.state()?.intersects(held)))?;
            let code = keys.codes[assigned.iter().position(|a| *a == c).unwrap_or_default()];
            keys.tap(code)?;
            std::thread::sleep(Duration::from_millis(4));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    pub const SAMPLE: &str = "Hello, World! Email a.b@example.com: $12,000 (50%) – \"café\" ñ 漢字 😀 ";

    /// Opens a real text box, types into it, and returns what it holds.
    #[cfg(windows)]
    pub fn type_into_text_box(text: &str) -> String {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
        // SAFETY: plain window calls with valid, live strings, all on the thread that owns the window.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOPMOST, wide("EDIT").as_ptr(), wide("").as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE | ES_MULTILINE as u32, 100, 100, 600, 300,
                std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null(),
            );
            assert!(!window.is_null());
            SetForegroundWindow(window);
            SetFocus(window);
            assert_eq!(GetForegroundWindow(), window, "the test window needs focus");
            let text = text.to_string();
            let typist = std::thread::spawn(move || super::type_text(&text).unwrap());
            let mut quiet = std::time::Instant::now();
            while !typist.is_finished() || quiet.elapsed().as_millis() < 500 {
                let mut message = std::mem::zeroed();
                while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                    quiet = std::time::Instant::now();
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            typist.join().unwrap();
            let mut buffer = vec![0u16; 8192];
            let length = GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32);
            DestroyWindow(window);
            String::from_utf16(&buffer[..length as usize]).unwrap()
        }
    }

    /// `scripts/text-box.sh` opens a text box, waits for the file `typed`, and returns the contents.
    #[cfg(not(windows))]
    pub fn type_into_text_box(text: &str) -> String {
        let folder = tempfile::tempdir().unwrap();
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/text-box.sh");
        let mut child = std::process::Command::new("bash").arg(script).arg(folder.path()).spawn().unwrap();
        let wait = |name: &str| {
            let limit = std::time::Instant::now() + std::time::Duration::from_secs(180);
            while !folder.path().join(name).exists() {
                assert!(std::time::Instant::now() < limit, "the text box did not report {name}");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        };
        wait("ready");
        super::type_text(text).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        std::fs::write(folder.path().join("typed"), "").unwrap();
        assert!(child.wait().unwrap().success());
        std::fs::read_to_string(folder.path().join("result")).unwrap()
    }

    /// Needs a desktop session, so it runs from the scripts folder.
    #[test]
    #[ignore]
    fn typing_reaches_a_real_text_box_unchanged() {
        let text = SAMPLE.to_string() + &"The quick brown fox. ".repeat(40);
        assert_eq!(type_into_text_box(&text), text);
    }
}
