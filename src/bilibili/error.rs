//! B 站客户端错误类型：所有对外错误都映射成简短中文提示，不含 Cookie 或签名 URL。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BilibiliError {
    InvalidBvid,
    InvalidInput(String),
    Http(u16),
    Network(String),
    Api { code: i64, message: String },
    AccessRestricted,
    PreviewOnly,
    NoSupportedAudio(String),
    Parse(String),
}

impl std::fmt::Display for BilibiliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBvid => write!(f, "无效的 BV 号"),
            Self::InvalidInput(msg) => write!(f, "无效输入: {msg}"),
            Self::Http(status) => write!(f, "B 站接口返回 HTTP {status}"),
            Self::Network(msg) => write!(f, "B 站接口网络错误: {msg}"),
            Self::Api { code, message } => write!(f, "B 站接口错误 {code}: {message}"),
            Self::AccessRestricted => write!(f, "该音源受访问权限限制"),
            Self::PreviewOnly => write!(f, "仅提供试看片段，拒绝播放"),
            Self::NoSupportedAudio(detail) => write!(f, "没有 Symphonia 可解码的音轨: {detail}"),
            Self::Parse(msg) => write!(f, "解析 B 站响应失败: {msg}"),
        }
    }
}

/// BV 号格式校验：12 位、以 `BV` 开头、其余为 ASCII 字母数字。
pub fn valid_bvid(value: &str) -> bool {
    value.len() == 12
        && value.starts_with("BV")
        && value[2..].chars().all(|c| c.is_ascii_alphanumeric())
}
