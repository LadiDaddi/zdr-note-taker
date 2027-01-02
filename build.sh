#!/usr/bin/env bash
# Builds the macOS or Linux installer. README.md lists what to install first.
set -euo pipefail
cd "$(dirname "$0")"
for tool in cargo node pnpm; do
    command -v "$tool" >/dev/null || { echo "'$tool' was not found. See README.md."; exit 1; }
done
case "$(uname -sm)" in
    'Darwin arm64') bundles=app,dmg; export CI=true ;; # CI=true: build the disk image without opening Finder
    'Linux x86_64') bundles=deb,rpm ;;
    *) echo "No installer for $(uname -sm). Apple Silicon Macs and 64-bit Intel/AMD Linux only."; exit 1 ;;
esac
export NEXT_TELEMETRY_DISABLED=1
cd frontend
pnpm install --frozen-lockfile
pnpm tauri build --bundles "$bundles" -- --locked
cd ..
find target/release/bundle -maxdepth 2 \( -name '*.dmg' -o -name '*.deb' -o -name '*.rpm' \) -print -exec shasum -a 256 {} \;
