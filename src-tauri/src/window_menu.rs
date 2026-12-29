use crate::shortcuts::{self, Action};
use tauri::{
    menu::{Menu, MenuEvent, MenuItem, Submenu},
    App, Manager, Window, Wry,
};

const BACK: &str = "webview-back";
const FORWARD: &str = "webview-forward";
const HOME: &str = "webview-home";
const FEED: &str = "webview-feed";
const LIBRARY: &str = "webview-library";
const RELOAD: &str = "webview-reload";

pub fn build(app: &App, updates_enabled: bool) -> tauri::Result<Menu<Wry>> {
    let back = MenuItem::with_id(app, BACK, "Назад", true, None::<&str>)?;
    let forward = MenuItem::with_id(app, FORWARD, "Вперёд", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, RELOAD, "Обновить страницу", true, None::<&str>)?;
    let home = MenuItem::with_id(app, HOME, "Главная", true, None::<&str>)?;
    let feed = MenuItem::with_id(app, FEED, "Лента", true, None::<&str>)?;
    let library = MenuItem::with_id(app, LIBRARY, "Библиотека", true, None::<&str>)?;
    let navigation = Submenu::with_items(
        app,
        "&Навигация",
        true,
        &[&back, &forward, &reload, &home, &feed, &library],
    )?;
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
    let Some(webview) = window.get_webview(window.label()) else {
        return;
    };
    let smoke = window.label() == "daily-smoke";
    match event.id().as_ref() {
        crate::updater::CHECK_MENU_ID if window.label() == "player" => {
            crate::updater::check(window.clone(), true);
        }
        RELOAD => shortcuts::perform(&webview, Action::Reload, smoke),
        BACK => shortcuts::perform(&webview, Action::Back, smoke),
        FORWARD => shortcuts::perform(&webview, Action::Forward, smoke),
        HOME => shortcuts::perform(&webview, Action::Home, smoke),
        FEED => shortcuts::perform(&webview, Action::Feed, smoke),
        LIBRARY => shortcuts::perform(&webview, Action::Library, smoke),
        _ => {}
    }
}
