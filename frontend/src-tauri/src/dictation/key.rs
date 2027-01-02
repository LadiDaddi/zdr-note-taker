//! Watches the one dictation key: right Alt, or right Command on a Mac.
//!
//! The system's shortcut service cannot use a modifier key on its own, so this asks the system
//! about 100 times a second whether that key is down. While it is down, it also checks whether
//! any other key is pressed, because then the user means something like Alt + F4 or AltGr + E.
//! Nothing about other keys is kept, logged or passed on beyond that yes or no.

use super::{send, Key};
use anyhow::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub static ON: AtomicBool = AtomicBool::new(false);

/// Runs until the app closes.
pub fn watch() -> Result<()> {
    let mut keyboard = platform::Keyboard::open()?;
    std::thread::Builder::new().name("dictation-key".into()).spawn(move || {
        let (mut was_down, mut reported) = (false, false);
        loop {
            if !ON.load(Ordering::Relaxed) {
                was_down = false;
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            std::thread::sleep(Duration::from_millis(10));
            let down = match keyboard.is_down() {
                Ok(down) => down,
                Err(e) => {
                    log::error!("The dictation key can no longer be read: {e}");
                    super::set_problem(Some("The dictation key stopped working. Restart the app.".into()));
                    send(Key::Cancel);
                    return;
                }
            };
            if down && !was_down {
                keyboard.pressed();
                reported = false;
                send(Key::Down(Instant::now()));
            } else if !down && was_down {
                send(Key::Up(Instant::now()));
            } else if down && !reported && keyboard.other_key() {
                reported = true;
                send(Key::Other);
            }
            was_down = down;
        }
    })?;
    Ok(())
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    /// A key code no keyboard has.
    const UNUSED: u16 = 0xE8;

    pub struct Keyboard {
        already_down: Vec<i32>,
    }

    fn is_down(key: i32) -> bool {
        // SAFETY: takes any key code and has no other requirements.
        unsafe { GetAsyncKeyState(key) < 0 }
    }

    fn others() -> Vec<i32> {
        // Below 8 are mouse buttons. AltGr is reported as left Ctrl plus right Alt.
        let ours = [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU, VK_PACKET, UNUSED];
        (8..0xFF).filter(|&k| !ours.contains(&(k as u16)) && is_down(k)).collect()
    }

    impl Keyboard {
        pub fn open() -> Result<Self> {
            Ok(Self { already_down: Vec::new() })
        }

        pub fn is_down(&mut self) -> Result<bool> {
            Ok(is_down(VK_RMENU as i32))
        }

        /// Alt pressed and released alone moves the user's cursor to the menu bar. An unused key
        /// in between prevents that.
        pub fn pressed(&mut self) {
            self.already_down = others();
            let key = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: UNUSED, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
            };
            let inputs = [key(0), key(KEYEVENTF_KEYUP)];
            // SAFETY: `inputs` is a valid array of two INPUT values for the whole call.
            unsafe { SendInput(2, inputs.as_ptr(), size_of::<INPUT>() as i32) };
        }

        pub fn other_key(&mut self) -> bool {
            others().iter().any(|k| !self.already_down.contains(k))
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
    }

    const SESSION: i32 = 0;
    /// NX_DEVICERCMDKEYMASK. Asking for the key by its code fails: macOS reports both Command keys as the left one.
    const RIGHT_COMMAND: u64 = 0x10;
    const LEFT_MOUSE_DOWN: u32 = 1;
    const KEY_DOWN: u32 = 10;

    pub struct Keyboard {
        count: u32,
    }

    /// How many keys and clicks there have been. macOS does not say which.
    fn count() -> u32 {
        // SAFETY: both calls take plain numbers and have no other requirements.
        unsafe { CGEventSourceCounterForEventType(SESSION, KEY_DOWN).wrapping_add(CGEventSourceCounterForEventType(SESSION, LEFT_MOUSE_DOWN)) }
    }

    impl Keyboard {
        pub fn open() -> Result<Self> {
            Ok(Self { count: 0 })
        }

        pub fn is_down(&mut self) -> Result<bool> {
            // SAFETY: takes a plain number and has no other requirements.
            Ok(unsafe { CGEventSourceFlagsState(SESSION) } & RIGHT_COMMAND != 0)
        }

        pub fn pressed(&mut self) {
            self.count = count();
        }

        pub fn other_key(&mut self) -> bool {
            count() != self.count
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use anyhow::anyhow;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;
    use x11rb::NONE;

    /// Right Alt, or AltGr on layouts that have it.
    const RIGHT_ALT: [u32; 2] = [0xffea, 0xfe03];
    const LEFT_CONTROL: u32 = 0xffe3;

    pub struct Keyboard {
        x: RustConnection,
        ours: Vec<u8>,
        control: Option<u8>,
        now: [u8; 32],
        already_down: [u8; 32],
    }

    impl Keyboard {
        pub fn open() -> Result<Self> {
            let (x, _) = x11rb::connect(None)?;
            let (low, high) = (x.setup().min_keycode, x.setup().max_keycode);
            let map = x.get_keyboard_mapping(low, high - low + 1)?.reply()?;
            let codes = |wanted: &[u32]| -> Vec<u8> {
                map.keysyms.chunks(map.keysyms_per_keycode as usize).enumerate()
                    .filter(|(_, symbols)| symbols.iter().any(|s| wanted.contains(s)))
                    .map(|(i, _)| low + i as u8)
                    .collect()
            };
            let ours = codes(&RIGHT_ALT);
            if ours.is_empty() {
                return Err(anyhow!("This keyboard layout has no right Alt key"));
            }
            let control = codes(&[LEFT_CONTROL]).first().copied();
            Ok(Self { x, ours, control, now: [0; 32], already_down: [0; 32] })
        }

        pub fn is_down(&mut self) -> Result<bool> {
            let mut keys = self.x.query_keymap()?.reply()?.keys;
            let mut down = false;
            for &code in &self.ours {
                let (byte, bit) = (code as usize / 8, 1 << (code % 8));
                down |= keys[byte] & bit != 0;
                keys[byte] &= !bit;
            }
            self.now = keys;
            Ok(down)
        }

        /// Some apps open their menu when Alt is pressed and released alone. A tap of Ctrl in
        /// between prevents that.
        pub fn pressed(&mut self) {
            self.already_down = self.now;
            if let Some(code) = self.control {
                for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
                    let _ = self.x.xtest_fake_input(kind, code, 0, NONE, 0, 0, 0);
                }
                let _ = self.x.flush();
            }
        }

        pub fn other_key(&mut self) -> bool {
            self.now.iter().zip(&self.already_down).any(|(now, before)| now & !before != 0)
        }
    }
}
