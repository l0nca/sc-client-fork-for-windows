# SC Client for Windows

A lightweight, unofficial desktop client for SoundCloud on Windows. Listen to music, browse your feed, library and playlists, visit profiles, and access messages and notifications using the official SoundCloud website.

## Download and install

[Download the Windows x64 installer](https://github.com/l0nca/sc-client-fork-for-windows/releases/latest)

1. Download the `-setup.exe` from Assets and run it.
2. Open **sc client fork for windows** from the Start menu or desktop shortcut.
3. Sign in to your SoundCloud account and start listening.

Requires Windows 10/11 x64, an internet connection and Microsoft Edge WebView2 Runtime (installed by setup if needed). The installer is not digitally signed; Windows may display a warning.

## Features

- Official SoundCloud site and player in a dedicated window.
- Home, Feed, Library, search, profiles, messages and notifications as available on the site.
- Native Back, Forward and Refresh commands.
- Lightweight Rust/Tauri client using the system WebView2 runtime.

This is an independent project, not affiliated with SoundCloud. Existing subscription and playback restrictions apply. If playback is incompatible with WebView2, use the [official SoundCloud Desktop Player](https://help.soundcloud.com/hc/en-us/articles/1260803560930-Desktop-Player).

[Developer documentation](DEVELOPMENT.md)
