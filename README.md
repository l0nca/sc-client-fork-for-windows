# SC Client for Windows

An unofficial, lightweight Windows x64 desktop companion for the official SoundCloud website. This is an independent project, not an official SoundCloud app or a fork of SoundCloud's source code.

## Features
- A single system WebView2 window with the official website, sign-in, library, profiles, messages and playback.
- Native Back, Forward and Refresh commands.
- Original site permissions and playback restrictions are preserved; no streaming API, audio downloading, DRM or geographical workarounds, built-in VPN, or third-party service integration.
- Minimal Rust/Tauri 2 core; no bundled Chromium, Electron, Node.js or frontend framework is required to build the static UI.
- Separate local guest and playback profiles, no application-level collection of account credentials or native IPC exposed to the remote site.

## Build
Requires Windows x64, the Rust MSVC toolchain, Microsoft C++ Build Tools, Windows SDK, and Microsoft Edge WebView2. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Open an x64 Native Tools terminal in the project directory:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc --release --locked
cargo build --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc --release --locked
.\src-tauri\target\x86_64-pc-windows-msvc\release\sc-client-fork.exe --smoke
```

The `--smoke` mode opens local bundled test UI. `--guest` opens the official public site in a temporary WebView2 profile. Without arguments, the normal player window opens; sign in using the official site yourself. If WebView2 is incompatible with a feature or protected playback, use SoundCloud's [official Desktop Player](https://help.soundcloud.com/hc/en-us/articles/1260803560930-Desktop-Player) in a supported browser instead.

Use `measure-process-tree.ps1 -RootProcessId <PID>` to measure the app and its child processes. See [public test notes](TEST_REPORT_PUBLIC.md) for early measurements and limits. Source code is provided as-is; the project does not distribute music, user account data, or browsers.
