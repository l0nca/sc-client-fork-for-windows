# SC Client for Windows

A lightweight, unofficial desktop client for SoundCloud on Windows. Listen to music, browse your feed, library and playlists, visit profiles, and access messages and notifications using the official SoundCloud website.

## Download and install

[Download the Windows x64 installer](https://github.com/l0nca/sc-client-fork-for-windows/releases/latest)

1. Download the `-setup.exe` from Assets and run it.
2. Open **sc client fork for windows** from the Start menu or desktop shortcut.
3. Sign in to your SoundCloud account and start listening.

Requires Windows 10/11 x64 and a working internet connection. No separate browser is required: setup installs Microsoft Edge WebView2 Runtime if needed. The client uses your existing Windows network connection, including a system VPN if enabled. Windows may display an Authenticode warning for the installer. Starting with v0.2.0, in-app updates have a separate Tauri signature.

## Updates

Version 0.1.0 requires a one-time manual upgrade using the latest installer. Starting with v0.2.0, the client checks the official GitHub release feed in the background. To check on demand, choose **Обновления → Проверить обновления…**. The client asks before downloading and again before installation and restart. Choosing **Позже** leaves playback running.

## Features

- Official SoundCloud site and player in a dedicated window.
- Home, Feed, Library, search, profiles, messages and notifications as available on the site.
- Native Back, Forward and Refresh commands.
- Lightweight Rust/Tauri client using the system WebView2 runtime.

This is an independent project, not affiliated with SoundCloud. Existing subscription and playback restrictions apply.

[Developer documentation](DEVELOPMENT.md)

Version 0.3.1 restores the clean single-window interface without duplicate sidebar navigation or confirmation dialogs. Signed in-app updates remain available.
