use tauri::{
    menu::{Menu, MenuEvent, MenuItem, Submenu},
    App, Manager, Window, Wry,
};

const BACK: &str = "webview-back";
const FORWARD: &str = "webview-forward";
const RELOAD: &str = "webview-reload";

pub fn build(app: &App, updates_enabled: bool) -> tauri::Result<Menu<Wry>> {
    let back = MenuItem::with_id(app, BACK, "Назад", true, None::<&str>)?;
    let forward = MenuItem::with_id(app, FORWARD, "Вперёд", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, RELOAD, "Обновить страницу", true, None::<&str>)?;
    let navigation = Submenu::with_items(app, "&Навигация", true, &[&back, &forward, &reload])?;
    if updates_enabled {
        let check = MenuItem::with_id(
            app,
            crate::updater::CHECK_MENU_ID,
            "Проверить обновления…",
            true,
            None::<&str>,
        )?;
        let updates = Submenu::with_items(app, "&Обновления", true, &[&check])?;
        Menu::with_items(app, &[&navigation, &updates])
    } else {
        Menu::with_items(app, &[&navigation])
    }
}

pub fn handle(window: &Window, event: MenuEvent) {
    let Some(webview) = window.get_webview_window(window.label()) else {
        return;
    };
    match event.id().as_ref() {
        crate::updater::CHECK_MENU_ID if window.label() == "player" => {
            crate::updater::check(webview, true);
        }
        RELOAD => {
            let _ = webview.reload();
        }
        BACK | FORWARD => {
            let go_back = event.id().as_ref() == BACK;
            let _ = webview.with_webview(move |platform| {
                // Tauri runs this closure on the WebView2 controller's owning UI thread.
                // History traversal goes through the same navigation policy as site links.
                unsafe {
                    if let Ok(core) = platform.controller().CoreWebView2() {
                        let _ = if go_back {
                            core.GoBack()
                        } else {
                            core.GoForward()
                        };
                    }
                }
            });
        }
        _ => {}
    }
}
