//! 自动更新模式：对应设置表中的 `update_mode` 值。

/// 自动更新模式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpdateMode {
    /// 关闭自动检查与下载，界面禁用检查按钮。
    Off,
    /// 启动/手动检查后仅提示有新版本，不自动下载。
    Notify,
    /// 检查到新版本后后台静默下载并暂存，退出时安装、下次启动生效（默认）。
    #[default]
    Silent,
}

impl UpdateMode {
    /// 解析设置值；未知值返回 None。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "off" => Some(Self::Off),
            "notify" => Some(Self::Notify),
            "silent" => Some(Self::Silent),
            _ => None,
        }
    }

    /// 写入设置表的字符串值。
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Notify => "notify",
            Self::Silent => "silent",
        }
    }
}
