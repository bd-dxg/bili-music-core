use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    VIRTUAL_KEY, VK_H, VK_LEFT, VK_P, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_HOTKEY,
    WM_POWERBROADCAST, WM_SETTINGCHANGE, WNDCLASSEXW,
};
use windows::core::w;

use super::types::{GlobalHotKey, PlatformEvent};

pub(super) type EventHandler = Arc<dyn Fn(PlatformEvent) + Send + Sync>;

const PBT_APMSUSPEND: u32 = 4;
const PBT_APMRESUMESUSPEND: u32 = 7;
const PBT_APMRESUMEAUTOMATIC: u32 = 18;

const HOTKEY_PLAY_PAUSE: i32 = 1;
const HOTKEY_PREVIOUS: i32 = 2;
const HOTKEY_NEXT: i32 = 3;
const HOTKEY_TOGGLE_WINDOW: i32 = 4;
const HOTKEY_MODIFIERS: HOT_KEY_MODIFIERS =
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);

/// 默认全局热键表：Ctrl+Alt+P/←/→ 控制播放，Ctrl+Alt+H 切换主窗口显隐。
const HOTKEY_BINDINGS: [(i32, GlobalHotKey, VIRTUAL_KEY); 4] = [
    (HOTKEY_PLAY_PAUSE, GlobalHotKey::PlayPause, VK_P),
    (HOTKEY_PREVIOUS, GlobalHotKey::Previous, VK_LEFT),
    (HOTKEY_NEXT, GlobalHotKey::Next, VK_RIGHT),
    (HOTKEY_TOGGLE_WINDOW, GlobalHotKey::ToggleWindow, VK_H),
];

thread_local! {
    static EVENT_HANDLER: RefCell<Option<EventHandler>> = RefCell::new(None);
}

/// 创建不可见的顶层窗口，用于接收平台消息（全局热键/电源/主题）与为 SMTC 提供 HWND。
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

/// 注册默认全局热键；单个热键被占用时仅记录日志并继续注册其余热键，返回实际注册成功的 id。
pub(super) fn register_hotkeys(hwnd: HWND) -> Vec<i32> {
    let mut registered = Vec::new();
    for (id, hotkey, vk) in HOTKEY_BINDINGS {
        match unsafe { RegisterHotKey(Some(hwnd), id, HOTKEY_MODIFIERS, u32::from(vk.0)) } {
            Ok(()) => registered.push(id),
            Err(err) => eprintln!("[bili-music] 注册全局热键失败（{hotkey:?}），已跳过: {err}"),
        }
    }
    registered
}

/// 退出销毁窗口前注销已注册的全局热键。
pub(super) fn unregister_hotkeys(hwnd: HWND, registered: &[i32]) {
    for &id in registered {
        if let Err(err) = unsafe { UnregisterHotKey(Some(hwnd), id) } {
            eprintln!("[bili-music] 注销全局热键失败（id={id}）: {err}");
        }
    }
}

fn hotkey_event(id: i32) -> Option<PlatformEvent> {
    HOTKEY_BINDINGS
        .iter()
        .find(|(hotkey_id, _, _)| *hotkey_id == id)
        .map(|(_, hotkey, _)| PlatformEvent::GlobalHotKey(*hotkey))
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
    if msg == WM_HOTKEY {
        if let Some(event) = hotkey_event(wparam.0 as i32) {
            dispatch(event);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_ids_map_to_expected_events() {
        assert_eq!(
            hotkey_event(HOTKEY_PLAY_PAUSE),
            Some(PlatformEvent::GlobalHotKey(GlobalHotKey::PlayPause))
        );
        assert_eq!(
            hotkey_event(HOTKEY_PREVIOUS),
            Some(PlatformEvent::GlobalHotKey(GlobalHotKey::Previous))
        );
        assert_eq!(
            hotkey_event(HOTKEY_NEXT),
            Some(PlatformEvent::GlobalHotKey(GlobalHotKey::Next))
        );
        assert_eq!(
            hotkey_event(HOTKEY_TOGGLE_WINDOW),
            Some(PlatformEvent::GlobalHotKey(GlobalHotKey::ToggleWindow))
        );
        assert_eq!(hotkey_event(0), None);
        assert_eq!(hotkey_event(99), None);
    }

    #[test]
    fn default_hotkeys_match_confirmed_combinations() {
        assert_eq!(
            HOTKEY_MODIFIERS.0,
            MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0
        );
        let vk_for = |hotkey: GlobalHotKey| {
            HOTKEY_BINDINGS
                .iter()
                .find(|(_, bound, _)| *bound == hotkey)
                .map(|(_, _, vk)| *vk)
        };
        assert_eq!(vk_for(GlobalHotKey::PlayPause), Some(VK_P));
        assert_eq!(vk_for(GlobalHotKey::Previous), Some(VK_LEFT));
        assert_eq!(vk_for(GlobalHotKey::Next), Some(VK_RIGHT));
        assert_eq!(vk_for(GlobalHotKey::ToggleWindow), Some(VK_H));
    }

    #[test]
    fn hotkey_bindings_are_unique() {
        for (index, (id, _, vk)) in HOTKEY_BINDINGS.iter().enumerate() {
            for (other_id, _, other_vk) in HOTKEY_BINDINGS.iter().skip(index + 1) {
                assert_ne!(id, other_id, "热键 id 不能重复");
                assert_ne!(vk, other_vk, "热键按键不能重复");
            }
        }
        assert_ne!(HOTKEY_MODIFIERS.0 & MOD_ALT.0, 0);
        assert_ne!(HOTKEY_MODIFIERS.0 & MOD_CONTROL.0, 0);
        assert_ne!(HOTKEY_MODIFIERS.0 & MOD_NOREPEAT.0, 0);
    }
}
