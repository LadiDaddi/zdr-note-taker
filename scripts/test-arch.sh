#!/usr/bin/env bash
# Runs inside an Arch Linux container. Makes the Arch package from the .deb, installs it, then
# dictates a recording on a Wayland desktop (Sway) through Omarchy's own dictation commands.
# Sway stands in for Hyprland, which needs a graphics card. Models come from /models, output goes to /out.
set -euo pipefail
omarchy=470ba00c2fc246eaa5903863d9a81c48225687e1 # v4.6.3
if [ "$(id -u)" = 0 ]; then
    pacman -Syu --noconfirm --needed sway wtype foot gtk3 python-gobject pulseaudio dbus ttf-dejavu dunst grim
    setcap -r /usr/bin/sway # A container may not raise its priority.
    useradd -m tester
    install -d -o tester /build /run/user/1234
    cp /repo/packaging/arch/* /build; cp /repo/target/release/bundle/deb/*.deb /build/app.deb; chown -R tester /build
    version=$(grep -m1 '"version"' /repo/frontend/package.json | cut -d'"' -f4)
    # Dependencies are checked by the real install below.
    su tester -c "cd /build && APP_VERSION=$version makepkg --nodeps --noconfirm"
    pacman -U --noconfirm /build/*.pkg.tar.zst
    ldd /usr/bin/zdr-note-taker | grep 'not found' && { echo 'FAILED: missing libraries'; exit 1; }
    pacman -Ql zdr-note-taker
    "$(pacman -Qlq zdr-note-taker | grep '/llama/llama-server$')" --version
    test -s /usr/share/licenses/zdr-note-taker/THIRD-PARTY-NOTICES.txt
    for name in omarchy-dictation omarchy-dictation-use omarchy-default-dictation omarchy-cmd-missing omarchy-cmd-present; do
        curl -fsSLo "/usr/local/bin/$name" "https://raw.githubusercontent.com/omacom/omarchy/$omarchy/bin/$name"
        chmod +x "/usr/local/bin/$name"
    done
    printf '#!/bin/sh\nexit 0\n' > /usr/local/bin/omarchy-restart-hyprctl; chmod +x /usr/local/bin/omarchy-restart-hyprctl
    install -d -o tester /out/screenshots
    su tester -c "XDG_RUNTIME_DIR=/run/user/1234 dbus-run-session -- bash /repo/scripts/test-arch.sh"
    cp /build/*.pkg.tar.zst /out/
    exit
fi

fail() { echo "FAILED: $1"; exit 1; }
folder=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"
data=$HOME/.local/share/com.local.zdr-note-taker
mkdir -p "$data/models/parakeet"; cp -r /models/parakeet/parakeet-tdt-0.6b-v3-int8 "$data/models/parakeet/"
unset DISPLAY
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
echo 'output * resolution 1280x800' > "$folder/sway"
sway -c "$folder/sway" > "$folder/sway.log" 2>&1 &
sleep 3
ls "$XDG_RUNTIME_DIR"/wayland-? > /dev/null || { cat "$folder/sway.log"; fail 'Sway did not start'; }
WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-? | head -1)"); export WAYLAND_DISPLAY
wtype -s 3600000 & # A keyboard that stays plugged in.
dunst > /dev/null 2>&1 &
pulseaudio --start --exit-idle-time=-1; sleep 2
pactl load-module module-null-sink sink_name=pretend_mic > /dev/null
pactl load-module module-remap-source master=pretend_mic.monitor source_name=mic > /dev/null
pactl set-default-source mic

omarchy-install-dictation-zdr-note-taker
[ "$(omarchy-default-dictation)" = zdr-note-taker ] || fail 'Omarchy did not select the app'
omarchy-dictation stop || fail 'stop must succeed when the app is closed'
omarchy-dictation start && fail 'start must report that the app is closed'

zdr-note-taker > "$folder/app.log" 2>&1 & pid=$!
trap 'cat "$folder/app.log" "$data"/logs/* 2>/dev/null | tail -n 60 || true; kill $(jobs -p) 2>/dev/null || true' EXIT
sleep 30
grim /out/screenshots/arch-app.png || true
dictate() { # first command, last command
    omarchy-dictation "$1" || fail "$1"
    sleep 4; dunstctl count displayed; dunstctl is-paused; grim "/out/screenshots/arch-$1.png" || true
    timeout 7 paplay -d pretend_mic /models/two-voices.wav || true
    omarchy-dictation "$2" || fail "$2"
    sleep "${WAIT:-20}"
}
bash /repo/scripts/text-box.sh "$folder" & box=$!
until [ -e "$folder/ready" ]; do sleep 0.2; done
dictate start stop
touch "$folder/typed"; wait $box
echo "Typed into a window: $(cat "$folder/result")"
grep -qi budget "$folder/result" || fail 'the dictated words did not arrive in a window'
grep -qi 'good morning' "$folder/result" || fail 'the first words are missing'

foot sh -c "stty -icanon; cat > '$folder/terminal'" & sleep 3
dictate toggle toggle
echo "Typed into a terminal: $(cat "$folder/terminal")"
grep -qi budget "$folder/terminal" || fail 'the dictated words did not arrive in a terminal'
kill -0 $pid || fail 'the app closed by itself'
echo 'Works on Arch Linux under Wayland through the Omarchy commands.'
