![Sanzhi, read Mandarin anywhere on your screen](docs/cover.jpg)

# Sanzhi 三只

Press one key, point at a Mandarin word anywhere on your screen, and a small card shows the pinyin and the English. It works in chats, videos, documents and web pages. It also reads the words inside photos. For Mac and Windows.

**[Try it on the website](https://shirocotton.github.io/sanzhi/)** or **[download the app](https://github.com/ShiroCotton/sanzhi/releases/latest)**.

| | | |
|---|---|---|
| ![Words inside photos](docs/photos-too.jpg) | ![The whole sentence](docs/whole-sentence.jpg) | ![Everything stays on your computer](docs/stays-on-your-computer.jpg) |

## Install

Download the zip from **[Releases](https://github.com/ShiroCotton/sanzhi/releases/latest)**.

### Mac

You need an Apple chip (M1 or newer) and macOS 15 or newer.

1. Open `Sanzhi-Mac.zip` and drag Sanzhi to Applications.
2. Open it, then allow it once. The first time, your Mac stops it. Click **Done**, open System Settings, go to Privacy & Security, scroll down and click **Open Anyway**.
3. Allow **Screen Recording**. Sanzhi needs it to see the words under your pointer. Click **Allow screen reading** in King's panel, next to the clock, then switch Sanzhi on.
4. Press left Control and point at a word.

### Windows

You need Windows 11, or Windows 10 from version 2004.

1. Open `Sanzhi-Windows.zip` and drag Sanzhi to your Desktop. Any folder is fine.
2. Open it, then allow it once. If Windows asks, click **More info**, then **Run anyway**.
3. King sits next to the clock. If you do not see him, click the small arrow there.
4. Press left Ctrl and point at a word.

## Use

| Do this | To |
|---|---|
| Press left Control | Turn hover on or off. King's panel, next to the clock, can change the key |
| Point at a word | See the pinyin, the meaning and each character by itself |
| Hold Option (only on a Mac) | See the whole sentence in English |
| Click the speaker | Hear the word. Windows needs a Chinese voice for this, and Sanzhi shows where to add it |
| Click + | Save the word, then practice it from King's panel |

## Security and privacy

**Everything stays on your computer.** There is no account, no server, no tracking and no network code in the app.

| What | Where it goes |
|---|---|
| The picture of your screen | Used to find the word, then dropped. Never saved, never sent |
| Words you save | `words.tsv` |
| Words you read today | `today.tsv` |
| Your on/off key | `key.tsv` |
| Keys you press | Each one is only checked for your on/off key, and for Option on a Mac. What you type is never kept |
| Whole sentence in English | Only on a Mac, with Apple's own translator. The first time, macOS downloads the language from Apple |

The three files are plain text. On a Mac they are in `~/Library/Application Support/Sanzhi/`, on Windows in `%APPDATA%\Sanzhi`.

Check it yourself. Open Sanzhi first. This lists every network connection of the app, and it finds nothing.

```bash
# Mac, in Terminal
pgrep -f Sanzhi.app/Contents/MacOS | xargs -I{} lsof -nP -i -a -p {}
```

```powershell
# Windows, in PowerShell
netstat -ano | Select-String " $((Get-Process Sanzhi).Id)$"
```

## Performance

| | Mac | Windows |
|---|---|---|
| Measured on | MacBook, M2 chip, 8 GB, inside a busy chat app | Test computer with 2 cores, Windows Server 2025 |
| Next word in the same window | under 0.05 s | most under 0.05 s, slowest 0.5 s |
| Another part of the window | 0.2 to 0.4 s | 0.1 to 0.5 s |
| First word after you press the key | about 1 s | under 0.5 s |
| Memory with hover off | about 13 MB | about 26 MB |
| Memory with hover on, waiting | about 65 MB | about 50 MB |
| Memory while it reads | up to about 200 MB for a moment | up to about 80 MB for a moment |
| Size on disk | 14 MB | 25 MB |

## How it is built

Rust, with no web view and no Electron. Both apps share the dictionary, the look of the panels, the saved words and the part that remembers a page (`src/reader/dict.rs`, `lines.rs`, `page.rs`, `src/parts.rs`, `scenes.rs`, `store.rs`).

**Mac** (`src/`). Three small programs, so the heavy part only runs when you need it.

| Part | Job | When it runs |
|---|---|---|
| `sanzhi` (Rust, AppKit) | Menu bar, mouse, cards, practice | Always |
| `sanzhi-reader` (Rust, ScreenCaptureKit, Vision) | Reads the screen, finds the word | Starts when hover is on. Quits 3 minutes after hover is off, or after 10 idle minutes |
| `sanzhi-translate` (Swift) | Translates a sentence. Apple's translator only works from Swift | Starts on Option, quits after 20 idle seconds |

**Windows** (`windows/`). One program, `Sanzhi.exe`, made with Win32, Direct2D and DirectWrite. The text reader of Windows needs an extra language download for Chinese, so the app brings its own: [PP-OCRv6](https://github.com/PaddlePaddle/PaddleOCR), a small open model, run by [RTen](https://github.com/robertknight/rten). It is loaded when hover is on and dropped 3 minutes after hover is off, or after 10 idle minutes.

### Build it yourself

You need Rust and Python 3. On a Mac also the Xcode Command Line Tools, on Windows also the Visual Studio C++ Build Tools.

```bash
# Mac. The app is written to dist/Sanzhi.app
./build.sh
cargo test --release
```

```bash
# Windows. The app is written to windows/target/release/Sanzhi.exe
python tools/build_dict.py
cd windows
cargo build --release
cargo test --release
```

Tests that use a real screen are not in the app that you download:

- Mac: `./build.sh try` builds `dist/try/Sanzhi.app`. The top of [trial.rs](src/trial.rs) lists what it can do.
- Windows: a test tool moves the mouse and presses keys like a person. [windows.yml](.github/workflows/windows.yml) has the steps and runs them after every change.

## Languages

Mandarin only for now. More languages will come later.

## Help

- **A wrong reading?** Many characters have more than one. [Tell us the sentence](https://github.com/ShiroCotton/sanzhi/issues/new?template=wrong-reading.yml) it got wrong.
- **A fix or an idea?** [Open an issue](https://github.com/ShiroCotton/sanzhi/issues/new/choose) or send a pull request.

## Licence

**Free for personal use.** You can use, read, change and share the code for anything that is not commercial. Selling it or using it for a business is not allowed. The full text is in [LICENSE.md](LICENSE.md) (PolyForm Noncommercial 1.0.0).

Some parts are different:

- The dictionary is [CC-CEDICT](https://cc-cedict.org), licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). `tools/build_dict.py` makes the meanings shorter, and `tools/common.tsv` has plain meanings for common characters. The changed dictionary has the same licence, CC BY-SA 4.0.
- The reader on Windows is [PP-OCRv6](https://huggingface.co/PaddlePaddle) by the PaddlePaddle authors, [Apache License 2.0](windows/models/LICENSE).
- The pictures of Shiro, King and Cotton are not part of the licence. Please do not reuse them in other apps.

The licences of all Rust libraries are in `Licences.txt`, inside each download.
