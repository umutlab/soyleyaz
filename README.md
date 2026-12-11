# Söyleyaz

Offline push-to-talk dictation for Windows. Hold a shortcut, speak, and the text,
punctuation included, appears in whatever window has focus.

[Türkçe](README.tr.md)

<p align="center"><img src="docs/screenshot.png" alt="Söyleyaz settings window" width="600"></p>

## Features

- Speech recognition runs on your computer with [whisper.cpp](https://github.com/ggml-org/whisper.cpp).
  No account, no API key, no telemetry.
- `Ctrl+Shift+Space`: hold while speaking, or tap once and tap again. `Esc` cancels.
- Lives in the notification area and can start with Windows.
- Personal dictionary for names and terms, start and stop sounds, and a list of recent
  dictations kept in memory only.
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
Download a model from the settings window before dictating.

## Privacy

Audio is kept in memory only and never written to disk. The only network access is
the model download from Hugging Face, over HTTPS and checked against a pinned SHA-256, and
a daily request to GitHub for the latest release number and notes (can be turned off).
On a PC without WebView2 the installer also downloads it from Microsoft.
Updates are never downloaded or run automatically. A fork should set its own `DIKTE_REPO` and
`DIKTE_REPO_ID` (the repository's numeric id) in `src-tauri/.cargo/config.toml`.
Releases carry `SHA256SUMS.txt` to check downloads against.

## Limits

- Windows does not let a normal program type into a window running as administrator.
  The text is left on the clipboard instead.
- While dictating, your previous clipboard text is restored after pasting. If the
  clipboard holds anything else (an image, files, rich text) the text is typed instead.

## Build

Needs Rust, Node 22+, CMake, Visual Studio 2022 C++ build tools, the
[Vulkan SDK](https://vulkan.lunarg.com/) and LLVM.

```powershell
npm ci
powershell -File scripts/dev.ps1 npx tauri build
powershell -File scripts/package-portable.ps1
```

`scripts/dev.ps1` sets the compiler environment and builds into `C:\dk`, because
whisper.cpp's build exceeds Windows' path length limit in deeper folders.

### Tests

```powershell
npm test
```

```powershell
powershell -File scripts/fetch-test-models.ps1
```

```powershell
cd src-tauri; powershell -File ../scripts/dev.ps1 cargo test -- --include-ignored
```

## License

[MIT](LICENSE)
