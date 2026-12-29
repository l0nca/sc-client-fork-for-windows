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

## Signed Windows x64 releases

Use PowerShell 7 in an x64 MSVC developer session, with the checked Tauri CLI 2.13.1, cached NSIS tools and the matching Cargo lockfile. The updater dependencies are fetched separately with `cargo fetch --locked --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc`. [Tauri Updater and signer documentation](https://v2.tauri.app/plugin/updater/).

1. Set the same stable version in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`. Update the workspace package in `Cargo.lock` and run the test suite.
2. On the signing PC, use the existing signing files in the restricted directory `%LOCALAPPDATA%\SCClientForkSigning`. The private key is password-encrypted. The password is protected by Windows DPAPI for the current user. Keep the private material and password recovery separate from Git, the release assets and hosted build systems. Losing access to the existing key prevents signing updates for installations that trust it. The verification public key belongs in `tauri.conf.json`.
3. From the checkout run:

   ```powershell
   .\scripts\build-release.ps1 -TauriCli .\src-tauri\target\release-tools\tauri-2.13.1\cargo-tauri.exe
   ```

   The output is `src-tauri\target\v<VERSION>-updater\release-assets`. The script uses a separate build directory, passes credentials only to the local bundler process and prepares the NSIS installer, detached Tauri signature, `latest.json` and `SHA256SUMS.txt`.
4. Verify the candidate with Tauri's actual verifier:

   ```powershell
   $target = 'src-tauri/target/v0.3.0-updater'
   cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc --target-dir $target --release --locked --offline
   $env:SC_UPDATE_TEST_DIR = (Resolve-Path (Join-Path $target 'release-assets')).Path
   cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc --target-dir $target --release --locked --offline -- --ignored
   Remove-Item Env:SC_UPDATE_TEST_DIR
   ```

   The artifact test checks the real installer bytes, detects a modified installer and an invalid signature, and rejects a version that disagrees with the version signed into the package. Compare all three hashes in `SHA256SUMS.txt` before publishing.
5. For the release maintainer, attach all four staged files to a draft GitHub release with tag `v<VERSION>`. Keep asset filenames as staged and publish the complete set together. The app expects `https://github.com/l0nca/sc-client-fork-for-windows/releases/latest/download/latest.json` and the tag-specific installer URL from that manifest. Offer the v0.2.0 installer manually to v0.1.0 users.
6. Run an end-to-end upgrade from a previously installed updater-enabled version to the next published release on an isolated Windows test system. Check declining both prompts, completing the update, restart, and preservation of the WebView2 profile. The Tauri signature authenticates the updater package. Windows Authenticode signing is a separate release step, if a certificate is available.

## Native sidebar

The shell uses one Windows window, Win32 buttons and one child WebView2. It reserves a fixed 136 device-independent pixels and recalculates the content viewport with the window DPI and client dimensions. Tauri is pinned because its child-WebView API is feature-gated. If native controls cannot be created, the WebView fills the window and the existing menus remain available.

The sidebar dispatches fixed official destinations, history and refresh only after explicit native confirmation. The dialog defaults to Cancel. The client leaves the page in place when the page URL changes before confirmation. It has no JavaScript, browser bridge or capabilities. The built-in `--smoke` pages exercise local routes. `--guest` uses the same separate InPrivate profile as before. Normal mode keeps the `player` user-data folder and normal WebView2 settings.
