#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod navigation;
mod shortcuts;
mod sidebar;
mod updater;
mod window_menu;

use navigation::{local_page, soundcloud_page, SOUND_CLOUD_HOME};
use std::sync::Once;
use tauri::{
    webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewBuilder},
    window::WindowBuilder,
    Manager, WebviewUrl, WindowEvent,
};

fn main() -> tauri::Result<()> {
    let arg = std::env::args_os().nth(1);
    let smoke = arg.as_ref().is_some_and(|arg| arg == "--smoke");
    let guest = arg.as_ref().is_some_and(|arg| arg == "--guest");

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
            let window = WindowBuilder::new(app, label)
                .title(title)
                .menu(window_menu::build(app, updates_enabled)?)
                .on_menu_event(window_menu::handle)
                .inner_size(1060.0, 720.0)
                .min_inner_size(680.0, 440.0)
                .prevent_overflow()
                .visible(false)
                .build()?;

            let size = window.inner_size()?;
            let factor = window.scale_factor()?;
            let initial = sidebar::viewport(size, factor, true);
            let webview = window.add_child(
                WebviewBuilder::new(label, url)
                    .incognito(guest)
                    .use_https_scheme(true)
                    .data_directory(app.path().app_local_data_dir()?.join(label))
                    // Keep the installed WebView2 runtime's normal security and autoplay policy.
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
                    .on_document_title_changed(move |webview, title| {
                        let window = webview.window();
                        if smoke && title == "Вторая локальная страница" {
                            let _ =
                                window.set_title("sc client fork for windows | Next local page");
                        } else if smoke && title == "Локальная проверка WebView2" {
                            let _ = window.set_title(ready_title);
                        } else if !smoke && title.contains("SoundCloud") {
                            ready.call_once(|| {
                                let _ = window.set_title(ready_title);
                            });
                        }
                    }),
                initial.position,
                initial.size,
            )?;

            let for_navigation = webview.clone();
            let panel = window.hwnd().ok().and_then(|handle| {
                sidebar::Sidebar::create(handle.0, move |action| {
                    shortcuts::perform(&for_navigation, action, smoke);
                })
            });
            if let Some(panel) = panel {
                panel.resize(size, factor);
            } else {
                webview.set_bounds(sidebar::viewport(size, factor, false))?;
            }

            if smoke || guest {
                let reported = webview.bounds()?;
                if panel.is_none()
                    || reported.position.to_physical::<i32>(factor)
                        != initial.position.to_physical::<i32>(factor)
                    || reported.size.to_physical::<u32>(factor)
                        != initial.size.to_physical::<u32>(factor)
                {
                    return Err(std::io::Error::other(
                        "Native sidebar or WebView viewport check failed",
                    )
                    .into());
                }
            }

            let for_resize = window.clone();
            window.on_window_event(move |event| {
                let (size, factor) = match event {
                    WindowEvent::Resized(size) => (*size, for_resize.scale_factor().unwrap_or(1.0)),
                    WindowEvent::ScaleFactorChanged {
                        scale_factor,
                        new_inner_size,
                        ..
                    } => (*new_inner_size, *scale_factor),
                    _ => return,
                };
                if size.width == 0 || size.height == 0 {
                    return;
                }
                if let Some(panel) = panel {
                    panel.resize(size, factor);
                }
                let _ = webview.set_bounds(sidebar::viewport(size, factor, panel.is_some()));
            });

            window.show()?;
            if updates_enabled {
                updater::check(window, false);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
}
