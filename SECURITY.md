# Security

What the app can do, what it cannot promise, and how to check it. It has had no independent security audit or penetration test. Get written approval before you install it on a work computer.

To report a problem, use Security > Report a vulnerability on this repository. Do not post real transcripts or recordings.

## Supported versions

Only the latest release gets fixes. Older ones do not. One person maintains this in spare time, with no guaranteed response time and no support contract. Fixes are announced on the releases page. To be told, choose Watch > Custom > Releases on this repository.

## What it does with your data

Microphone and system audio > memory > speech model > speaker model > personal-information check (meetings only) > screen and encrypted database, and Markdown files if you turn them on.

- Audio stays in memory. No code path writes it to disk.
- If the personal-information check is on and cannot run, recording does not start. If it fails later, that text is dropped.
- A question about a meeting sends that transcript to a model on your computer. Questions and answers are not saved or logged.
- Suggested and confirmed items, project names, names you type for speakers, and your latest corrections with the line they were about are saved in the app's database. Typed names are not removed as personal information.
- Draft email hands the recap to your email app as a `mailto:` link. The app sends nothing itself.
- Dictated text is typed into the active app and is not redacted or logged. It is saved, encrypted, only if the user turns on the list of earlier dictations. Scratchpad notes are saved, encrypted, and not redacted.
- While typing, the app asks the system which program is active, and on Windows and X11 its window title, to pick a style. This is not saved or logged.
- Logs hold counts, device names, model names and errors, not transcript text.
- The README lists where each kind of file is kept.

## Encryption

- The database is encrypted with [SQLCipher](https://www.zetetic.net/sqlcipher/) (AES-256) and a random key. It holds transcripts, items, notes, names, scratchpad notes, saved dictations, unsaved text of a recording that was cut off, and the activity log.
- The key is protected by Windows (DPAPI) for your account, or kept in the macOS Keychain or the Linux Secret Service. On Linux without one, it is in a file only your account can read, which protects less.
- This protects a copied database, and your meetings from other standard accounts on the computer. It does not protect against a program running as you, or someone signed in as you.
- The recovery key is the key itself. Anyone with it and a copy of the database can read your meetings. Showing it is logged.
- **Not encrypted:** Markdown notes, exported records, settings, your dictionary and app logs. Settings and logs have no meeting text. Use full-disk encryption for these, and for memory the system writes to disk.
- On upgrade, the old database is overwritten and deleted after the encrypted copy was checked. An SSD, a backup or a cloud service can still have an old copy.

## Network

The app's own code contacts `huggingface.co` and the file servers it redirects to, over HTTPS, to download models. It asks `api.github.com` for the newest version number only when you click Check for updates. While you ask questions about a meeting, and for as long as the app stays open afterwards, a bundled `llama-server` listens on `127.0.0.1`, on a random port. Other computers cannot reach it. It requires a random key that changes each time it starts, has its web page turned off, runs in offline mode and keeps no log. It is closed when the app exits, or when a recording or import starts. If the app crashes, the system or a small watcher ends it. Nothing else in the app listens. The system's web view (WebView2, WebKit) is separate software with its own behavior, which has not been measured.

## Permissions

| System | What | Why |
|---|---|---|
| All | Microphone | Meetings and dictation |
| Windows, macOS, Linux (X11) | Watching one key: right Alt, or right Command on a Mac. Also Esc while listening hands-free. | Dictation. About 100 times a second, the app asks the system whether that key is down. While it is down, the app also checks whether any other key is pressed, because that cancels. It does not record which keys you press. Turning dictation off stops this. |
| Windows, macOS, Linux (X11) | The shortcut Ctrl+Alt+I, only while recording | Marks a moment as important |
| Linux (Wayland) | Start and stop commands from the desktop | Dictation. The app sees no keys. Any program running as you can send these commands. |
| All | Simulated key presses | Types dictated text. Security software may flag this. |
| Windows | Administrator rights, for the installer only | Installs to Program Files, so standard accounts cannot change the app |
| macOS | Accessibility | Needed to type for you. macOS grants it broadly: an app with it can control the computer. |
| macOS | System audio recording | Meetings |

The interface can call only the app's own commands. It has no general file, shell or web access. No service, driver or scheduled task is installed.

## Unsigned builds

The installers have no paid certificate, so Windows and macOS cannot tell you who made them. The macOS app has only an ad hoc signature, and turns off library validation so that it can load Microsoft's speech library. SHA-256 sums prove that a download matches the release page, not that the release is trustworthy. From 0.15.0, each file also has a GitHub attestation, which proves that GitHub's servers built it from a named commit here: `gh attestation verify FILE -R LadiDaddi/zdr-note-taker`. It does not remove the system's warning. You can read the code and build it yourself. The plan for signing is in the [code signing policy](docs/CODE_SIGNING.md).

## Models

Checked before use. On Windows, a checked file is also locked against changes until the app closes.

| File | SHA-256 | Source |
|---|---|---|
| `encoder-model.int8.onnx` | `6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09` | [a copy](https://huggingface.co/buckets/zackriya/parakeet-tdt-0.6b-v3-onnx-bucket) of a conversion of NVIDIA Parakeet v3 |
| `decoder_joint-model.int8.onnx` | `eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70` | same |
| `nemo128.onnx` | `a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f` | same |
| `vocab.txt` | `d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d` | same |
| `nemotron-3-diarization.onnx` | `c32d6056f1ca52bdd50a74e1e7c66d91e5147bc29f19ffa4c39cbe5452397d15` | [altunenes' conversion](https://huggingface.co/altunenes/parakeet-rs) of NVIDIA Nemotron 3 Diarization |
| `pii-redactor-small.onnx` | `0866ce86f352b1a1149049e87511aa68b1cb87958a3a4fa5ef5f63536d94ffa0` | [Horizon Labs](https://huggingface.co/Horizon-Labs/pii-redactor-small) |
| `pii-redactor-small-tokenizer.json` | `ac6fc8196d1db9ef82e68f6088e8d77d711b8c6f07589cec7d9d59c4adfc9a1e` | same |
| `granite-4.2-3b-Q4_K_M.gguf` | `e0406663965846ae22a403456eb826ccce5f450840491f71952f18a7cb78e7d5` | [IBM](https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF) |

ONNX Runtime 1.28.3 comes from [Microsoft's release](https://github.com/microsoft/onnxruntime/releases/tag/v1.28.3), checked by SHA-256 on every system. llama.cpp b13842 comes from [its release](https://github.com/ggml-org/llama.cpp/releases/tag/b13842), checked the same way when the app is built.

## Build checks

Every build stops if `cargo audit` or `pnpm audit` finds a known vulnerability, or if [OSV.dev](https://osv.dev) lists one for the bundled llama.cpp or ONNX Runtime. Dependencies are locked, build actions are pinned to exact commits, and no secrets are used. Each release includes a software bill of materials per system, with both engines and all models.

Known and accepted: `chrono` ([RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)), `paste` ([RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)) and some Linux interface packages are no longer maintained.

## Known gaps

- Redaction misses things. Health details are found only in common phrasings about a person, such as "She has diabetes". Do not treat notes as de-identified.
- Software running as you can read your notes and use the microphone. The app cannot prevent that.
- No automatic updates, so security fixes do not arrive on their own. An administrator can set an oldest allowed version.
- The installers are not signed by a certificate authority.
- A vulnerability nobody has reported yet is not found by any of these checks.
- A transcript can contain words meant to steer the answer. The model can only produce text, but the text can be wrong.
- Policies, retention and an activity log exist ([for administrators](docs/ADMIN.md)), but no central console and no remote wipe. The activity log is not proof against someone who controls the account.
- A user can lift their own hold unless a policy prevents deletion.
- Accuracy was tested only with computer-generated speech.

## Check it yourself

Record two minutes, then look for new audio files. Nothing should be listed.

```powershell
# Windows
Get-ChildItem "$env:USERPROFILE\zdr-note-taker", "$([Environment]::GetFolderPath('MyDocuments'))\zdr-note-taker", "$env:APPDATA\com.local.zdr-note-taker", $env:TEMP -Recurse -Include *.mp4,*.wav,*.m4a,*.mp3,*.flac,*.pcm -ErrorAction SilentlyContinue | Where-Object LastWriteTime -gt (Get-Date).AddMinutes(-15)
```

```bash
# macOS and Linux
find ~/zdr-note-taker ~/Documents ~/Library/Application\ Support/com.local.zdr-note-taker ~/.local/share/com.local.zdr-note-taker "${TMPDIR:-/tmp}" -mmin -15 \( -name '*.wav' -o -name '*.mp4' -o -name '*.m4a' -o -name '*.mp3' -o -name '*.flac' -o -name '*.pcm' \) 2>/dev/null
```
