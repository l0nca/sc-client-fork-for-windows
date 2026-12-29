#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod cache_check;
mod navigation;
mod official_site;
mod prefs;
mod preview;
mod sources;
mod updater;
mod window_menu;

use official_site::open_official_site;
use prefs::preview_preferences;
use preview::{preview_catalog, preview_test_sound, preview_transport};
use sources::{preview_source, renew_token, token_help};

use navigation::{local_page, soundcloud_page, SOUND_CLOUD_HOME};
use std::sync::Once;
use tauri::{
    webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewWindowBuilder},
    Manager, WebviewUrl,
};

fn main() -> tauri::Result<()> {
    let mut args = std::env::args();
    let _ = args.next();
    let arg = args.next();
    let smoke = arg.as_deref() == Some("--smoke");
    let guest = arg.as_deref() == Some("--guest");

    tauri::Builder::default()
        .invoke_system("")
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let (label, title, ready_title, url) = if smoke {
                (
                    "daily-smoke",
                    "sc client fork for windows | Starting WebView2",
                    "sc client fork for windows | Local WebView2 ready",
                    WebviewUrl::App("index.html".into()),
                )
            } else {
                (
                    if guest { "daily-guest" } else { "player" },
                    "sc client fork for windows",
                    "SoundCloud | sc client fork for windows",
                    WebviewUrl::External(SOUND_CLOUD_HOME.parse()?),
                )
            };

            let ready = Once::new();
            let updates_enabled = !smoke && !guest;
            let window = WebviewWindowBuilder::new(app, label, url)
                .title(title)
                .menu(window_menu::build(app, updates_enabled)?)
                .on_menu_event(window_menu::handle)
                .incognito(guest)
                .inner_size(1060.0, 720.0)
                .prevent_overflow()
                .use_https_scheme(true)
                .data_directory(app.path().app_local_data_dir()?.join(label))
                // Wry's default arguments disable SmartScreen and relax autoplay.
                // Keep the installed WebView2 runtime's ordinary defaults.
                .additional_browser_args("")
                .devtools(false)
                .on_navigation(move |url| {
                    if smoke {
                        local_page(url)
                    } else {
                        soundcloud_page(url)
                    }
                })
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .on_download(|_, _| false)
                .on_permission_request(|_, kind| match kind {
                    PermissionKind::Camera
                    | PermissionKind::Microphone
                    | PermissionKind::Geolocation
                    | PermissionKind::Notifications
                    | PermissionKind::ClipboardRead
                    | PermissionKind::FileSystemAccess
                    | PermissionKind::DisplayCapture
                    | PermissionKind::AutomaticDownloads
                    | PermissionKind::Sensors
                    | PermissionKind::Midi => PermissionResponse::Deny,
                    _ => PermissionResponse::Default,
                })
                .on_document_title_changed(move |window, title| {
                    let expected_title = if smoke {
                        title == "Локальная проверка WebView2"
                    } else {
                        title.contains("SoundCloud")
                    };
                    if smoke && title == "Вторая локальная страница" {
                        let _ = window.set_title("sc client fork for windows | Next local page");
                    } else if smoke && expected_title {
                        let _ = window.set_title(ready_title);
                    } else if expected_title {
                        ready.call_once(|| {
                            let _ = window.set_title(ready_title);
                        });
                    }
                })
                .build()?;
            if updates_enabled {
                updater::check(window, false);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            preview_catalog,
            preview_transport,
            preview_test_sound,
            preview_preferences,
            preview_source,
            renew_token,
            token_help,
            open_official_site
        ])
        .run(tauri::generate_context!())
}
