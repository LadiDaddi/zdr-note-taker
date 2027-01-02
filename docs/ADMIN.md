# For administrators

[Back to the README](../README.md)

How to deploy, lock down, update and review ZDR Note Taker in an organization. The app has had no independent security audit, and its installers are not signed by a certificate authority. Treat it as a pilot until your own security, legal and records teams have approved it.

## Install, detect, remove

| | Windows | macOS | Debian, Ubuntu | Fedora |
|---|---|---|---|---|
| Install or upgrade | `ZDR-Note-Taker-windows-x64-setup.exe /S` as administrator | Copy the app from the `.dmg` to `/Applications` | `apt install ./ZDR-Note-Taker-linux-x64.deb` | `dnf install ./ZDR-Note-Taker-linux-x64.rpm` |
| Detect | `DisplayVersion` of "ZDR Note Taker" under `HKLM\SOFTWARE\...\Uninstall` | `CFBundleShortVersionString` in the app's `Info.plist` | `dpkg -s zdr-note-taker` | `rpm -q zdr-note-taker` |
| Remove | The `UninstallString` from the same key, with `/S` | Delete the app | `apt remove zdr-note-taker` | `dnf remove zdr-note-taker` |

Removing the app leaves the user's meetings, settings and models. To remove those too, delete `com.local.zdr-note-taker` in `%APPDATA%` and `%LOCALAPPDATA%`, `~/Library/Application Support`, or `~/.local/share`. Markdown notes are wherever the user or your policy put them.

Close the app before an upgrade. Version 0.15.0 encrypts the database on its first start, and older versions cannot open it after that.

**Check what you deploy.** Compare the SHA-256 with `SHA256SUMS.txt`, then check that GitHub built the file from this repository: `gh attestation verify FILE -R LadiDaddi/zdr-note-taker`. That holds for 0.15.0 and later. You can also build the app yourself and sign it with your own certificate: on Windows, set `SIGN_CERT_THUMBPRINT` before running `build-windows.ps1`, which signs with SHA-256 and a timestamp.

## Models without downloads

Put the files listed in [SECURITY.md](../SECURITY.md#models) in the shared folder, where only administrators can write:

- Windows: `%ProgramData%\ZDR Note Taker\models`. Remove write access for standard users, because Windows gives it to them by default.
- macOS: `/Library/Application Support/ZDR Note Taker/models`
- Linux: `/usr/share/zdr-note-taker/models`

The four Parakeet files go in a folder named `parakeet-tdt-0.6b-v3-int8` inside it. The others go directly in it. The Granite file is needed only for answers and suggestions. Every file is checked against its SHA-256 before use. Then set `DisableDownloads`.

## Policy

Without a policy, users decide everything. With one, users cannot change what you set, because only an administrator can write where the app reads it:

- **Windows:** `HKLM\SOFTWARE\Policies\ZDR Note Taker`. Switches and numbers are `REG_DWORD`, text is `REG_SZ`. Group Policy and Intune templates are in [packaging/policy](../packaging/policy).
- **macOS:** a configuration profile with managed preferences for `com.local.zdr-note-taker`, or `/Library/Application Support/ZDR Note Taker/policy.json`.
- **Linux:** `/etc/zdr-note-taker/policy.json`. The file and its folder must belong to root.

[policy.json](../packaging/policy/policy.json) is a strict example. The policy is read when the app starts. **If it has a mistake, such as a misspelled name, the app turns recording, dictation, import, AI, export, downloads and deletion off** and says why.

| Name | Type | What it does |
|---|---|---|
| `DisableRecording` | switch | Turn off recording. Meetings cannot be recorded. |
| `DisableSystemAudio` | switch | Turn off system audio. Recordings take the microphone only, not the sound playing on the computer. |
| `DisableDictation` | switch | Turn off dictation. The app no longer watches the dictation key or types into other apps. |
| `DisableDictationHistory` | switch | Turn off saved dictations. Dictated text is never saved. Users cannot turn on the list of earlier dictations. |
| `DisableAI` | switch | Turn off AI answers and suggestions. Ask and Find items are off. The answer model does not run. |
| `DisableImport` | switch | Turn off transcribing files. Video and audio files cannot be opened. |
| `DisableExport` | switch | Turn off export. No Markdown notes, recaps, email drafts or meeting records. Copying text from the window still works. |
| `DisableDownloads` | switch | Turn off model downloads. The app uses only models that are already on the computer. |
| `DisableUpdateCheck` | switch | Turn off the update check. Hides the button that asks GitHub for the newest version. |
| `RequireNameRemoval` | switch | Require removal of personal information. Users cannot turn it off. It still misses some. |
| `RequireAcknowledgment` | switch | Ask for confirmation before each recording. The user confirms a notice, such as that everyone agreed, before each recording. |
| `AcknowledgmentText` | text | Text of the recording notice. Replaces the built-in notice. |
| `RequireSystemKeyStore` | switch | Require a system key store. For Linux. Without a key store the database stays closed, instead of keeping its key in a file. |
| `NotesFolder` | text | Folder for Markdown notes. A full path. It may start with %USERPROFILE%\ or ~/. Users cannot change it. |
| `BlockSyncedFolders` | switch | Block notes in synced folders. Notes are not written to folders recognized as OneDrive, iCloud, Dropbox, Google Drive, Box, Nextcloud or pCloud. Other services are not recognized. |
| `RetentionDays` | number | Delete meetings after this many days. Users can choose fewer days, not more. Meetings on hold stay. 0 means no limit. |
| `PreventDeletion` | switch | Prevent all deletion. For a legal hold. Nobody can delete a meeting in the app, and automatic deletion stops. |
| `ClassificationLabel` | text | Classification label. Written in notes, recaps and records, such as Internal. |
| `SystemAuditLog` | switch | Copy the activity log to the system log. Windows Application log, or syslog. Has no meeting text, titles or names. |
| `MinimumVersion` | text | Oldest version allowed. Such as 0.15.0. An older version does not record, dictate or import. |

A policy binds people who are not administrators. It does not stop someone from using a different app, or a copy of this one that they changed.

## Retention, holds and records

- **Time limit.** `RetentionDays` counts from when the meeting was saved. The app checks at start and every hour while it is open. A computer that stays off deletes nothing until the app runs again.
- **Hold.** A user can put one meeting on hold, and can also take the hold off. To keep users from deleting anything, set `PreventDeletion`.
- **Deleting** removes the transcript, items, typed notes and the Markdown files the app wrote for that meeting, including what the user added to them. It cannot reach backups, cloud copies, files the user renamed or moved away, or recaps that were sent.
- **Not covered by the time limit:** items typed without a meeting, project names and people's names.
- **Scratchpad and dictated text:** scratchpad notes not changed within the limit are deleted. Saved dictations follow the shorter of this limit and the user's own choice. Turning dictation history on, off or changing its days is logged as `dictation_history`.
- **Export.** "Save record" writes one JSON file with the transcript, items, where each item came from, and that meeting's activity, with a SHA-256 file beside it. The export is not encrypted.

## Monitoring

Settings > Privacy shows the activity log: start, recording, saving, deletion, holds, export, AI use, settings and failures. It never has meeting text, titles or names. Each entry carries a hash of the one before, which reveals a simple change. Someone with full control of the account can still rebuild it, so set `SystemAuditLog` and collect the system log:

- **Windows:** Application log, source "ZDR Note Taker", event ID 1. Windows may add a line that no description was found. The text follows it.
- **macOS and Linux:** syslog, starting with `zdr-note-taker:`.

Each line looks like `event=meeting_deleted meeting=meeting-1234 by=user`. Worth an alert: `policy_unreadable`, `time_limit_failed`, `recovery_key_shown`, `everything_deleted`, `hold_removed`.

There is no central console. Reporting comes from your log collection and software inventory.

## Data flow

```mermaid
flowchart LR
  mic[Microphone] --> mem
  sys[System audio] --> mem
  file[Chosen file, read only] --> mem
  subgraph pc[This computer]
    mem[Audio, in memory only] --> speech[Speech and speaker models]
    speech -->|meetings| pii[Personal-information check]
    speech -->|dictation| active[Active app]
    pii --> db[(Encrypted database)]
    db <--> ai[Answer model, 127.0.0.1]
    db -->|if on| md[Markdown notes, not encrypted]
    db -->|on request| out[Record, recap, clipboard, email draft]
    key[System key store] --> db
    db --> log[Activity log] -->|if on| syslog[System log]
  end
  hf[huggingface.co] -->|models| pc
  gh[api.github.com] -->|newest version, on click| pc
```

| Data | Where | Encrypted by the app | Kept |
|---|---|---|---|
| Audio | Memory | No | Until it is transcribed |
| Transcripts, items, typed notes, names, scratchpad notes, recovery text, activity log | Database | Yes | Until deleted or past the time limit. The activity log stays. |
| Database key | DPAPI, Keychain or Secret Service. On Linux without one, a private file. | By the system | As long as the database |
| Dictated text | Database, only if the user turns it on. `DisableDictationHistory` prevents it. | Yes | 1, 7 or 30 days |
| Markdown notes, exported records | The chosen folder | No | Until deleted |
| Settings, dictionary, app log | App data folder | No | Settings stay. The log rotates. |

## Model inventory

| Model | Job | Can it change what is kept? | Main risk |
|---|---|---|---|
| NVIDIA Parakeet TDT 0.6B v3 | Speech to text | Yes, it writes the transcript | Wrong or missing words |
| NVIDIA Nemotron 3 Diarization | Who spoke | Yes, speaker labels | Words under the wrong speaker |
| Horizon Labs pii-redactor-small, plus fixed rules | Removes personal information | Yes | Misses some, removes too much |
| IBM Granite 4.2 3B | Answers and suggested items | Only after a person accepts | Wrong, or steered by words in the transcript |

Versions, sources and SHA-256 are in [SECURITY.md](../SECURITY.md#models). No model is trained on your data, and none has tools, files or network access. Accepted items keep a mark that AI suggested them, and say if a person edited them.

## Validate it on your own speech

The project has tested only computer-generated speech. Before relying on it, record people who agreed to it, with your accents, rooms, microphones and vocabulary, and measure:

1. Word error rate, overall and for names, numbers and terms that matter.
2. Share of words given to the wrong speaker.
3. Personal information missed, by type. Count misses, not only what was removed.
4. Items missed and invented, and wrong answers to questions with a known answer.

Decide the acceptable numbers before you measure, and repeat after each version that changes a model.

## Privacy assessment worksheet

For your privacy team to fill in. The app cannot answer these.

- Purpose, and why notes by hand are not enough:
- Who is recorded, and how they are told or agree:
- Meetings that must never be recorded (legal advice, personnel, health, minors, closed sessions):
- Data classes expected, and the label to use:
- Legal basis, and recording-consent law where participants are:
- Are transcripts records under your retention schedule or public-records law? Which period applies?
- Who places and lifts holds:
- Retention days, and who approved them:
- Where Markdown notes may be kept, or whether they are off:
- Who can read a user's computer, backups and system log:
- Results of your validation, and who accepted the remaining errors:
- What to do after a lost computer, or a note sent to the wrong person:
- Approved by, date, next review:

## Checklist before a pilot

1. Full-disk encryption is on. It also covers memory the system writes to disk.
2. The download was verified, and the installer is allowed by your application control.
3. Models are in place and `DisableDownloads` is set.
4. A policy is deployed and a test user cannot change it.
5. Markdown notes are off or in a folder that does not sync.
6. The system log is collected.
7. Users know where recovery keys belong.
8. Someone watches [releases](https://github.com/LadiDaddi/zdr-note-taker/releases) and raises `MinimumVersion` after a security fix.
