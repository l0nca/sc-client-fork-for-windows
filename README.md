# SC Client for Windows

A lightweight, unofficial desktop client for SoundCloud on Windows. Listen to music, browse your feed, library and playlists, visit profiles, and access messages and notifications using the official SoundCloud website.

## Download and install

[Download the Windows x64 installer](https://github.com/l0nca/sc-client-fork-for-windows/releases/latest)

1. Download the `-setup.exe` from Assets and run it.
2. Open **sc client fork for windows** from the Start menu or desktop shortcut.
3. Sign in to your SoundCloud account and start listening.

Requires Windows 10/11 x64 and a working internet connection. No separate browser is required: setup installs Microsoft Edge WebView2 Runtime if needed. The client uses your existing Windows network connection, including a system VPN if enabled. Windows may display an Authenticode warning for the installer. Starting with v0.2.0, in-app updates have a separate Tauri signature.

## Updates

Version 0.1.0 requires a one-time manual upgrade using the v0.2.0 installer. Starting with v0.2.0, the client checks the official GitHub release feed in the background. To check on demand, choose **Обновления → Проверить обновления…**. The client asks before downloading and again before installation and restart. Choosing **Позже** leaves playback running.

## Navigation and session

The sidebar and Navigation menu ask for confirmation before an action that could interrupt playback. Cancel is the default and leaves the current page in place. To use SoundCloud's own in-page navigation, follow the links inside the site. Feed and Library may ask you to sign in.

The normal client keeps its existing WebView2 profile across upgrades. Sign-in challenges are presented by SoundCloud through the official page.

## Features

- Official SoundCloud site and player in a dedicated window.
- Home, Feed, Library, search, profiles, messages and notifications as available on the site.
- Compact native Windows sidebar with Home, Feed, Library and Back/Forward. The official player stays in the SoundCloud page.
- Lightweight Rust/Tauri client using the system WebView2 runtime.

This is an independent project, not affiliated with SoundCloud. Existing subscription and playback restrictions apply.

[Developer documentation](DEVELOPMENT.md)
