# Söyleyaz

[![CI](https://github.com/umutlab/soyleyaz/actions/workflows/ci.yml/badge.svg)](https://github.com/umutlab/soyleyaz/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

Offline push-to-talk dictation for Windows. Hold a shortcut, speak, and the text,
punctuation included, appears in whatever window has focus.

[Türkçe](README.tr.md)

<p align="center"><img src="docs/screenshot.png" alt="SöyleYaz dictation screen (example view)" width="600"></p>

## Features

- Speech recognition runs on your computer with [whisper.cpp](https://github.com/ggml-org/whisper.cpp).
  No account, no API key, no telemetry.
- `Ctrl+Shift+Space`: hold while speaking, or tap once and tap again. `Esc` cancels.
- Lives in the notification area and can start with Windows.
- Use the microphone button to preview and edit in the app. The shortcut types at the cursor.
- Writing profiles by executable, Turkish voice punctuation and optional filler removal.
  Edit a history entry and review the suggested replacement before saving it in Writing.
- Drop one WebView2-decodable audio or video file at a time (up to 256 MiB). Audio is decoded
  in memory, so long recordings can require substantial RAM. Export TXT, Markdown, JSON, SRT or WebVTT.
- Search, favorite and edit up to 100 recent entries. Word counts reflect retained entries.
- Turkish and English interface; Turkish, English or automatic speech language.
- Installer and portable editions.

## Requirements

- Windows 10 or 11, 64-bit, with a graphics driver that provides Vulkan.
- WebView2 (already part of current Windows).
- A processor with AVX2 (Intel 2013 or newer, AMD 2015 or newer).
- About 600 MB of disk for the large model, 190 MB for the small one.

On an RTX 3050 a 10 second recording is transcribed in about 1 second with the large model.

## Install

- **Installer:** run `Soyleyaz_<version>_x64-setup.exe`. No administrator rights needed.
- **Portable:** unzip and run `Soyleyaz.exe`. Settings and models stay in the `data` folder.

The files are not code signed, so Windows SmartScreen may warn on first run.
Download the selected model in Models, test the microphone and finish setup.

## Optional local assistant

Enable the assistant under Writing and save the name of an installed local Ollama model.
The editor can rewrite, summarize and translate text on demand. The Dictation page also offers
optional automatic translation of button recordings for this session. Shortcut dictation
does not use the assistant. Ollama is not bundled and must support local-only model selection.

## Privacy

Microphone audio stays in memory. History is session-only by default. Quit from the tray
to end the session. You can disable history or enable Windows account encryption.
Dictionary entries and writing rules are stored as plain settings.
The optional assistant calls the service on 127.0.0.1. The only network access is
the model download from Hugging Face, over HTTPS and checked against a pinned SHA-256, and
a daily request to GitHub for the latest release number and notes (can be turned off).
On a PC without WebView2 the installer also downloads it from Microsoft.
Updates are never downloaded or run automatically. A fork should set its own `DIKTE_REPO` and
`DIKTE_REPO_ID` (the repository's numeric id) in `src-tauri/.cargo/config.toml`.
Releases carry `SHA256SUMS.txt` to check downloads against.

## How it works

```mermaid
flowchart LR
    K[Global shortcut] --> C[Controller<br/>state machine]
    M[Microphone<br/>cpal] --> R[Resample to<br/>16 kHz mono]
    R --> C
    C --> E[Engine thread<br/>whisper.cpp + Silero VAD]
    E --> W[Writing rules<br/>profiles, punctuation]
    W --> I[Paste or type<br/>into focused window]
    W --> H[History<br/>session or DPAPI]
    UI[Settings window<br/>TypeScript + Vite] <-->|Tauri IPC| C
```

- **Rust backend** (`src-tauri/src`): audio capture, the recording state machine, the
  whisper.cpp engine on its own thread, text insertion through the Windows clipboard or
  `SendInput`, history, model downloads and the update check.
- **Frontend** (`src`): plain TypeScript without a framework, built with Vite. It talks to
  the backend only through the Tauri commands granted in `src-tauri/capabilities`.
- The recording overlay can only listen to events. It has no command permissions.

## Security model

- Strict CSP: no remote scripts, no inline code, IPC only. Untrusted text is rendered
  through `textContent`, never as HTML.
- Every Tauri command needs an explicit grant, and only the settings window has them.
  There is no file system or shell plugin. File transcription receives decoded PCM only.
- Models are pinned to a Hugging Face commit, limited in size and verified with SHA-256
  before use and on every load.
- The update check pins the repository's numeric id, follows redirects only on
  `api.github.com`, limits the answer size and never downloads or runs anything.
- The local assistant only talks to `127.0.0.1` without a proxy or redirects and refuses
  cloud models.
- Settings and history files are read with a size limit, so a planted large file cannot
  exhaust memory.
- Report a vulnerability privately through GitHub's *Report a vulnerability* button
  instead of a public issue.

## Limits

- Windows does not let a normal program type into a window running as administrator.
  The text is left on the clipboard instead.
- While dictating, your previous clipboard text is restored after pasting. If the
  clipboard holds anything else (an image, files, rich text) the text is typed instead.

## Build

Needs Rust, Node 22+, CMake, Visual Studio 2022 C++ build tools, the
[Vulkan SDK](https://vulkan.lunarg.com/) 1.4.363 and LLVM.

```powershell
npm ci
powershell -ExecutionPolicy Bypass -File scripts/dev.ps1 npx tauri build
powershell -ExecutionPolicy Bypass -File scripts/package-portable.ps1
```

`scripts/dev.ps1` sets the compiler environment and builds into `C:\dk`, because
whisper.cpp's build exceeds Windows' path length limit in deeper folders.

### Tests

```powershell
npm test
```

```powershell
powershell -ExecutionPolicy Bypass -File scripts/fetch-test-models.ps1
```

```powershell
cd src-tauri; powershell -ExecutionPolicy Bypass -File ../scripts/dev.ps1 cargo test -- --include-ignored
```

## License

[MIT](LICENSE)
