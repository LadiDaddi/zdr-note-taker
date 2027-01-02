//! Typing on Wayland desktops that offer a virtual keyboard, such as Hyprland (Omarchy) and Sway.
//! GNOME and KDE do not offer one. Wayland does not let an app watch for its own key, so the
//! desktop runs `start`, `stop` or `toggle`: see `packaging/arch`.

use anyhow::{anyhow, Result};
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::time::Duration;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_keyboard::KeymapFormat, wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 as Manager, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1 as Keyboard,
};

struct Nothing;
delegate_noop!(Nothing: ignore wl_seat::WlSeat);
delegate_noop!(Nothing: ignore Manager);
delegate_noop!(Nothing: ignore Keyboard);
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nothing {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

/// XKB numbers keys 8 higher than Wayland does.
const OFFSET: usize = 8;
const KEYS: usize = 200;

fn open() -> Result<(EventQueue<Nothing>, Keyboard)> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Nothing>(&connection)?;
    let handle = queue.handle();
    let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=1, ())?;
    let manager: Manager = globals.bind(&handle, 1..=1, ())?;
    let keyboard = manager.create_virtual_keyboard(&seat, &handle, ());
    Ok((queue, keyboard))
}

pub fn can_type() -> bool {
    open().map(|(_, keyboard)| keyboard.destroy()).is_ok()
}

fn keymap(characters: &[char]) -> String {
    let (mut codes, mut symbols) = (String::new(), String::new());
    for (i, &c) in characters.iter().enumerate() {
        let symbol = match c {
            '\n' => "Return".to_string(),
            '\t' => "Tab".to_string(),
            c => format!("U{:04X}", c as u32),
        };
        codes += &format!("<K{i}> = {};\n", i + 1 + OFFSET);
        symbols += &format!("key <K{i}> {{ [ {symbol} ] }};\n");
    }
    format!(
        "xkb_keymap {{\nxkb_keycodes \"z\" {{\nminimum = {OFFSET};\nmaximum = 255;\n{codes}}};\n\
         xkb_types \"z\" {{ include \"complete\" }};\nxkb_compatibility \"z\" {{ include \"complete\" }};\n\
         xkb_symbols \"z\" {{\n{symbols}}};\n}};\n"
    )
}

/// The keymap holds the letters used, so it stays in memory and never becomes a file on disk.
fn in_memory(text: &str) -> Result<OwnedFd> {
    let mut file = std::fs::File::from(rustix::fs::memfd_create("keymap", rustix::fs::MemfdFlags::CLOEXEC)?);
    file.write_all(text.as_bytes())?;
    file.write_all(&[0])?;
    Ok(file.into())
}

pub fn type_text(text: &str) -> Result<()> {
    let (mut queue, keyboard) = open().map_err(|e| anyhow!("This desktop does not allow typing: {e}"))?;
    let mut rest: Vec<char> = text.chars().collect();
    let mut time = 0;
    while !rest.is_empty() {
        // As much text as fits on one set of keys.
        let mut characters: Vec<char> = Vec::new();
        let mut length = rest.len();
        for (i, c) in rest.iter().enumerate() {
            if !characters.contains(c) {
                if characters.len() == KEYS {
                    length = i;
                    break;
                }
                characters.push(*c);
            }
        }
        let map = keymap(&characters);
        keyboard.keymap(KeymapFormat::XkbV1 as u32, in_memory(&map)?.as_fd(), map.len() as u32 + 1);
        keyboard.modifiers(0, 0, 0, 0);
        queue.roundtrip(&mut Nothing)?;
        // Time for the app to read the new keys.
        std::thread::sleep(Duration::from_millis(80));
        for c in rest.drain(..length) {
            let code = characters.iter().position(|k| *k == c).unwrap_or_default() as u32 + 1;
            for state in [1, 0] {
                keyboard.key(time, code, state);
                time += 1;
            }
            queue.roundtrip(&mut Nothing)?;
            std::thread::sleep(Duration::from_millis(4));
        }
        // Time for the app to read the last keys before their meaning changes.
        std::thread::sleep(Duration::from_millis(150));
    }
    keyboard.destroy();
    queue.roundtrip(&mut Nothing)?;
    Ok(())
}
