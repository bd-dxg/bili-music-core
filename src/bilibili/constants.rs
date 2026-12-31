//! B 站请求的通用常量：UA 与站点 Origin/Referer。
//!
//! 这些值被 HTTP 客户端、音轨选择与搜索共用，单独放一个模块，
//! 避免 `audio` / `search` 反向依赖 `client`。

/// 桌面 Chrome UA：B 站部分接口会按 UA 决定返回内容，必须固定成常见浏览器值。
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// 站点首页，用作 Referer；CDN 下载音轨时也要求带这个 Referer。
pub const WEB_ORIGIN: &str = "https://www.bilibili.com/";

/// 站点 Origin 头，与 Referer 同源。
pub const WEB_ORIGIN_BARE: &str = "https://www.bilibili.com";
