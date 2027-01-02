<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.png">
    <img alt="ZDR Note Taker showing a made-up community garden meeting, with speaker labels and a name and phone number removed" src="docs/images/banner-light.png" width="900">
  </picture>
</p>

<h1 align="center">ZDR Note Taker</h1>

<p align="center">
  Private dictation and meeting notes that run on your own computer.<br>
  Free and open source for Windows, macOS and Linux. Audio is never saved.
</p>

## Introduction

ZDR Note Taker types what you say into other apps, transcribes video and audio files, and writes meeting notes. Speech is turned into text on your computer, and questions about a meeting are answered there too. There is no account, subscription or cloud AI. ZDR stands for zero data retention, and here it covers audio: the app does not store it. Dictated text is not stored either, unless you turn that on. Transcripts, notes and details about them are kept on your computer, encrypted, until you delete them or a time limit does.

## Why

Speaking is often quicker than typing, and a meeting is easier to follow when you are not writing it all down. Neither should require sending your voice to someone else's server or keeping a recording of it. The app goes online to download its models once. After that it works offline. It looks for a new version only when you click a button.

## Download

| System | Download |
|---|---|
| Windows 10 or 11, 64-bit | [ZDR-Note-Taker-windows-x64-setup.exe](https://github.com/LadiDaddi/zdr-note-taker/releases/latest/download/ZDR-Note-Taker-windows-x64-setup.exe) |
| macOS 14.2 or later, Apple Silicon | [ZDR-Note-Taker-mac-arm64.dmg](https://github.com/LadiDaddi/zdr-note-taker/releases/latest/download/ZDR-Note-Taker-mac-arm64.dmg) |
| Ubuntu 22.04, Debian 12, Mint 21 or later | [ZDR-Note-Taker-linux-x64.deb](https://github.com/LadiDaddi/zdr-note-taker/releases/latest/download/ZDR-Note-Taker-linux-x64.deb) |
| Fedora and similar | [ZDR-Note-Taker-linux-x64.rpm](https://github.com/LadiDaddi/zdr-note-taker/releases/latest/download/ZDR-Note-Taker-linux-x64.rpm) |
| Omarchy, Arch Linux | [ZDR-Note-Taker-omarchy-arch-x64.pkg.tar.zst](https://github.com/LadiDaddi/zdr-note-taker/releases/latest/download/ZDR-Note-Taker-omarchy-arch-x64.pkg.tar.zst) |

Read this before you install:

- **The installers are unsigned**, so Windows and macOS will warn you. The app was written largely with AI, has had no independent security audit, and does not update itself.
- **The first start downloads about 1.4 GB** of speech models. 8 GB of memory and 4 processor cores or more are advised.
- **Asking questions about a meeting is optional.** It downloads another 2.2 GB the first time and uses about 4.5 to 6 GB of memory while answering, so 16 GB is advised. The first answer about a long meeting can take several minutes, and answers can be wrong. Finding actions and decisions uses the same model.
- **Windows** needs administrator rights and the [Microsoft Visual C++ Redistributable (x64)](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist). **Mac** needs an M1 or newer chip.
- **Dictation does not work on GNOME or KDE under Wayland**, the default on current Ubuntu and Fedora.
- **MKV, WebM, Opus and Dolby (AC-3)** files cannot be transcribed.
- **Meetings are encrypted in the app. Markdown notes are not**, and they can leave your computer if their folder syncs to OneDrive or iCloud. New installs start with Markdown notes off.
- **Save your recovery key** in Settings > Privacy after you install. Without it, meetings cannot be opened after your account is reset or on another computer.
- **Removing personal information misses some items**, including many health details.
- **Tell people when you record them.**

[Install steps, Omarchy setup and upgrading](#installing) are below.

## What it does

- **Dictate anywhere.** Hold right Alt (right Command on a Mac), speak, and let go. The words are typed where your cursor is.
- **Go hands-free.** Double-tap the same key, talk, and tap once to finish.
- **Pick a style.** Formal, casual, very casual or excited, for messages, work chat, email and everything else. It changes capitals and punctuation, not words.
- **Teach it your words.** A dictionary for names, terms and shortcuts to longer text.
- **Find what you dictated.** Off at first. Keep it for today, 7 days or 30 days, to search and copy.
- **Use the scratchpad.** Encrypted notes to type or dictate into, in plain text.
- **Transcribe files.** Get text from an MP4, MOV, M4A, MP3, WAV, FLAC, OGG or AAC file.
- **Take meeting notes.** Capture your microphone and system audio, and save it in the app. If you want, also as one Markdown note per meeting.
- **See who spoke.** Voices are labeled Speaker 1, Speaker 2 and so on.
- **Remove personal information.** Detected names, phone numbers and the like become labels before meeting text is shown or saved.
- **Ask about a meeting.** Open a saved meeting, choose Ask, and type a question such as "What did we decide?" The answer comes from that meeting's transcript, on your computer.
- **Track what came up.** The app suggests actions, decisions, follow-ups, open questions, risks and commitments, with owner, due date and time. You accept or fix each one. Open ones come back at the next meeting with the same people.
- **Add your own.** Type items and notes yourself, during a recording or later.
- **Ask all your meetings.** Answers link to the lines they came from.
- **Sort notes into projects,** with sub-items inside them. Ask a whole project or one part of it, and see everything as a numbered outline.
- **Decide how long to keep meetings.** Set a time limit, put a meeting on hold, or delete everything.
- **Keep no audio.** It is held in memory only and never written to disk.

The dictation key cannot be changed, and there are no AI summaries. Dictation is not rewritten by AI, and the dictionary does not learn from your corrections. There is no phone app or sync. [More on each feature](docs/DETAILS.md).

<p align="center">
  <img alt="The Dictation page with made-up text, grouped by day, with search, copy and delete" src="docs/images/dictation.png" width="820">
</p>

## How it works

1. **Speak.** Hold the key to dictate, start a meeting, or drop in a file.
2. **Transcribe.** Speech models on your computer turn the sound into text.
3. **Use the text.** Dictation is typed into your app. Meetings and files become notes.

## Installing

Get your file from [Download](#download).

<details>
<summary><b>Windows, macOS and Linux</b></summary>

**Windows.** SmartScreen will probably warn, because the installer is not signed. Choose More info, then Run anyway, only if you trust this project.

**macOS.** Open the `.dmg` and drag the app to Applications. macOS will block the first start, because the app is not registered with Apple. Go to System Settings > Privacy & Security and choose [Open Anyway](https://support.apple.com/en-us/102445). Then allow the microphone when asked. Your first dictation asks for Accessibility access, which lets the app type for you. macOS asks again after each new version.

**Linux.** Run `sudo apt install ./ZDR-Note-Taker-linux-x64.deb` or `sudo dnf install ./ZDR-Note-Taker-linux-x64.rpm`. Dictation needs an X11 session: at the login screen, pick a session named "Xorg" or "X11", if your system offers one. Meeting notes and file transcripts work on Wayland too.

</details>

<details>
<summary><b>Omarchy and Arch Linux</b></summary>

1. Install the package: `sudo pacman -U ./ZDR-Note-Taker-omarchy-arch-x64.pkg.tar.zst`
2. Open ZDR Note Taker and let the speech models download.
3. Make it your dictation app: `omarchy default dictation zdr-note-taker`

Then use Omarchy's own keys: hold **right Alt**, or press **Alt + Space** to start and again to finish. The app must be open. To start it with your computer, add `o.launch_on_start("zdr-note-taker")` to `~/.config/hypr/autostart.lua`. To go back, choose another app in Setup > Defaults > Dictation.

This uses the [dictation connection Omarchy documents](https://omarchy.org/manual/text-extraction-dictation/) and does not edit your Hyprland settings. On other Hyprland or Sway desktops, bind your keys to `omarchy-dictation-zdr-note-taker start`, `stop` or `toggle`. Esc does not cancel on Wayland.

</details>

<details>
<summary><b>Upgrading from an older version</b></summary>

Quit the app, then install the new version. The first start of 0.14.0 or later moves your notes and transcripts to `Documents/zdr-note-taker`, and your settings, database and models to a folder with the new internal ID. A notes folder you picked yourself stays where it is. Nothing is overwritten: anything that cannot be moved stays put, and the next start tries again. This is tested with made-up files, not on a computer with real notes.

- **Coming from a version before 0.10.0, which had another name:** open the new version once, check that your meetings are there, then uninstall the old one. On Omarchy, also run `omarchy default dictation zdr-note-taker` again.
- **Mac:** macOS may ask for the microphone, system audio and Accessibility permissions again.
- **From 0.15.0, the database is encrypted** on the first start. The unencrypted one is deleted once the copy was checked. Transcript files from older versions are deleted if the database has all their lines. Files that do not match are listed in Settings > Privacy. Backups and cloud copies of them stay, so delete those yourself.
- **Markdown notes stay on** if you had them. Turn them off or move them in Settings.
- **Going back to an older version** does not work after that: it cannot open the encrypted database.

</details>

<details>
<summary><b>Uninstalling</b></summary>

To remove your meetings and notes too, use Settings > Privacy > Delete everything first.

- **Windows:** Settings > Apps > Installed apps > ZDR Note Taker > Uninstall.
- **macOS:** drag ZDR Note Taker from Applications to the Trash.
- **Linux:** `sudo apt remove zdr-note-taker`, `sudo dnf remove zdr-note-taker` or `sudo pacman -R zdr-note-taker`.

Settings, models, logs and anything you did not delete stay in the folders listed under [Where your data is stored](#more). Delete those folders by hand. On macOS and most Linux systems, the database key also stays in your keychain or key store.

</details>

<details>
<summary><b>Check your download</b></summary>

Compare the file's SHA-256 with `SHA256SUMS.txt` on the [release page](https://github.com/LadiDaddi/zdr-note-taker/releases/latest):

| System | Command |
|---|---|
| Windows PowerShell | `Get-FileHash .\ZDR-Note-Taker-windows-x64-setup.exe` |
| macOS | `shasum -a 256 ZDR-Note-Taker-mac-arm64.dmg` |
| Linux | `sha256sum ZDR-Note-Taker-*` |

For 0.15.0 and later, the [GitHub command-line tool](https://cli.github.com) can also prove that GitHub built the file from this repository: `gh attestation verify FILE -R LadiDaddi/zdr-note-taker`

</details>

## More

<details>
<summary><b>Where your data is stored</b></summary>

"Zero retention" means audio. Dictated text is not kept unless you turn that on. Meeting text and scratchpad notes are kept, on your computer.

| Data | Kept? |
|---|---|
| Meeting audio | No. Held in memory only. No code path writes it to disk. |
| Dictation audio | No |
| Dictated text | Not unless you turn it on. Then encrypted, for 1, 7 or 30 days. Without it, the latest text stays in memory for up to 10 minutes. |
| Scratchpad notes | Yes, encrypted. Until you delete them or your time limit passes. |
| A video or audio file you transcribe | Your original is read where it is. It is not copied, changed or deleted. |
| Transcripts, items, notes and the activity log | Yes, encrypted. Until you delete them or your time limit passes. The activity log stays. |
| Markdown notes, if on | Yes, not encrypted, until you delete the meeting |
| Text of a recording that was cut off | Yes, encrypted, up to 7 days |
| Your dictionary, styles and settings | Yes, not encrypted |
| Logs: device and model details, errors, no transcript text | Rotated, about 10 MB per file |

| Where | Windows | macOS | Linux |
|---|---|---|---|
| Markdown notes, if on | `zdr-note-taker` in your user folder | `~/zdr-note-taker` | `~/zdr-note-taker` |
| Markdown notes from before 0.15.0 | `Documents\zdr-note-taker` | `~/Documents/zdr-note-taker` | `~/Documents/zdr-note-taker` |
| Database, settings, models, logs | `%APPDATA%\com.local.zdr-note-taker` | `~/Library/Application Support/com.local.zdr-note-taker` | `~/.local/share/com.local.zdr-note-taker` |

Limits to know:

- Your system can write memory to disk when it runs low or hibernates. Disk encryption (BitLocker, FileVault, LUKS) protects that while the computer is off.
- The app encrypts its database, not Markdown notes, exported records or settings. Programs running as you can still read what you can.
- If your notes folder syncs to OneDrive or iCloud, your notes leave the computer. Settings warns you about the services it recognizes.
- Deleting a meeting deletes the Markdown files the app wrote for it, with anything you added to them. It cannot reach backups, cloud copies or files you moved elsewhere.
- On Linux without a key store, the key is in a file only your account can read.
- With audio gone, a bad transcript cannot be redone.

The app uses the network to download the models once, from Hugging Face over HTTPS, and to ask GitHub for the newest version when you click Check for updates. To answer questions, it also runs a small server that only your own computer can reach. Telemetry, the updater, cloud AI, Whisper, FFmpeg and GPU code from the original project were removed.

</details>

<details>
<summary><b>FAQ</b></summary>

**What has been tested?** Automated tests with computer-generated speech only. Not tested: real voices or microphones, live meetings, a real Omarchy computer (Sway stood in), Mac permission prompts, full speech-to-typed-text dictation on Windows or Mac, or the `.rpm` on Fedora. See [the test table](docs/DETAILS.md#what-was-tested).

**Does it join my meetings?** No. It captures your microphone and the sound playing on your computer.

**Are recordings saved?** No. If a transcript is wrong, it cannot be redone from audio.

**Does it work offline?** Yes, after the first download of the models.

**Is it safe to use at work?** It has had no independent security audit. The [administrator guide](docs/ADMIN.md) covers deployment, enforced settings, retention and what to assess. Get written approval before you install it on a work computer, and check your employer's recording rules.

**Can I change the dictation key?** No. Keyboards without a right Alt key cannot dictate.

</details>

## Security

[SECURITY.md](SECURITY.md) lists what the app can do, what it cannot promise, and how to check it. [For administrators](docs/ADMIN.md): policies, silent install, retention, logs.

## Code signing policy

Releases are not signed yet. The plan is to ask [SignPath Foundation](https://signpath.org) for free code signing once the project is better known. They have not accepted it. The [code signing policy](docs/CODE_SIGNING.md) says what will be signed, who approves it, and what the app sends over the network.

## Contributors

1. [LadiDaddi](https://github.com/LadiDaddi)
2. [Perplexity Computer](https://www.perplexity.ai/computer)

## Credit

Based on open-source code by [Zackriya Solutions](https://github.com/Zackriya-Solutions) and its contributors (MIT), at commit `7591fb68ab4fa7c2092f20525d4df7c7efec2d80`. Not connected to them or to any dictation company. [Issues](https://github.com/LadiDaddi/zdr-note-taker/issues) are welcome. Leave out private text.

## License

MIT. See [LICENSE.md](LICENSE.md). The installers include other open-source software, listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). The models are downloaded separately and have their own [licenses](docs/DETAILS.md#models).
