use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};
use windows::core::BOOL;

thread_local! {
    static MAIN_WINDOW: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
}
static CENTERED: AtomicBool = AtomicBool::new(false);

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

/// 将主窗口在所在显示器的工作区（扣除任务栏）内居中，仅执行一次。
fn center_window(hwnd: HWND) {
    if CENTERED.load(Ordering::Relaxed) {
        return;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let work = info.rcWork;
    let x = work.left + ((work.right - work.left) - width) / 2;
    let y = work.top + ((work.bottom - work.top) - height) / 2;
    if unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .is_ok()
    {
        CENTERED.store(true, Ordering::Relaxed);
    }
}

/// 主窗口启动首次居中并启用 Windows 11 原生圆角；返回 true 表示已处理或无需重试。
pub fn apply_window_chrome() -> bool {
    let Some(hwnd) = find_main_window() else {
        return false;
    };
    center_window(hwnd);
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
