use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(windows)]
use std::cell::Cell;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

const WINDOW_ICON_SIZE: u32 = 64;
const TRAY_ICON_SIZE: u32 = 32;
const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");
const TRAY_ICON_RGBA: &[u8] = include_bytes!("../assets/icon-32.rgba");
const SHORTCUT_ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");

pub fn window_icon() -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(
        WINDOW_ICON_SIZE,
        WINDOW_ICON_SIZE,
    );
    buffer
        .make_mut_bytes()
        .copy_from_slice(WINDOW_ICON_RGBA);
    slint::Image::from_rgba8(buffer)
}

pub fn tray_icon() -> Result<tray_icon::Icon, String> {
    tray_icon::Icon::from_rgba(
        TRAY_ICON_RGBA.to_vec(),
        TRAY_ICON_SIZE,
        TRAY_ICON_SIZE,
    )
    .map_err(|err| format!("创建托盘图标失败: {err}"))
}

/// 将多尺寸 ICO 写入本地应用数据目录，供开始菜单快捷方式引用。
pub fn write_shortcut_icon() -> Result<PathBuf, String> {
    SHORTCUT_ICON_PATH
        .get_or_init(write_shortcut_icon_once)
        .clone()
}

fn write_shortcut_icon_once() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "缺少 LOCALAPPDATA 环境变量".to_string())?;
    let dir = base.join("BiliMusicNative");
    std::fs::create_dir_all(&dir).map_err(|err| format!("创建图标目录失败: {err}"))?;
    let path = dir.join("app.ico");
    let needs_write = match std::fs::read(&path) {
        Ok(existing) => existing != SHORTCUT_ICON_ICO,
        Err(_) => true,
    };
    if needs_write {
        std::fs::write(&path, SHORTCUT_ICON_ICO).map_err(|err| format!("写入图标失败: {err}"))?;
    }
    Ok(path)
}

static SHORTCUT_ICON_PATH: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// Slint 只设置小图标；额外为主窗口设置大图标，供任务栏与 Alt+Tab 使用。
/// 返回 true 表示处理完成（已设置或无需重试），false 表示窗口尚未就绪。
#[cfg(windows)]
pub fn apply_taskbar_icon() -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, ICON_BIG, IMAGE_ICON, IsWindowVisible,
        LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadImageW, SendMessageW, WM_SETICON,
    };
    use windows::core::{BOOL, PCWSTR};

    thread_local! {
        static FOUND_WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    }
    unsafe extern "system" fn find_visible_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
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
        FOUND_WINDOW.with(|cell| cell.set(Some(hwnd)));
        BOOL(0)
    }

    let path = match write_shortcut_icon() {
        Ok(path) => path,
        Err(err) => {
            eprintln!("[bili-music] 加载任务栏图标失败: {err}");
            return true;
        }
    };
    let mut path_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let pid = unsafe { GetCurrentProcessId() };
    let _ = unsafe { EnumWindows(Some(find_visible_window), LPARAM(pid as isize)) };
    let Some(hwnd) = FOUND_WINDOW.with(|cell| cell.take()) else {
        return false;
    };
    let hicon = match unsafe {
        LoadImageW(
            None,
            PCWSTR(path_wide.as_mut_ptr()),
            IMAGE_ICON,
            0,
            0,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        )
    } {
        Ok(icon) => icon,
        Err(err) => {
            eprintln!("[bili-music] 加载任务栏图标失败: {err}");
            return true;
        }
    };
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(hicon.0 as isize)),
        );
    }
    true
}

#[cfg(not(windows))]
pub fn apply_taskbar_icon() -> bool {
    true
}
