use std::path::PathBuf;

use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0_0};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemAlloc, IPersistFile,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_READWRITE, IPropertyStore, SHGetPropertyStoreFromParsingName,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHCNE_CREATE, SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify,
    SetCurrentProcessExplicitAppUserModelID,
};
use windows::core::{GUID, Interface, PCWSTR, PWSTR};

const APP_USER_MODEL_ID: &str = "BiliMusic.Native";
const SHORTCUT_NAME: &str = "BiliMusic Native.lnk";
const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);

/// 设置进程级 AppUserModelID，让 Windows 11 媒体卡片能识别应用身份。
pub fn init_app_identity() {
    let id_wide = to_wide(APP_USER_MODEL_ID);
    if let Err(err) = unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(id_wide.as_ptr())) } {
        eprintln!("[bili-music] 设置应用标识失败: {err}");
    }
}

/// 在开始菜单创建带 AppUserModelID 的快捷方式，系统据此把媒体卡片解析为友好名称。
pub(super) fn ensure_start_menu_shortcut() {
    if let Err(err) = create_start_menu_shortcut() {
        eprintln!("[bili-music] 注册应用快捷方式失败: {err}");
    }
}

fn create_start_menu_shortcut() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| format!("获取程序路径失败: {err}"))?;
    let programs = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "缺少 APPDATA 环境变量".to_string())?
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs");
    std::fs::create_dir_all(&programs).map_err(|err| format!("创建开始菜单目录失败: {err}"))?;
    let shortcut = programs.join(SHORTCUT_NAME);
    let exe_wide = to_wide(exe.as_os_str());
    let shortcut_wide = to_wide(shortcut.as_os_str());
    let name_wide = to_wide("BiliMusic Native");
    let icon_wide = match crate::app_icon::write_shortcut_icon() {
        Ok(path) => Some(to_wide(path.as_os_str())),
        Err(err) => {
            eprintln!("[bili-music] 写入快捷方式图标失败: {err}");
            None
        }
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
            .map_err(|err| format!("创建快捷方式对象失败: {err}"))?;
        link.SetPath(PCWSTR(exe_wide.as_ptr()))
            .map_err(|err| format!("设置快捷方式目标失败: {err}"))?;
        link.SetDescription(PCWSTR(name_wide.as_ptr()))
            .map_err(|err| format!("设置快捷方式描述失败: {err}"))?;
        if let Some(icon_wide) = icon_wide.as_deref()
            && let Err(err) = link.SetIconLocation(PCWSTR(icon_wide.as_ptr()), 0)
        {
            eprintln!("[bili-music] 设置快捷方式图标失败: {err}");
        }
        let persist: IPersistFile = link
            .cast()
            .map_err(|err| format!("获取快捷方式持久化接口失败: {err}"))?;
        persist
            .Save(PCWSTR(shortcut_wide.as_ptr()), true)
            .map_err(|err| format!("保存快捷方式失败: {err}"))?;

        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(PCWSTR(shortcut_wide.as_ptr()), None, GPS_READWRITE)
                .map_err(|err| format!("打开快捷方式属性失败: {err}"))?;
        let id_wide = to_wide(APP_USER_MODEL_ID);
        let id_ptr = CoTaskMemAlloc(id_wide.len() * 2) as *mut u16;
        if id_ptr.is_null() {
            return Err("分配应用标识内存失败".to_string());
        }
        std::ptr::copy_nonoverlapping(id_wide.as_ptr(), id_ptr, id_wide.len());
        // 该字符串指针可能由 Shell 保留/释放，必须用 CoTaskMemAlloc 分配且不能由 Rust 释放。
        let mut inner = PROPVARIANT_0_0 {
            vt: VT_LPWSTR,
            ..Default::default()
        };
        inner.Anonymous.pwszVal = PWSTR(id_ptr);
        let mut value = PROPVARIANT::default();
        value.Anonymous.Anonymous = std::mem::ManuallyDrop::new(inner);
        store
            .SetValue(&PKEY_AppUserModel_ID, &value)
            .map_err(|err| format!("写入应用标识失败: {err}"))?;

        store
            .Commit()
            .map_err(|err| format!("提交快捷方式属性失败: {err}"))?;

        SHChangeNotify(
            SHCNE_CREATE,
            SHCNF_PATHW | SHCNF_FLUSH,
            Some(shortcut_wide.as_ptr() as *const std::ffi::c_void),
            None,
        );
    }
    Ok(())
}

fn to_wide(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value
        .as_ref()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
