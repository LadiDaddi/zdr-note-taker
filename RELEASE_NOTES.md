Free private dictation and meeting notes that run on your own computer. Audio is never saved.

| System | File |
|---|---|
| Windows 10 or 11, 64-bit | `ZDR-Note-Taker-windows-x64-setup.exe` |
| macOS 14.2 or later, Apple Silicon only | `ZDR-Note-Taker-mac-arm64.dmg` |
| Ubuntu, Debian, Mint | `ZDR-Note-Taker-linux-x64.deb` |
| Fedora and similar | `ZDR-Note-Taker-linux-x64.rpm` |
| Omarchy, Arch Linux | `ZDR-Note-Taker-omarchy-arch-x64.pkg.tar.zst` |

**New in 0.15.1**

- Simpler detection of project and topic names, and new sample text in the tests.
- If the model finds no answer in a meeting, the app now shows any note you typed that shares a word with your question.
- If a short follow-up, such as "Who is it from?", gets a long answer about something else, the app shows the line its last answer came from instead.
- If you ask for an amount nobody mentioned, such as the budget, and the answer has no number in it, the app says the transcript does not say.

**New in 0.15.0: dictation**

- **History.** See, search and copy what you dictated. Off until you turn it on, encrypted, kept for today, 7 days or 30 days.
- **Styles.** Formal, casual, very casual or excited, for each kind of app. Fixed rules, so your words stay the same.
- **Dictionary.** Add a word alone to fix its spelling, or a shortcut for longer text. Your old word list is in it.
- **Scratchpad.** Encrypted plain-text notes to type or dictate into.

**New in 0.15.0: security**

- **Encrypted meetings.** The database is encrypted, with its key in your system's key store. The first start converts your old one. **Save the recovery key from Settings > Privacy.** You cannot go back to an older version afterwards.
- **No more unencrypted transcript files.** Older ones are deleted once the database is confirmed to have all their lines. If they synced to OneDrive or iCloud, check its recycle bin and version history.
- **Markdown notes are optional.** They are not encrypted. New installs start with them off, and outside Documents. If you had them, they stay on. Settings warns about folders it recognizes as synced.
- **Deleting a meeting deletes its Markdown files too,** with anything you added to them.
- **Time limit, hold, Save record and Delete everything.**
- **Some health details are removed** when said about a person. It still misses many.
- **AI labels** on items the model suggested.
- **Activity log** without meeting text.
- **Check for updates** button. The app never checks by itself.
- **Enforced settings for organizations.** See the [administrator guide](https://github.com/LadiDaddi/zdr-note-taker/blob/main/docs/ADMIN.md).
- **Provenance.** `gh attestation verify FILE -R LadiDaddi/zdr-note-taker` proves that GitHub built a file from this repository. The bills of materials now include the two engines and the models.

**Also new in 0.15.0**

- The installers now include the licenses of all software inside them. Earlier ones had only some.
- A [code signing policy](https://github.com/LadiDaddi/zdr-note-taker/blob/main/docs/CODE_SIGNING.md). Releases are still unsigned.

**New in 0.14.0**

- **Live text no longer waits for a pause.** Before, someone talking without a break showed nothing until they stopped. Now speech is sent for transcription at least about every 8 seconds. With removal of personal information on (the default), the last words are also held until about 12 more are spoken, so a name or number is not shown half-checked. Expect a typical delay of about 12 seconds, or about 5 with removal off. These are estimates from a simulation on a 2-core computer, not measurements in the app.
- **Faster transcription.** A setting that slowed the speech model down is off. On a 2-core Linux test computer it ran about 2.3 times as fast, with the same text on all 262 test clips. Your computer may differ.
- **Better answers.** The app counts words itself instead of leaving it to the model, follow-up questions know what was said before, and "What was this meeting about?" gets an answer. If you ask for something like a budget that nobody named, the app says so before giving the nearest price. If a short follow-up gets no answer, it shows the line the last answer came from. Answers can still be wrong.
- **Faster follow-ups.** The app reads the meeting while the Ask panel is open, and keeps it ready for the next question.
- **Ask what you marked as important.** The app lists those moments itself, word for word. Your own notes are searched too.
- **Add items and notes yourself,** on the Items page, in a meeting, in the outline, and while recording.
- **One folder.** Notes and transcripts are in `Documents/zdr-note-taker`. The first start moves the old ones there. **If your Documents folder syncs to OneDrive or iCloud, transcripts now sync too.**

**New in 0.13.0**

- **Sub-items in projects,** up to 4 levels: project, sub-item, sub-sub-item and one more. Meetings can go at any level. The sidebar shows the tree, and the notes use the same folders.
- **Ask one branch.** Ask a project to search everything in it, or one sub-item to search only that part.
- **Outline.** Projects, meetings and confirmed items as one numbered tree (1, 1.1, 1.1.1), which you can copy as text.
- **Break an item down** into smaller ones, as far as you like.

**Upgrading:** quit the app first, then install. See the [README](https://github.com/LadiDaddi/zdr-note-taker#installing).

**Good to know**

- **These installers are unsigned**, so Windows and macOS will warn you. The [README](https://github.com/LadiDaddi/zdr-note-taker#installing) explains what to do and how to check your download.
- The first start downloads about 1.4 GB of speech models.
- Windows needs administrator rights and the Microsoft Visual C++ Redistributable.
- On Linux, dictation works on X11, and on Wayland desktops such as Omarchy. It does not work on GNOME or KDE under Wayland.
- MKV, WebM, Opus and AC-3 are not supported.
- Meeting text is kept on your computer, encrypted. Markdown notes are not encrypted, and can sync through OneDrive or iCloud.
- Removal of personal information misses some items, including many health details.
- Tell people when you record them.
- Largely written with AI. No independent security audit. No automatic updates.
- Tested with computer-generated speech only.
