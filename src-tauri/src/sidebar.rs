use crate::shortcuts::Action;
use std::ptr::null_mut;
use tauri::{PhysicalPosition, PhysicalSize, Rect};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawFocusRect, DrawTextW,
            EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor, DT_CENTER,
            DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, PAINTSTRUCT, TRANSPARENT,
        },
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, ODT_BUTTON},
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetClientRect, GetDlgItem, MoveWindow,
                BS_OWNERDRAW, WM_COMMAND, WM_DRAWITEM, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT,
                WS_CHILD, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
};

const WIDTH: i32 = 136;
const SUBCLASS: usize = 1;

struct Button {
    id: u16,
    action: Action,
    caption: *const u16,
    text: *const u16,
    rect: [i32; 4],
}

const BUTTONS: [Button; 5] = [
    Button {
        id: 200,
        action: Action::Back,
        caption: w!("Назад"),
        text: w!("←"),
        rect: [10, 14, 55, 33],
    },
    Button {
        id: 201,
        action: Action::Forward,
        caption: w!("Вперёд"),
        text: w!("→"),
        rect: [71, 14, 55, 33],
    },
    Button {
        id: 202,
        action: Action::Home,
        caption: w!("Главная"),
        text: w!("Главная"),
        rect: [10, 69, 116, 37],
    },
    Button {
        id: 203,
        action: Action::Feed,
        caption: w!("Лента"),
        text: w!("Лента"),
        rect: [10, 112, 116, 37],
    },
    Button {
        id: 204,
        action: Action::Library,
        caption: w!("Библиотека"),
        text: w!("Библиотека"),
        rect: [10, 155, 116, 37],
    },
];

type Handler = Box<dyn Fn(Action)>;

fn pixels(value: i32, factor: f64) -> i32 {
    (f64::from(value) * factor).round() as i32
}

pub fn viewport(size: PhysicalSize<u32>, factor: f64, has_sidebar: bool) -> Rect {
    let left = if has_sidebar {
        (pixels(WIDTH, factor) as u32).min(size.width.saturating_sub(1))
    } else {
        0
    };
    Rect {
        position: PhysicalPosition::new(left as i32, 0).into(),
        size: PhysicalSize::new(size.width - left, size.height).into(),
    }
}

#[derive(Clone, Copy)]
pub struct Sidebar(isize);

impl Sidebar {
    // Creation, resize and destruction take place on the window's UI thread.
    pub fn create(parent: HWND, handler: impl Fn(Action) + 'static) -> Option<Self> {
        unsafe {
            let panel = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                w!("STATIC"),
                w!("Навигация"),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                parent,
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            if panel.is_null() {
                return None;
            }

            let state = Box::into_raw(Box::new(Box::new(handler) as Handler));
            if SetWindowSubclass(panel, Some(window_proc), SUBCLASS, state as usize) == 0 {
                drop(Box::from_raw(state));
                DestroyWindow(panel);
                return None;
            }
            for button in &BUTTONS {
                let control = CreateWindowExW(
                    0,
                    w!("BUTTON"),
                    button.caption,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                    0,
                    0,
                    0,
                    0,
                    panel,
                    button.id as usize as _,
                    null_mut(),
                    std::ptr::null(),
                );
                if control.is_null() {
                    DestroyWindow(panel);
                    return None;
                }
            }
            Some(Self(panel as isize))
        }
    }

    pub fn resize(self, size: PhysicalSize<u32>, factor: f64) {
        let panel = self.0 as HWND;
        let Rect { position, .. } = viewport(size, factor, true);
        let position = position.to_physical::<i32>(factor);
        unsafe {
            MoveWindow(panel, 0, 0, position.x, size.height as i32, 1);
            for button in &BUTTONS {
                let [x, y, width, height] = button.rect.map(|value| pixels(value, factor));
                MoveWindow(
                    GetDlgItem(panel, i32::from(button.id)),
                    x,
                    y,
                    width,
                    height,
                    1,
                );
            }
            InvalidateRect(panel, std::ptr::null(), 0);
        }
    }
}

unsafe extern "system" fn window_proc(
    panel: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(panel, &mut paint);
            if !dc.is_null() {
                paint_panel(panel, dc);
            }
            EndPaint(panel, &paint);
            return 0;
        }
        WM_COMMAND if (wparam >> 16) == 0 && lparam != 0 => {
            let id = wparam as u16;
            if let Some(button) = BUTTONS.iter().find(|button| button.id == id) {
                if GetDlgItem(panel, i32::from(id)) == lparam as HWND {
                    (&*(data as *const Handler))(button.action);
                    return 0;
                }
            }
        }
        WM_DRAWITEM if lparam != 0 => {
            let item = &*(lparam as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_BUTTON {
                if let Some(button) = BUTTONS
                    .iter()
                    .find(|button| u32::from(button.id) == item.CtlID)
                {
                    paint_button(panel, item, button);
                    return 1;
                }
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(panel, Some(window_proc), SUBCLASS);
            drop(Box::from_raw(data as *mut Handler));
        }
        _ => {}
    }
    DefSubclassProc(panel, message, wparam, lparam)
}

unsafe fn paint_panel(panel: HWND, dc: HDC) {
    let mut bounds = RECT::default();
    GetClientRect(panel, &mut bounds);
    fill(dc, bounds, 0x201c1a);
    fill(
        dc,
        RECT {
            left: bounds.right - 1,
            ..bounds
        },
        0x383330,
    );

    let scale = f64::from(GetDpiForWindow(panel).max(96)) / 96.0;
    let y = pixels(57, scale);
    fill(
        dc,
        RECT {
            left: pixels(10, scale),
            top: y,
            right: bounds.right - pixels(10, scale),
            bottom: y + 1,
        },
        0x383330,
    );
    if bounds.bottom >= pixels(315, scale) {
        let mut note = RECT {
            left: pixels(12, scale),
            top: bounds.bottom - pixels(63, scale),
            right: bounds.right - pixels(12, scale),
            bottom: bounds.bottom - pixels(12, scale),
        };
        write_text(
            dc,
            w!("Переходы панели\nс подтверждением"),
            &mut note,
            12,
            scale,
            0xa8a4a0,
            DT_LEFT | DT_NOPREFIX,
        );
    }
}

unsafe fn paint_button(panel: HWND, item: &DRAWITEMSTRUCT, button: &Button) {
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let scale = f64::from(GetDpiForWindow(panel).max(96)) / 96.0;
    let mut bounds = item.rcItem;
    let history = button.id < 202;
    let background = if selected {
        0x5a4840
    } else if focused {
        0x453933
    } else if history {
        0x34302c
    } else {
        0x2c2825
    };
    fill(item.hDC, bounds, background);
    let alignment = if history { DT_CENTER } else { DT_LEFT };
    if !history {
        bounds.left += pixels(12, scale);
    }
    write_text(
        item.hDC,
        button.text,
        &mut bounds,
        if history { 19 } else { 14 },
        scale,
        0xf6f1ed,
        alignment | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    if focused {
        let mut edge = item.rcItem;
        edge.left += 2;
        edge.top += 2;
        edge.right -= 2;
        edge.bottom -= 2;
        DrawFocusRect(item.hDC, &edge);
    }
}

unsafe fn fill(dc: HDC, bounds: RECT, color: u32) {
    let brush = CreateSolidBrush(color);
    if !brush.is_null() {
        FillRect(dc, &bounds, brush);
        DeleteObject(brush);
    }
}

unsafe fn write_text(
    dc: HDC,
    text: *const u16,
    rect: &mut RECT,
    size: i32,
    scale: f64,
    color: u32,
    flags: u32,
) {
    let font = CreateFontW(
        -pixels(size, scale),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI"),
    );
    let previous = if font.is_null() {
        null_mut()
    } else {
        SelectObject(dc, font)
    };
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    DrawTextW(dc, text, -1, rect, flags);
    if !font.is_null() {
        SelectObject(dc, previous);
        DeleteObject(font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WS_OVERLAPPED};

    #[test]
    fn viewport_reserves_only_the_scaled_sidebar_and_recovers_the_full_width() {
        let size = PhysicalSize::new(1060, 720);
        for (scale, width) in [(1.0, 136), (1.25, 170), (1.5, 204), (2.0, 272)] {
            let actual = viewport(size, scale, true);
            assert_eq!(actual.position.to_physical::<u32>(scale).x, width);
            assert_eq!(
                actual.size.to_physical::<u32>(scale),
                PhysicalSize::new(1060 - width, 720)
            );
        }
        assert_eq!(
            viewport(size, 2.0, false).size.to_physical::<u32>(2.0),
            size
        );
        assert_eq!(
            viewport(PhysicalSize::new(1, 0), 2.0, true)
                .size
                .to_physical::<u32>(2.0)
                .width,
            1
        );
    }

    #[test]
    fn actual_native_controls_route_notifications_and_resize() {
        unsafe {
            // This test owns an invisible native window. It sends messages only
            // to its own controls and has no WebView or network activity.
            let parent = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Sidebar test"),
                WS_OVERLAPPED,
                0,
                0,
                640,
                480,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            assert!(!parent.is_null());
            struct TestWindow(HWND);
            impl Drop for TestWindow {
                fn drop(&mut self) {
                    unsafe {
                        DestroyWindow(self.0);
                    }
                }
            }
            let _window = TestWindow(parent);
            let received = Rc::new(RefCell::new(Vec::new()));
            let captured = received.clone();
            let sidebar =
                Sidebar::create(parent, move |action| captured.borrow_mut().push(action)).unwrap();
            let panel = sidebar.0 as HWND;
            for button in &BUTTONS {
                let control = GetDlgItem(panel, i32::from(button.id));
                assert!(!control.is_null());
                SendMessageW(panel, WM_COMMAND, button.id as usize, control as isize);
            }
            SendMessageW(panel, WM_COMMAND, 202, 0);
            assert_eq!(
                *received.borrow(),
                [
                    Action::Back,
                    Action::Forward,
                    Action::Home,
                    Action::Feed,
                    Action::Library
                ]
            );

            for (factor, width, height, control_width) in
                [(1.0, 136, 480, 116), (1.5, 204, 610, 174)]
            {
                sidebar.resize(PhysicalSize::new(800, height), factor);
                let mut bounds = RECT::default();
                GetClientRect(panel, &mut bounds);
                assert_eq!((bounds.right, bounds.bottom), (width, height as i32));
                GetClientRect(GetDlgItem(panel, 204), &mut bounds);
                assert_eq!(bounds.right, control_width);
            }
        }
    }
}
