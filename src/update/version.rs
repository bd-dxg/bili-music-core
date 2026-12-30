//! 版本号解析与比较：只处理三段式版本号，不引入 semver 依赖。
//!
//! 带预发布后缀（如 `-beta`）的版本视为小于同号正式版，避免测试包被推给正式版。

/// 解析后的版本号。不派生 `Ord`：预发布版的大小关系由 `is_newer_than` 定义，
/// 避免调用方误用排序运算符得到相反结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// 是否带预发布后缀。
    pub pre: bool,
}

impl Version {
    /// 解析 `1.2.3` 或 `1.2.3-beta.1`，缺段按 0 补；非法返回 None。
    pub fn parse(input: &str) -> Option<Self> {
        let text = input.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, suffix)) if !suffix.is_empty() => (core, true),
            Some(_) => return None,
            None => (text, false),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// 当前版本是否比 `current` 新。
    /// 同号带预发布后缀不算更新。
    pub fn is_newer_than(&self, current: &Self) -> bool {
        let remote = (self.major, self.minor, self.patch);
        let local = (current.major, current.minor, current.patch);
        if remote != local {
            return remote > local;
        }
        !self.pre && current.pre
    }
}

/// 当前运行版本（取自 Cargo 包版本）。
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: false,
    })
}
