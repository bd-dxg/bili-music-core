use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST,
    WM_SETTINGCHANGE, WNDCLASSEXW,
};
use windows::core::w;

use super::types::PlatformEvent;

pub(super) type EventHandler = Arc<dyn Fn(PlatformEvent) + Send + Sync>;

const PBT_APMSUSPEND: u32 = 4;
const PBT_APMRESUMESUSPEND: u32 = 7;
const PBT_APMRESUMEAUTOMATIC: u32 = 18;

thread_local! {
    static EVENT_HANDLER: RefCell<Option<EventHandler>> = RefCell::new(None);
}

/// 创建不可见的顶层窗口，用于接收 WM_POWERBROADCAST 与为 SMTC 提供 HWND。
pub(super) fn create_window(on_event: EventHandler) -> Result<HWND, String> {
    EVENT_HANDLER.with(|cell| {
        *cell.borrow_mut() = Some(on_event);
    });
    let module =
        unsafe { GetModuleHandleW(None) }.map_err(|err| format!("获取模块句柄失败: {err}"))?;
    let hinstance = HINSTANCE(module.0);
    let class_name = w!("BiliMusicPlatformWindow");
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&window_class);
    }
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("BiliMusic Native Platform"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("创建平台隐藏窗口失败: {err}"))
}

pub(super) fn pump_messages() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub(super) fn clear_handler() {
    EVENT_HANDLER.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

fn dispatch(event: PlatformEvent) {
    EVENT_HANDLER.with(|cell| {
        if let Ok(handler) = cell.try_borrow()
            && let Some(handler) = handler.as_ref()
        {
            handler(event);
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_POWERBROADCAST {
        let event = match wparam.0 as u32 {
            PBT_APMSUSPEND => Some(PlatformEvent::Suspend),
            PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => Some(PlatformEvent::Resume),
            _ => None,
        };
        if let Some(event) = event {
            dispatch(event);
        }
        return LRESULT(1);
    }
    if msg == WM_SETTINGCHANGE {
        dispatch(PlatformEvent::ThemeChanged(
            super::theme::system_uses_light_theme(),
        ));
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
