# ZDR Note Taker: details

[Back to the README](../README.md)

## Dictation

1. Click where you want the text.
2. Hold **right Alt** (**right Command** on a Mac), speak, and let go. Wait for "Listening" before you talk.
3. To talk hands-free, double-tap the same key. Tap it once to finish, or press Esc to cancel.

Each dictation can last 5 minutes. The key cannot be changed. Keyboards without a right Alt key cannot dictate. If your right Alt types characters such as €, it still does: pressing any other key cancels the dictation.

Settings > Dictation has a practice box and a switch that leaves out "um" and "uh". The **Dictation** page in the sidebar has the rest:

**History.** Off at first. Keep dictated text for today, 7 days or 30 days, then search it, copy it or send it to the scratchpad. Text is saved even if typing it failed. Choosing a shorter time deletes older text at once.

**Style.** Pick one for each kind of app. New installs use Formal everywhere.

| Style | "So, are you free Friday? I can book the room." becomes |
|---|---|
| Formal | So, are you free Friday? I can book the room. |
| Casual | So are you free Friday? I can book the room |
| Very casual | so are you free friday? i can book the room |
| Excited | So, are you free Friday? I can book the room! |

Styles are fixed rules for English, not AI. Very casual also makes names small, unless they are in your dictionary. The app goes by a list of known programs, such as Outlook, Teams, Slack and WhatsApp. For websites it uses the window title, on Windows and X11 only. On a Mac, websites count as everything else. On Wayland, every app does.

**Dictionary.** A word alone, such as GitHub, fixes "github" and "git hub". If the speech model hears something else, add that too: "get hub" becomes GitHub. An entry can also be a shortcut, such as "my sign-off" for a whole sentence. The dictionary changes text after it is transcribed. It does not teach the speech model, and it does not learn from your corrections.

## Scratchpad

Plain-text notes to type or dictate into. They save as you type, are encrypted, and are not part of Ask, projects or Markdown notes. Names are not removed. If you set a time limit for meetings, notes you have not changed for that long are deleted too.

## Dictation limits

- It does not rewrite. A style changes capitals and punctuation only. No formatting or editing by voice.
- It does not type into everything. Windows blocks typing into apps that run as administrator. Remote desktops, some games and some terminals may ignore typed text. Copy the text from Settings > Dictation within 10 minutes.
- It does not run while a meeting is being recorded or a file is being transcribed.
- It does not remove names.

The speech model stays in memory while dictation is on, so text appears quickly. To free that memory, turn dictation off and restart the app.

## Transcribe a file

Choose **Transcribe a file** in the sidebar, or drop a file on the window. You get a transcript with speaker labels, which you can copy, and a Markdown note if those are on.

- **Works with:** MP4, MOV, M4A, MP3, WAV, FLAC, OGG and AAC.
- **Does not work with:** MKV and WebM files, or videos whose sound is Opus or Dolby (AC-3). Save the sound as MP3 first.
- The file is read where it is. It is not copied, changed or uploaded.
- Personal information is removed if that setting is on. Turn it off in Settings > Privacy for an exact transcript.
- Long files need memory: up to about 1 GB per hour of video, on top of the speech models.

## Speaker labels

Voices are labeled Speaker 1, Speaker 2 and so on, in the order they first talk. Up to 8 speakers. Labels restart each meeting. You can type a name for each speaker under **Items** in a saved meeting, and names you used before are suggested. The app does not recognize voices, so you name them in each meeting. No voiceprint is saved.

When people talk over each other, some words can be missing or carry the wrong label. On a 2-core test machine, text fell behind live speech and some words were missed. Speech is sent for transcription after a pause, or after about 8 seconds of talk without one. With removal of personal information on, the last words are also held until about 12 more are spoken, or until nobody has spoken for a while. Expect a typical delay of about 12 seconds (an estimate, not measured in the app). If text lags during a long meeting, wait for it to finish after you press stop.

## Questions about a meeting

Open a saved meeting and choose **Ask**. The first time, the app offers to download [IBM Granite 4.2 3B](https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF) (2.2 GB). It runs on your computer's processor with [llama.cpp](https://github.com/ggml-org/llama.cpp).

- Click a time in the answer to see that line. The app takes the times from the transcript, but the model can pick the wrong line.
- It reads a whole meeting of up to roughly an hour. For a longer one it uses only the passages that best match your question, says so, and can miss things.
- **Ask all meetings**, on the Items page, searches every saved transcript by words, not meaning, and answers from the closest passages. Use words that were said.
- **Answers can be wrong.** In a trial of version 0.12.0 with 20 questions about made-up meetings, 19 answers were right; the instructions to the model have changed since. Real meetings are messier. It is a small model and can attach a fact to the wrong thing: in one test, "What does it cost?" about microphones got the price of some chairs. Check anything that matters against the transcript.
- It sees what the transcript says. Names removed as personal information are not there to be found.
- It uses about 4.5 to 6 GB of memory, and frees it after 15 minutes without a question, or when you start a recording or an import.
- **The first answer takes longest,** because the whole transcript is read. The app starts reading when you open Ask. On a slow 2-core computer, a meeting of about 3,500 tokens (roughly 20 minutes of talk) took 2.5 minutes for the first answer and about 30 seconds for the next. A long meeting can take 10 minutes or more.
- **Counts are not left to the model.** Questions such as "How many times was the budget mentioned?" are counted by the app in the transcript, and the answer shows the lines. Speech recognition can still have heard a word wrong.
- **Moments you marked as important** are listed by the app when you ask for them, word for word. Your notes are read along with the transcript.
- Questions and answers are not saved. They are cleared when you leave the page.
- It is not available while recording or importing.

## Your own notes

- **During a recording,** use the "Type a note" box above the controls. The note is saved right away, and joins the meeting when you save it.
- **In a saved meeting,** use the **Notes** tab. If Markdown notes are on, the text also goes into the file, under "Notes".
- **Items of your own** can be added on the Items page, in a meeting, or in the outline, where you pick the project.

## Items: actions, decisions and more

Open a saved meeting and choose **Items**. The same model suggests actions, decisions, follow-ups, open questions, risks, commitments and FYIs. After a recording it starts by itself if the model is already downloaded.

- **It takes a while.** A two-minute talk took about 2 minutes on a slow 2-core computer. You can leave the page while it works. Starting a recording stops it.
- **You confirm.** A suggestion counts only after you accept it. Changing its type, owner, date or text accepts it too.
- **It learns from fixes by example.** Your latest corrections are kept on your computer and shown to the model next time. The model itself is not retrained.
- **It misses things and gets some wrong.** In a trial on eight short made-up meetings with 55 items, it found 42 and gave 37 of them the right type. It misses facts to know (FYI) most often. Use the + beside a transcript line to add one yourself.
- **Times open the transcript, not a recording,** because audio is never saved.
- **Due dates** come from fixed rules applied to words such as "by Friday". For imported files only full dates are used, because the day of the meeting is unknown.
- **Still open.** A meeting shows open items from earlier meetings with the same named people, or in the same project or one below it.
- **Order.** Yours first, then due soon, came up twice, and marked important. Say which person is you to use this.
- **Mark a moment** while recording with the star button or Ctrl+Alt+I. The key works on Windows, macOS and Linux with X11, not on Wayland.
- **Brief** lists what is open and decided with the people or project you pick. It does not read your calendar.
- **Recap.** Copy it, or open it as a draft in your email app. Nothing is sent. Only confirmed items are in it.
- **AI label.** Items the model suggested say so, in the app, notes, recaps and exported records, and say if you edited them.

## Projects

Put a meeting in a project at the top of its page. A project can hold sub-items, up to 4 levels in all, and meetings can go at any level. Name them as you like:

```
Project
  Sub-item
    Sub-sub-item
      One more level
  Another sub-item
```

- **A project includes everything below it.** This goes for Open, Decisions, Ask and Brief. Choosing one sub-item leaves the ones beside it out.
- **Asking** finds the closest passages by matching words, not meaning, and gives the model the project each one came from. On a broad question over many meetings it can miss some.
- **Outline** numbers projects, meetings and confirmed items (1, 1.1, 1.1.1). Sub-items come first, then meetings by date. Numbers follow the current order, so they change when you add, move or delete something before them.
- **Break an item down** with the tree button on a confirmed item.
- **Notes** go into matching folders, such as `Project/Sub-item/Sub-sub-item`, unless you moved a note yourself.
- **Add, move and rename** projects under Items > People and projects. Deleting one moves what is in it up one level.
- **One place each.** A meeting belongs to one project. Single items can be sent to another.

## Personal information in meetings

On by default. Detected items become labels such as `[NAME]` or `[PHONE]` before text is shown or saved. Turn it off in Settings > Privacy to keep notes as spoken.

- **Removed when detected:** names, emails, phone numbers, street addresses, postcodes, ages, birth dates, ID, license, card and account numbers, passwords and keys.
- **Kept:** ordinary dates, cities, organizations, web addresses.
- **Health details:** removed only when said about a person in a common way, such as "He has diabetes" or "I'm on Zoloft". Topics such as "the diabetes program" stay. Anything said another way stays too.

It misses some personal information. The model's authors report recall of 0.76 on corporate email threads, 0.60 on court judgments and 0.23 on forms and letters ([model card](https://huggingface.co/Horizon-Labs/pii-redactor-small)). Fixed rules run on top, and the combination has not been measured on real meetings. Review notes before you share them.

## Keeping and deleting meetings

Settings > Privacy has the recovery key, a time limit, the activity log and Delete everything.

- **Time limit.** Off at first. Once set, older meetings are deleted when the app starts and every hour while it is open.
- **Hold.** The lock button at the top of a meeting. It keeps that meeting from being deleted, by you or by the time limit, until you take the hold off.
- **Deleting a meeting** also deletes its Markdown files, with anything you added to them. Copy what you want to keep first.
- **Save record** writes everything about one meeting to a JSON file, which is not encrypted.

## Recording other people

Tell people when you record them. Some US states and many countries require everyone to agree. Your employer may have its own rules.

## Models

| Job | Model | License |
|---|---|---|
| Speech to text | [NVIDIA Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), ONNX conversion | CC BY 4.0 |
| Who spoke | [NVIDIA Nemotron 3 Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization), ONNX conversion by [altunenes](https://huggingface.co/altunenes/parakeet-rs) | OpenMDW 1.1 |
| Personal information | [Horizon Labs pii-redactor-small](https://huggingface.co/Horizon-Labs/pii-redactor-small) | Apache 2.0 |
| Questions about a meeting (optional) | [IBM Granite 4.2 3B](https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF), Q4_K_M | Apache 2.0 |

Every model file is checked against a SHA-256 built into the app. A changed file is refused. The engine that runs Granite is [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT), bundled from its official release b13842.

## What was tested

Before each release, automated tests run on Windows Server, macOS 26 (Apple Silicon) and Ubuntu 22.04. All speech is computer-generated.

| | Windows | macOS | Linux (X11) | Arch (Wayland) |
|---|---|---|---|---|
| Installs and starts | Yes | Yes | `.deb` only | Yes |
| Speech to text, two speakers, name removal | Yes | Yes | Yes | Speech to text only |
| Answering questions and finding items in made-up meetings | Yes | Yes | Yes | Engine starts only |
| Moving an older version's settings and notes, and encrypting its database | Yes | Yes | Yes | No |
| Silent install, upgrade and removal | Yes | No | No | No |
| Reading the sound of MP4 and MOV videos | Yes | Yes | Yes | No |
| Typing into a real text box | Yes | Yes | Yes | Yes |
| Dictation key and indicator | Yes | Yes | Yes | Omarchy's commands |
| Dictation to typed text, through a pretend microphone | No | No | Yes | Yes |

The Arch test runs Omarchy's own dictation scripts on Sway, a desktop that lets apps type in the same way as Hyprland. It has not run on a real Omarchy computer.

Not tested: real voices or microphones, live meetings, a real Omarchy computer, the permission prompts on a Mac, full speech-to-typed-text dictation on Windows or Mac, the `.rpm` on Fedora, an upgrade on a computer with real notes, or policies set through Group Policy, Intune or a macOS profile. [Issues](https://github.com/LadiDaddi/zdr-note-taker/issues) are welcome. Leave out private text.

## Build it yourself

Install Node.js 22, `npm install -g pnpm@9.15.9`, and Rust from [rustup.rs](https://rustup.rs). Then:

| System | Also install | Run |
|---|---|---|
| Windows | Visual Studio 2022 Build Tools, "Desktop development with C++", and [Strawberry Perl](https://strawberryperl.com). Use a short path such as `C:\src\zdr`. | `powershell -ExecutionPolicy Bypass -File .\build-windows.ps1` |
| macOS | `xcode-select --install` | `./build.sh` |
| Ubuntu or Debian | `sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libpulse-dev libssl-dev perl rpm` | `./build.sh` |

Or fork this repository and run Actions > Build installers (unsigned).
