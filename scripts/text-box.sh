#!/usr/bin/env bash
# Used by the typing tests on macOS and Linux. Opens a real text box in another program, writes
# "ready" to the folder in $1, waits for "typed", then writes the text box's contents to "result".
set -euo pipefail
folder=$1
if [ "$(uname)" = Darwin ]; then
    # A small app of its own: controlling TextEdit would need a permission prompt answered.
    contents="$folder/Text box.app/Contents"; mkdir -p "$contents/MacOS"
    cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Text box</string>
<key>CFBundleIdentifier</key><string>com.local.zdr-note-taker.textbox</string>
<key>CFBundleExecutable</key><string>textbox</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
    cat > "$folder/textbox.swift" <<'SWIFT'
import AppKit
let folder = CommandLine.arguments[1]
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let window = NSWindow(contentRect: NSRect(x: 100, y: 300, width: 600, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
let view = NSTextView(frame: window.contentView!.bounds)
view.isRichText = false
view.isAutomaticQuoteSubstitutionEnabled = false
view.isAutomaticDashSubstitutionEnabled = false
view.isAutomaticTextReplacementEnabled = false
view.isAutomaticSpellingCorrectionEnabled = false
view.isAutomaticTextCompletionEnabled = false
window.contentView!.addSubview(view)
window.title = "Text box"
window.makeKeyAndOrderFront(nil)
window.makeFirstResponder(view)
var ready = false
Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { _ in
    if !ready {
        if app.isActive && window.isKeyWindow { ready = true; FileManager.default.createFile(atPath: folder + "/ready", contents: nil) }
        else { app.activate(ignoringOtherApps: true); window.makeKeyAndOrderFront(nil) }
    } else if FileManager.default.fileExists(atPath: folder + "/typed") {
        try! view.string.write(toFile: folder + "/result", atomically: true, encoding: .utf8)
        exit(0)
    }
}
app.run()
SWIFT
    swiftc -o "$contents/MacOS/textbox" "$folder/textbox.swift"
    open -W -n "$folder/Text box.app" --args "$folder"
else
    python3 - "$folder" <<'PY'
import os, sys, gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, GLib
folder = sys.argv[1]
window = Gtk.Window(title='Text box'); view = Gtk.TextView(); window.add(view)
window.set_default_size(600, 300); window.show_all(); window.present(); view.grab_focus()
def ready(*_):
    if window.is_active(): open(folder + '/ready', 'w').close(); return False
    window.present_with_time(0); return True
def done():
    if not os.path.exists(folder + '/typed'): return True
    b = view.get_buffer()
    open(folder + '/result', 'w').write(b.get_text(b.get_start_iter(), b.get_end_iter(), True)); Gtk.main_quit(); return False
GLib.timeout_add(500, ready); GLib.timeout_add(100, done); Gtk.main()
PY
fi
