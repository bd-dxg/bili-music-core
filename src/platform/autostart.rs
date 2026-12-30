use std::path::Path;

/// 开机启动命令行值：exe 路径加双引号以兼容含空格的安装路径。
pub(crate) fn command_value(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| format!("获取程序路径失败: {err}"))?;
    apply_registry(enabled, &exe)
}

#[cfg(windows)]
fn apply_registry(enabled: bool, exe: &Path) -> Result<(), String> {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
    };
    use windows::core::{PCWSTR, w};

    let mut key = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("打开开机启动注册表项失败: {status:?}"));
    }
    let result = if enabled {
        let wide = to_wide(&command_value(exe));
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        unsafe {
            RegSetValueExW(key, w!("bili-music-core"), Some(0), REG_SZ, Some(bytes))
        }
        .ok()
        .map_err(|err| format!("写入开机启动项失败: {err}"))
    } else {
        let status = unsafe { RegDeleteValueW(key, w!("bili-music-core")) };
        if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("删除开机启动项失败: {status:?}"))
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

#[cfg(windows)]
fn to_wide(value: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    wide
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_value_quotes_exe_path() {
        let value = command_value(Path::new("C:\\Program Files\\bili-music-core\\bili-music-core.exe"));
        assert_eq!(
            value,
            "\"C:\\Program Files\\bili-music-core\\bili-music-core.exe\""
        );
    }
}
