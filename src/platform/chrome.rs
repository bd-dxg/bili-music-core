use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::BOOL;

thread_local! {
    static MAIN_WINDOW: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
}

unsafe extern "system" fn find_visible_main_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid as isize != lparam.0 || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return BOOL(1);
    }
    let mut title = [0u16; 64];
    let len = unsafe { GetWindowTextW(hwnd, &mut title) };
    if len <= 0 {
        return BOOL(1);
    }
    MAIN_WINDOW.with(|cell| cell.set(Some(hwnd)));
    BOOL(0)
}

/// 按进程 id、可见性与非空标题查找本进程的主窗口。
pub(crate) fn find_main_window() -> Option<HWND> {
    let pid = unsafe { GetCurrentProcessId() };
    let _ = unsafe { EnumWindows(Some(find_visible_main_window), LPARAM(pid as isize)) };
    MAIN_WINDOW.with(|cell| cell.take())
}

/// 为无边框主窗口启用 Windows 11 原生圆角；返回 true 表示已处理或无需重试。
pub fn apply_rounded_corners() -> bool {
    let Some(hwnd) = find_main_window() else {
        return false;
    };
    let rounded = DWMWCP_ROUND;
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const rounded).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };
    if let Err(err) = result {
        eprintln!("[bili-music] 设置窗口圆角失败: {err}");
    }
    true
}
