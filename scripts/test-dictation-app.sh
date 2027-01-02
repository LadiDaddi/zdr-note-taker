#!/usr/bin/env bash
# Starts the installed app and checks what unit tests cannot: the key works, the indicator
# appears, and it never takes focus from the user's app. $1 is the program, $2 a folder for screenshots.
# Linux: also dictates a recording through a pretend microphone and reads the text that was typed.
# macOS: only checks the key, the indicator and focus.
set -euo pipefail
app=$1; shots=$2; mkdir -p "$shots"
repo=$(cd "$(dirname "$0")/.." && pwd)
models=${E2E_MODELS:-${TMPDIR:-/tmp}/zan-models}
folder=$(mktemp -d)
fail() { echo "FAILED: $1"; exit 1; }

# An older version kept its settings and notes under other names. The first start has to move them.
documents=$(xdg-user-dir DOCUMENTS 2>/dev/null || echo "$HOME/Documents")
old_files() { # $1 is the folder that holds the settings folders.
    mkdir -p "$1/com.local.zeroaudionotes" "$documents/ZDR Note Taker/Project"
    python3 "$repo/scripts/old-database.py" "$1/com.local.zeroaudionotes/meeting_minutes.sqlite"
    echo kept > "$1/com.local.zeroaudionotes/upgrade-test"; echo kept > "$documents/ZDR Note Taker/Project/upgrade-test.md"
}
moved() {
    [ -e "$1/com.local.zdr-note-taker/upgrade-test" ] && [ ! -e "$1/com.local.zeroaudionotes" ] || fail 'the settings of an older version were not moved'
    [ -e "$documents/zdr-note-taker/Project/upgrade-test.md" ] && [ ! -e "$documents/ZDR Note Taker" ] || fail 'the notes of an older version were not moved'
    [ -s "$1/com.local.zdr-note-taker/meeting_minutes.sqlite" ] || fail 'the database of an older version is missing'
    ! grep -rqa -e 'purple walrus' -e 'SQLite format 3' "$1/com.local.zdr-note-taker" --include='meeting_minutes*' || fail 'the database of an older version is not encrypted'
    ! grep -qa 'The database stays closed' "$1/com.local.zdr-note-taker"/logs/* || fail 'the encrypted database did not open'
    echo 'Settings and notes of an older version were moved, and its database is encrypted.'
}

if [ "$(uname)" = Linux ]; then
    share=${XDG_DATA_HOME:-$HOME/.local/share}; data=$share/com.local.zdr-note-taker
    [ -e "$data" ] && fail "$data exists already"
    old_files "$share"; old=$share/com.local.zeroaudionotes
    mkdir -p "$old/models/parakeet"
    cp -r "$models/parakeet/parakeet-tdt-0.6b-v3-int8" "$old/models/parakeet/"
    pactl load-module module-null-sink sink_name=pretend_mic >/dev/null
    pactl load-module module-remap-source master=pretend_mic.monitor source_name=mic >/dev/null
    pactl set-default-source mic
    "$app" > "$folder/app.log" 2>&1 & pid=$!
    trap 'kill $pid 2>/dev/null || true; cat "$folder/app.log" "$data"/logs/* 2>/dev/null | tail -60' EXIT
    sleep "${SETTLE:-25}"
    moved "$share"
    pill() { xwininfo -name 'ZDR Note Taker dictation' 2>/dev/null || true; }
    visible() { pill | grep -q IsViewable; }
    appears() { for _ in $(seq 50); do visible && return; sleep 0.1; done; return 1; } # It waits for sound.
    visible && fail 'the indicator is visible before the key is pressed'
    bash "$repo/scripts/text-box.sh" "$folder" & box=$!
    until [ -e "$folder/ready" ]; do sleep 0.2; done
    before=$(xdotool getwindowfocus)
    tap() { xdotool keydown Alt_R; sleep 0.08; xdotool keyup Alt_R; }
    tap
    for _ in 1 2 3 4 5; do sleep 0.2; visible && fail 'one tap started dictation'; done
    tap; sleep 0.1; tap
    appears || fail 'a double tap did not start dictation'
    xdotool key Escape; sleep 1.5
    visible && fail 'Esc did not cancel'
    xdotool keydown Alt_R
    appears || fail 'holding the key did not bring up the indicator'
    import -window root "$shots/listening.png" || true
    pill | grep -E 'Width|Height|Absolute'
    timeout 7 paplay -d pretend_mic "$models/two-voices.wav" || true
    xdotool keyup Alt_R
    [ "$(xdotool getwindowfocus)" = "$before" ] || fail 'the indicator took focus from the user app'
    for _ in $(seq "${WAIT:-60}"); do sleep 1; visible || break; done
    sleep 1; import -window root "$shots/typed.png" || true
    touch "$folder/typed"; wait $box
    echo "Typed: $(cat "$folder/result")"
    grep -qi budget "$folder/result" || fail 'the dictated words did not arrive'
    kill -0 $pid || fail 'the app closed by itself'
else
    windows() { swift - <<'SWIFT'
import CoreGraphics; import AppKit
for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] {
    if (w["kCGWindowOwnerName"] as? String) == "ZDR Note Taker" { print("window", (w["kCGWindowBounds"] as! [String: Any])["Height"]!, w["kCGWindowLayer"]!) }
}
print("front", NSWorkspace.shared.frontmostApplication?.localizedName ?? "none")
SWIFT
    }
    old_files "$HOME/Library/Application Support"
    "$app/Contents/MacOS/zdr-note-taker" > "$folder/app.log" 2>&1 & pid=$!
    logs="$HOME/Library/Application Support/com.local.zdr-note-taker/logs"
    trap 'kill $pid 2>/dev/null || true; cat "$folder/app.log" "$logs"/* 2>/dev/null | tail -80' EXIT
    sleep 25
    screencapture -x "$shots/started.png" || true
    moved "$HOME/Library/Application Support"
    bash "$repo/scripts/text-box.sh" "$folder" & box=$!
    until [ -e "$folder/ready" ]; do sleep 0.2; done
    windows | tee "$folder/before"
    grep -q '^window 44 ' "$folder/before" && fail 'the indicator is visible before the key is pressed'
    swift - <<'SWIFT' &
import CoreGraphics; import ApplicationServices; import Foundation
print("may press keys:", AXIsProcessTrusted())
func key(_ down: Bool) { // right Command
    let event = CGEvent(keyboardEventSource: CGEventSource(stateID: .hidSystemState), virtualKey: 54, keyDown: down)!
    event.type = .flagsChanged
    event.flags = down ? CGEventFlags(rawValue: CGEventFlags.maskCommand.rawValue | 0x10) : []
    event.post(tap: .cghidEventTap)
}
key(true); sleep(8); key(false)
SWIFT
    key=$!
    for _ in $(seq 20); do
        windows > "$folder/after"
        grep -q '^window 44 ' "$folder/after" && break
        sleep 0.2
    done
    cat "$folder/after"
    screencapture -x "$shots/shortcut.png" || true
    wait $key; touch "$folder/typed"; wait $box
    grep -q '^window 44 ' "$folder/after" || fail 'the key did not bring up the indicator'
    grep -q '^front Text box' "$folder/after" || fail 'the indicator took focus from the user app'
    kill -0 $pid || fail 'the app closed by itself'
fi
echo 'The dictation key works, indicator appears, focus stays in the user app.'
