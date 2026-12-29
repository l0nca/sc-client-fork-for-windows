use crate::navigation::{local_page, soundcloud_page};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Url, Webview};
use windows_sys::{
    core::w,
    Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDOK, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Back,
    Forward,
    Home,
    Feed,
    Library,
    Reload,
}

impl Action {
    fn destination(self, smoke: bool) -> Option<Url> {
        let (path, fixture) = match self {
            Self::Home => ("/discover", "/"),
            Self::Feed => ("/feed", "/next.html"),
            Self::Library => ("/you/library", "/index.html"),
            Self::Back | Self::Forward | Self::Reload => return None,
        };
        let (host, path) = if smoke {
            ("tauri.localhost", fixture)
        } else {
            ("soundcloud.com", path)
        };
        Url::parse(&format!("https://{host}{path}")).ok()
    }
}

#[derive(Debug, Eq, PartialEq)]
enum Navigation {
    Open(Url),
    Back,
    Forward,
    Reload,
}

fn requested_navigation(action: Action, current: &Url, smoke: bool) -> Option<Navigation> {
    let allowed = if smoke { local_page } else { soundcloud_page };
    if !allowed(current) {
        return None;
    }

    match action {
        Action::Back => Some(Navigation::Back),
        Action::Forward => Some(Navigation::Forward),
        Action::Reload => Some(Navigation::Reload),
        Action::Home | Action::Feed | Action::Library => action
            .destination(smoke)
            .filter(|destination| allowed(destination) && !same_section(current, destination))
            .map(Navigation::Open),
    }
}

fn confirmed_navigation(
    navigation: Navigation,
    answer: i32,
    before: &Url,
    after: Option<&Url>,
) -> Option<Navigation> {
    (answer == IDOK && after == Some(before)).then_some(navigation)
}

static CONFIRMING: AtomicBool = AtomicBool::new(false);

pub fn perform(webview: &Webview, action: Action, smoke: bool) {
    let Ok(current) = webview.url() else { return };
    let Some(navigation) = requested_navigation(action, &current, smoke) else {
        return;
    };
    let Ok(owner) = webview.window().hwnd() else {
        return;
    };
    if CONFIRMING.swap(true, Ordering::AcqRel) {
        return;
    }

    // This is a native menu/button command on the window thread. The dialog
    // defaults to Cancel and pumps the owning window's message loop.
    let answer = unsafe {
        MessageBoxW(
            owner.0,
            w!("Переход через панель или меню может прервать воспроизведение.\n\nДля навигации внутри SoundCloud нажмите «Отмена» и используйте ссылки на странице."),
            w!("Продолжить переход?"),
            MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    CONFIRMING.store(false, Ordering::Release);

    let after = webview.url().ok();
    if let Some(navigation) = confirmed_navigation(navigation, answer, &current, after.as_ref()) {
        execute(webview, navigation);
    }
}

fn execute(webview: &Webview, navigation: Navigation) {
    match navigation {
        Navigation::Open(destination) => {
            let _ = webview.navigate(destination);
        }
        Navigation::Reload => {
            let _ = webview.reload();
        }
        Navigation::Back | Navigation::Forward => {
            let _ = webview.with_webview(move |platform| {
                // This callback runs on the WebView2 controller's owning UI thread.
                unsafe {
                    if let Ok(core) = platform.controller().CoreWebView2() {
                        let _ = match navigation {
                            Navigation::Back => core.GoBack(),
                            Navigation::Forward => core.GoForward(),
                            _ => return,
                        };
                    }
                }
            });
        }
    }
}

fn same_section(current: &Url, destination: &Url) -> bool {
    current.origin() == destination.origin()
        && current.path().trim_end_matches('/') == destination.path().trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDNO};

    #[test]
    fn section_shortcuts_have_fixed_official_destinations() {
        let home: Url = SOUND_CLOUD_START.parse().unwrap();
        for (action, path) in [
            (Action::Home, "/discover"),
            (Action::Feed, "/feed"),
            (Action::Library, "/you/library"),
        ] {
            let target = action.destination(false).unwrap();
            assert!(soundcloud_page(&target));
            assert_eq!(target.host_str(), Some("soundcloud.com"));
            assert_eq!(target.path(), path);
            assert!(target.query().is_none());
            assert_eq!(
                requested_navigation(action, &home, false),
                Some(Navigation::Open(target))
            );
            let fixture = action.destination(true).unwrap();
            assert!(local_page(&fixture));
            assert!(!soundcloud_page(&fixture));
        }
    }

    const SOUND_CLOUD_START: &str = "https://soundcloud.com/";

    #[test]
    fn repeated_section_does_not_force_another_document_load() {
        let current = "https://soundcloud.com/feed/?view=synthetic#tab"
            .parse()
            .unwrap();
        assert!(requested_navigation(Action::Feed, &current, false).is_none());
    }

    #[test]
    fn shell_navigation_needs_explicit_consent_from_the_same_page() {
        let original = "https://tauri.localhost/#local-section".parse().unwrap();
        let changed = "https://tauri.localhost/next.html".parse().unwrap();
        let external = "https://example.invalid/".parse().unwrap();

        for action in [
            Action::Feed,
            Action::Library,
            Action::Back,
            Action::Forward,
            Action::Reload,
        ] {
            assert!(requested_navigation(action, &external, true).is_none());
            let request = || requested_navigation(action, &original, true).unwrap();
            for answer in [0, IDCANCEL, IDNO] {
                assert!(
                    confirmed_navigation(request(), answer, &original, Some(&original)).is_none()
                );
            }
            assert!(confirmed_navigation(request(), IDOK, &original, None).is_none());
            assert!(confirmed_navigation(request(), IDOK, &original, Some(&changed)).is_none());
            assert_eq!(
                confirmed_navigation(request(), IDOK, &original, Some(&original)),
                Some(request())
            );
        }

        assert!(local_page(&original));
        assert!(!soundcloud_page(&original));
        assert!(requested_navigation(Action::Home, &original, true).is_none());
    }

    #[test]
    #[ignore = "uses an isolated local WebView2 fixture"]
    fn fixture_link_keeps_its_document_and_only_confirmed_navigation_loads_another_one() {
        use std::{
            sync::{atomic::AtomicUsize, mpsc, Arc},
            time::{Duration, Instant},
        };
        use tauri::{
            webview::{PageLoadEvent, WebviewBuilder},
            window::WindowBuilder,
            LogicalPosition, LogicalSize, Manager, WebviewUrl,
        };

        fn check(
            view: &Webview,
            ready: mpsc::Receiver<()>,
            starts: &AtomicUsize,
        ) -> Result<(), Box<dyn std::error::Error>> {
            let timeout = Duration::from_secs(8);
            ready.recv_timeout(timeout)?;
            let initial_loads = starts.load(Ordering::SeqCst);
            let (tx, rx) = mpsc::channel();
            // Fixed code, evaluated only by this test in the bundled local document.
            view.eval_with_callback(
                "(() => { window.__fixtureStamp = 17; document.getElementById('same-document-link').click(); return true; })()",
                move |result| { let _ = tx.send(result); },
            )?;
            if rx.recv_timeout(timeout)? != "true" {
                return Err("Local fixture anchor was not activated.".into());
            }

            let deadline = Instant::now() + timeout;
            let current = loop {
                let url = view.url()?;
                if url.fragment() == Some("local-section") {
                    break url;
                }
                if Instant::now() >= deadline {
                    return Err("The local anchor did not change the fragment.".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            let (tx, rx) = mpsc::channel();
            view.eval_with_callback("window.__fixtureStamp", move |result| {
                let _ = tx.send(result);
            })?;
            if rx.recv_timeout(timeout)? != "17" || starts.load(Ordering::SeqCst) != initial_loads {
                return Err("The local anchor replaced its document.".into());
            }

            let request = || requested_navigation(Action::Feed, &current, true).unwrap();
            if let Some(navigation) =
                confirmed_navigation(request(), IDCANCEL, &current, Some(&view.url()?))
            {
                execute(view, navigation);
            }
            if view.url()? != current || starts.load(Ordering::SeqCst) != initial_loads {
                return Err("Cancel changed the current document.".into());
            }

            if let Some(navigation) =
                confirmed_navigation(request(), IDOK, &current, Some(&view.url()?))
            {
                execute(view, navigation);
            }
            ready.recv_timeout(timeout)?;
            if view.url()?.path() != "/next.html"
                || starts.load(Ordering::SeqCst) != initial_loads + 1
            {
                return Err(
                    "The explicit confirmation did not load the expected local document.".into(),
                );
            }
            Ok(())
        }

        let (result_tx, result_rx) = mpsc::channel();
        let app = tauri::Builder::default()
            .any_thread()
            .invoke_system("")
            .setup(move |app| {
                let (ready_tx, ready_rx) = mpsc::channel();
                let starts = Arc::new(AtomicUsize::new(0));
                let count = starts.clone();
                let window = WindowBuilder::new(app, "local-link-fixture")
                    .visible(false)
                    .build()?;
                let view = window.add_child(
                    WebviewBuilder::new("local-link-fixture", WebviewUrl::App("index.html".into()))
                        .use_https_scheme(true)
                        .incognito(true)
                        .data_directory(app.path().app_local_data_dir()?.join("local-link-fixture"))
                        .additional_browser_args("")
                        .on_navigation(move |url| {
                            if local_page(url) {
                                count.fetch_add(1, Ordering::SeqCst);
                                true
                            } else {
                                false
                            }
                        })
                        .on_page_load(move |_, event| {
                            if matches!(event.event(), PageLoadEvent::Finished)
                                && local_page(event.url())
                            {
                                let _ = ready_tx.send(());
                            }
                        }),
                    LogicalPosition::new(0, 0),
                    LogicalSize::new(600, 400),
                )?;
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        check(&view, ready_rx, &starts).map_err(|error| error.to_string())
                    }))
                    .unwrap_or_else(|_| Err("Local fixture test panicked.".into()));
                    let _ = result_tx.send(result);
                    handle.exit(0);
                });
                Ok(())
            })
            .build(tauri::generate_context!())
            .unwrap();
        app.run_return(|_, _| {});
        result_rx.recv().unwrap().unwrap();
    }
}
