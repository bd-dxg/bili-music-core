use crate::MainWindow;
use slint::ComponentHandle;
use std::sync::Arc;
#[cfg(windows)]
use tray_icon::menu::ContextMenu;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// 系统托盘：事件通过 Slint 的事件循环唤醒（事件驱动，无轮询）。
pub struct Tray {
    _tray: TrayIcon,
}

impl Tray {
    pub fn new(ui: &MainWindow) -> Result<Self, String> {
        let menu = Menu::new();
        let show_item = MenuItem::new("显示主窗口", true, None);
        let quit_item = MenuItem::new("退出", true, None);
        menu.append_items(&[&show_item, &quit_item])
            .map_err(|e| format!("创建托盘菜单失败: {e}"))?;

        #[derive(Clone, Copy)]
        enum TrayCommand {
            Show,
            Quit,
        }

        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();

        let ui_weak = ui.as_weak();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let command = if event.id == show_id {
                Some(TrayCommand::Show)
            } else if event.id == quit_id {
                Some(TrayCommand::Quit)
            } else {
                None
            };
            let Some(command) = command else { return };
            let weak = ui_weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    match command {
                        TrayCommand::Show => show_main_window(&ui),
                        TrayCommand::Quit => ui.invoke_quit_app(),
                    }
                }
            });
        })));

        #[cfg(windows)]
        let menu_handle = menu.clone();

        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("bili-music-core")
            .with_icon(crate::app_icon::tray_icon()?);
        #[cfg(windows)]
        let builder = builder.with_menu_on_right_click(false);
        let tray = builder
            .build()
            .map_err(|e| format!("创建托盘图标失败: {e}"))?;

        #[cfg(windows)]
        {
            let ui_weak = ui.as_weak();
            let hwnd = tray.window_handle() as isize;
            let hmenu = menu_handle.hpopupmenu();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => {
                    let weak = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak.upgrade() {
                            show_main_window(&ui);
                        }
                    });
                }
                TrayIconEvent::Click {
                    button: MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    ..
                } => show_tray_menu(hwnd, hmenu),
                _ => {}
            }));
        }

        #[cfg(not(windows))]
        {
            let ui_weak = ui.as_weak();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let weak = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak.upgrade() {
                            show_main_window(&ui);
                        }
                    });
                }
            }));
        }

        Ok(Self { _tray: tray })
    }
}

/// Windows 下自行弹出托盘菜单：锚定到工作区边缘（任务栏上方），避免菜单遮挡任务栏。
#[cfg(windows)]
fn show_tray_menu(hwnd: isize, hmenu: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, HMENU, PostMessageW, SetForegroundWindow, TrackPopupMenu, WM_NULL,
    };

    let hwnd = HWND(hwnd as _);
    let hmenu = HMENU(hmenu as _);
    let mut cursor = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor);
    }
    let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (flags, x, y) = if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        popup_anchor(info.rcWork, info.rcMonitor, cursor)
    } else {
        fallback_anchor(cursor)
    };
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(hmenu, flags, x, y, Some(0), hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }
}

#[cfg(windows)]
type PopupAnchor = (
    windows::Win32::UI::WindowsAndMessaging::TRACK_POPUP_MENU_FLAGS,
    i32,
    i32,
);

#[cfg(windows)]
fn popup_anchor(
    work: windows::Win32::Foundation::RECT,
    monitor: windows::Win32::Foundation::RECT,
    cursor: windows::Win32::Foundation::POINT,
) -> PopupAnchor {
    use windows::Win32::UI::WindowsAndMessaging::{
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTALIGN, TPM_TOPALIGN, TPM_VCENTERALIGN,
    };

    if work.bottom < monitor.bottom {
        (TPM_BOTTOMALIGN | TPM_LEFTALIGN, cursor.x, work.bottom)
    } else if work.top > monitor.top {
        (TPM_TOPALIGN | TPM_LEFTALIGN, cursor.x, work.top)
    } else if work.left > monitor.left {
        (TPM_LEFTALIGN | TPM_VCENTERALIGN, work.left, cursor.y)
    } else if work.right < monitor.right {
        (TPM_RIGHTALIGN | TPM_VCENTERALIGN, work.right, cursor.y)
    } else {
        fallback_anchor(cursor)
    }
}

#[cfg(windows)]
fn fallback_anchor(cursor: windows::Win32::Foundation::POINT) -> PopupAnchor {
    use windows::Win32::UI::WindowsAndMessaging::{TPM_BOTTOMALIGN, TPM_LEFTALIGN};

    (TPM_BOTTOMALIGN | TPM_LEFTALIGN, cursor.x, cursor.y)
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTALIGN, TPM_TOPALIGN, TPM_VCENTERALIGN,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn popup_anchor_clears_taskbar_on_each_edge() {
        let monitor = rect(0, 0, 1920, 1080);
        let cursor = POINT { x: 1800, y: 1040 };

        let bottom = popup_anchor(rect(0, 0, 1920, 1032), monitor, cursor);
        assert_eq!(bottom, (TPM_BOTTOMALIGN | TPM_LEFTALIGN, 1800, 1032));

        let top = popup_anchor(rect(0, 48, 1920, 1080), monitor, cursor);
        assert_eq!(top, (TPM_TOPALIGN | TPM_LEFTALIGN, 1800, 48));

        let left = popup_anchor(rect(48, 0, 1920, 1080), monitor, cursor);
        assert_eq!(left, (TPM_LEFTALIGN | TPM_VCENTERALIGN, 48, 1040));

        let right = popup_anchor(rect(0, 0, 1872, 1080), monitor, cursor);
        assert_eq!(right, (TPM_RIGHTALIGN | TPM_VCENTERALIGN, 1872, 1040));
    }

    #[test]
    fn popup_anchor_falls_back_when_work_area_matches_monitor() {
        let monitor = rect(0, 0, 1920, 1080);
        let cursor = POINT { x: 1800, y: 1040 };
        assert_eq!(
            popup_anchor(monitor, monitor, cursor),
            (TPM_BOTTOMALIGN | TPM_LEFTALIGN, 1800, 1040)
        );
    }
}

/// 从托盘恢复主窗口：先解除最小化再显示（关闭窗口隐藏后同样适用）。
pub(crate) fn show_main_window(ui: &MainWindow) {
    ui.window().set_minimized(false);
    let _ = ui.show();
    #[cfg(windows)]
    activate_window(ui);
}

/// 强制把主窗口提到前台：托盘点击时进程不在前台，
/// 必须附加前台线程输入并显式激活，否则 SetForegroundWindow 会被系统忽略。
#[cfg(windows)]
fn activate_window(ui: &MainWindow) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let window_handle = ui.window().window_handle();
    let Ok(raw) = HasWindowHandle::window_handle(&window_handle) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = raw.as_raw() else {
        return;
    };
    let hwnd = HWND(win32.hwnd.get() as *mut _);
    unsafe {
        let cmd = if IsIconic(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(hwnd, cmd);
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if attached {
            let _ = AttachThreadInput(current_thread, foreground_thread, false);
        }
    }
}

/// 全局热键切换主窗口：可见且未最小化时隐藏，否则恢复并显示。
pub(crate) fn toggle_main_window(ui: &MainWindow) {
    let window = ui.window();
    if window.is_visible() && !window.is_minimized() {
        let _ = ui.hide();
    } else {
        show_main_window(ui);
    }
}
