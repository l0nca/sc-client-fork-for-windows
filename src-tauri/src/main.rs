#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod cache_check;
mod login;
mod oauth_file;
mod prefs;
mod preview;
mod sources;
mod vault;

use prefs::{preview_preferences, Preferences};
use preview::{preview_catalog, preview_test_sound, preview_transport, Preview};
use sources::preview_source;
use tauri::{webview::NewWindowResponse, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn local_preview(url: &tauri::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("http", Some("tauri.localhost")) | ("tauri", Some("localhost"))
    ) && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && matches!(url.path(), "/" | "/index.html")
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let oauth_file = if args.next().is_some_and(|arg| arg == "--oauth-file") {
        args.next().map(std::path::PathBuf::from)
    } else {
        None
    };
    tauri::Builder::default()
        .setup(move |app| {
            app.manage(Preview::new().map_err(std::io::Error::other)?);
            let data_dir = app.path().app_local_data_dir()?;
            app.manage(sources::Sources::new(
                data_dir.join("oauth-session.lock"),
                oauth_file,
            ));
            let path = data_dir.join("preview.sqlite3");
            let preferences = Preferences::open(&path)?;
            let size = preferences.layout().map_err(std::io::Error::other)?;
            app.manage(preferences);

            let window =
                WebviewWindowBuilder::new(app, "preview", WebviewUrl::App("index.html".into()))
                    .title("SC Client")
                    .min_inner_size(660.0, 500.0)
                    .inner_size(size.width, size.height)
                    .on_navigation(local_preview)
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .build()?;
            let handle = window.clone();
            window.on_window_event(move |event| {
                if matches!(event, WindowEvent::CloseRequested { .. })
                    && handle.is_maximized().ok() == Some(false)
                {
                    if let (Ok(size), Ok(scale)) = (handle.inner_size(), handle.scale_factor()) {
                        let size = size.to_logical::<f64>(scale);
                        let result = handle
                            .state::<Preferences>()
                            .save_size(size.width, size.height);
                        if let Err(error) = result {
                            eprintln!("Preview window size could not be saved: {error}");
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            preview_catalog,
            preview_transport,
            preview_test_sound,
            preview_preferences,
            preview_source
        ])
        .run(tauri::generate_context!())
        .expect("start SC Client");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_local_app_receives_tauri_capabilities() {
        let acl: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/offline-preview.json")).unwrap();
        assert_eq!(acl["local"], true);
        assert_eq!(acl["webviews"], serde_json::json!(["preview"]));
        assert!(acl.get("remote").is_none());
        assert!(acl.get("windows").is_none());
        assert!(!acl["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|permission| permission == "allow-open-official-player"));
    }

    #[test]
    fn rejects_external_lookalikes_and_nonlocal_documents() {
        for path in [
            "http://tauri.localhost/",
            "http://tauri.localhost/index.html#/search",
        ] {
            assert!(local_preview(&tauri::Url::parse(path).unwrap()));
        }
        for path in [
            "https://soundcloud.com/",
            "http://tauri.localhost.example.test/",
            "http://tauri.localhost:9000/",
            "http://tauri.localhost/other.html",
        ] {
            assert!(!local_preview(&tauri::Url::parse(path).unwrap()));
        }
    }
}
