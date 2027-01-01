use crate::bilibili::error::valid_bvid;

const SHORT_HOSTS: [&str; 2] = ["b23.tv", "bili2233.cn"];
const VIDEO_HOSTS: [&str; 3] = ["www.bilibili.com", "bilibili.com", "m.bilibili.com"];

/// 搜索输入分类：关键词、BV 号、B 站视频链接或短链，或可直接展示的中文错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoInput {
    Keyword(String),
    /// 仅 BV 号（无 p 参数）：多 P 视频需要展开成多首供用户选择。
    Bvid(String),
    /// 带 `p=` 参数的链接：直接定位到某个分 P。
    BvidPage { bvid: String, page: u32 },
    ShortLink(String),
    Invalid(String),
}

pub fn parse_video_input(input: &str) -> VideoInput {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return VideoInput::Invalid("请输入关键词、BV 号或视频链接".to_string());
    }
    if valid_bvid(trimmed) {
        return VideoInput::Bvid(trimmed.to_string());
    }

    let urls = extract_urls(trimmed);
    if !urls.is_empty() {
        for raw in &urls {
            let Ok(url) = reqwest::Url::parse(raw) else {
                continue;
            };
            if !matches!(url.scheme(), "http" | "https") {
                continue;
            }
            let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
                continue;
            };
            if is_short_host(&host) {
                return VideoInput::ShortLink(raw.clone());
            }
            if is_video_host(&host)
                && let Some(bvid) = bvid_from_url(raw)
            {
                return match page_from_url(raw) {
                    Some(page) => VideoInput::BvidPage { bvid, page },
                    None => VideoInput::Bvid(bvid),
                };
            }
        }
        if urls.iter().any(|raw| is_bilibili_url(raw)) {
            return VideoInput::Invalid("没有在该 B 站链接中找到 BV 号".to_string());
        }
        return VideoInput::Invalid("仅支持 B 站视频链接或 BV 号".to_string());
    }

    if let Some(bvid) = extract_bvid_from_text(trimmed) {
        return VideoInput::Bvid(bvid);
    }
    let looks_like_bv = trimmed.starts_with("BV")
        && (trimmed.len() == 12
            || (trimmed.len() <= 16 && trimmed.chars().all(|c| c.is_ascii_alphanumeric())));
    if looks_like_bv {
        return VideoInput::Invalid("无效的 BV 号".to_string());
    }
    if trimmed.contains("bilibili.com") || trimmed.contains("b23.tv") {
        return VideoInput::Invalid("无法识别的 B 站视频链接".to_string());
    }
    VideoInput::Keyword(trimmed.to_string())
}

/// 拼接 B 站视频播放页地址；带分 P 序号时附加 `?p=N` 定位到对应分 P。
/// 仅接受合法 BV 号，其他输入返回 `None`。
pub fn watch_url(bvid: &str, page: Option<u32>) -> Option<String> {
    if !valid_bvid(bvid) {
        return None;
    }
    match page.filter(|page| *page > 0) {
        Some(page) => Some(format!("https://www.bilibili.com/video/{bvid}?p={page}")),
        None => Some(format!("https://www.bilibili.com/video/{bvid}")),
    }
}

fn is_short_host(host: &str) -> bool {
    SHORT_HOSTS.contains(&host)
}

/// 从 B 站视频链接的 `p` 查询参数读取分 P 序号（1 起）。
/// 非正整数、或链接不带 `p` 时返回 `None`。
pub fn page_from_url(raw: &str) -> Option<u32> {
    let url = reqwest::Url::parse(raw).ok()?;
    url.query_pairs()
        .find(|(key, _)| key == "p")
        .and_then(|(_, value)| value.trim().parse::<u32>().ok())
        .filter(|page| *page > 0)
}

fn is_video_host(host: &str) -> bool {
    VIDEO_HOSTS.contains(&host)
}

fn is_bilibili_url(raw: &str) -> bool {
    reqwest::Url::parse(raw)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|host| is_short_host(&host) || is_video_host(&host))
}

pub(crate) fn is_allowed_bilibili_link(url: &reqwest::Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    url.host_str()
        .map(str::to_ascii_lowercase)
        .is_some_and(|host| is_short_host(&host) || is_video_host(&host))
}

/// 从 B 站视频链接中提取 BV 号（仅接受 B 站视频域名）。
pub fn bvid_from_url(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if !is_video_host(&host) {
        return None;
    }
    for segment in url.path_segments()? {
        if valid_bvid(segment) {
            return Some(segment.to_string());
        }
    }
    extract_bvid_from_text(url.path())
}

/// 从任意文本（如分享文案）中提取合法的 12 位 BV 号。
pub fn extract_bvid_from_text(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 12 <= bytes.len() {
        if &bytes[index..index + 2] == b"BV"
            && bytes[index + 2..index + 12]
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            let candidate = std::str::from_utf8(&bytes[index..index + 12]).ok()?;
            if valid_bvid(candidate) {
                return Some(candidate.to_string());
            }
        }
        let ch = text[index..].chars().next()?;
        index += ch.len_utf8();
    }
    None
}

/// 提取文本中出现的 http(s) URL 片段。
fn extract_urls(input: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = input;
    while let Some(pos) = rest.find("http") {
        let tail = &rest[pos..];
        if !(tail.starts_with("https://") || tail.starts_with("http://")) {
            rest = &tail[4..];
            continue;
        }
        let end = tail
            .find(|c: char| !c.is_ascii_graphic())
            .unwrap_or(tail.len());
        let raw = tail[..end].trim_end_matches([')', ']', '>', ',', ';', '.']);
        if let Ok(url) = reqwest::Url::parse(raw)
            && matches!(url.scheme(), "http" | "https")
        {
            urls.push(raw.to_string());
        }
        rest = &tail[end..];
        if rest.is_empty() {
            break;
        }
    }
    urls
}

/// 去掉分 P 标题前的序号前缀（`7.年少有为`、`07、年少有为`、`12 年少有为` → `年少有为`）。
/// 仅当数字后紧跟分隔符或空白时才剥离，避免误伤 `2002年的第一场雪` 这类本身以数字开头的标题。
pub fn clean_page_title(raw: &str) -> String {
    let trimmed = raw.trim();
    let digits_end = trimmed
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(i, _)| i)
        .unwrap_or(trimmed.len());
    if digits_end == 0 || digits_end == trimmed.len() {
        return trimmed.to_string();
    }
    let after_digits = &trimmed[digits_end..];
    let has_separator = after_digits.starts_with(|c: char| {
        c.is_whitespace() || matches!(c, '.' | '、' | '．' | ',' | '，' | ')' | '）' | '-' | '_')
    });
    if !has_separator {
        return trimmed.to_string();
    }
    let stripped = after_digits
        .trim_start()
        .trim_start_matches(['.', '、', '．', ',', '，', ')', '）', '-', '_'])
        .trim_start();
    if stripped.is_empty() {
        trimmed.to_string()
    } else {
        stripped.to_string()
    }
}

/// 去除搜索结果标题中的高亮 HTML 标签并还原常见实体；未闭合的 `<` 保留原字符。
pub fn clean_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('>') {
            Some(end) => rest = &after[end + 1..],
            None => {
                out.push('<');
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

/// 规范化封面地址：补全协议并仅保留无凭据的 HTTPS 地址。
pub fn normalize_cover(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let candidate = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };
    match reqwest::Url::parse(&candidate) {
        Ok(url)
            if url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none() =>
        {
            candidate
        }
        _ => String::new(),
    }
}

/// 解析搜索接口的时长字段（"mm:ss"、"h:mm:ss" 或纯秒数）。
pub fn parse_duration_text(text: &str) -> i64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if !trimmed.contains(':') {
        return trimmed.parse::<i64>().unwrap_or(0);
    }
    let mut total = 0i64;
    for part in trimmed.split(':') {
        let seconds = part.trim().parse::<i64>().unwrap_or(0);
        total = total.saturating_mul(60).saturating_add(seconds);
    }
    total
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
