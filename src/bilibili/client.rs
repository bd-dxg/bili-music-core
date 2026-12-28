use crate::audio_core::source::ResolvedAudio;
use crate::bilibili::models::{ApiEnvelope, DashAudio, PlayData, VideoInfo};
use std::collections::HashSet;
use std::time::Duration;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const WEB_ORIGIN: &str = "https://www.bilibili.com/";
const API_ORIGIN: &str = "https://api.bilibili.com";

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

pub fn valid_bvid(value: &str) -> bool {
    value.len() == 12
        && value.starts_with("BV")
        && value[2..].chars().all(|c| c.is_ascii_alphanumeric())
}

fn valid_https_url(raw: &str) -> bool {
    reqwest::Url::parse(raw).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// 从 playurl 的 dash.audio 中选择 Symphonia 可解码的 AAC-LC（mp4a.40.2）音轨；
/// 跳过 HE-AAC（mp4a.40.5，Symphonia 0.6 不支持）。
pub fn select_aac_lc(audio: &[DashAudio]) -> Result<ResolvedAudio, BilibiliError> {
    let mut codecs_seen: Vec<String> = Vec::new();
    let mut candidates: Vec<&DashAudio> = Vec::new();
    for track in audio {
        if !codecs_seen.iter().any(|c| c == &track.codecs) {
            codecs_seen.push(track.codecs.clone());
        }
        if track.codecs.eq_ignore_ascii_case("mp4a.40.2")
            && !track.main_url().is_empty()
            && valid_https_url(track.main_url())
        {
            candidates.push(track);
        }
    }
    let Some(best) = candidates.into_iter().max_by_key(|track| track.bandwidth) else {
        let detail = if codecs_seen.is_empty() {
            "音轨列表为空".to_string()
        } else {
            format!("仅包含不受支持的编码: {}", codecs_seen.join(", "))
        };
        return Err(BilibiliError::NoSupportedAudio(detail));
    };

    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for raw in std::iter::once(best.main_url()).chain(best.backups().iter().map(String::as_str)) {
        if valid_https_url(raw) && seen.insert(raw.to_string()) {
            urls.push(raw.to_string());
        }
    }
    if urls.is_empty() {
        return Err(BilibiliError::NoSupportedAudio(
            "音轨地址无效或不是 HTTPS".to_string(),
        ));
    }
    Ok(ResolvedAudio {
        urls,
        headers: vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Referer".into(), WEB_ORIGIN.into()),
            ("Origin".into(), "https://www.bilibili.com".into()),
        ],
        ..ResolvedAudio::default()
    })
}

/// B 站客户端：负责 video/view 与 playurl 请求，不长期保存播放 URL。
pub struct BilibiliClient {
    client: reqwest::Client,
    cookie: Option<String>,
    guest_cookie: std::sync::Mutex<Option<String>>,
}

impl BilibiliClient {
    pub fn new(cookie: Option<String>) -> Result<Self, BilibiliError> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("application/json, text/plain, */*"),
        );
        headers.insert(
            reqwest::header::ACCEPT_LANGUAGE,
            reqwest::header::HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8"),
        );
        headers.insert(
            reqwest::header::ORIGIN,
            reqwest::header::HeaderValue::from_static("https://www.bilibili.com"),
        );
        headers.insert(
            reqwest::header::REFERER,
            reqwest::header::HeaderValue::from_static(WEB_ORIGIN),
        );
        headers.insert(
            reqwest::header::USER_AGENT,
            reqwest::header::HeaderValue::from_static(USER_AGENT),
        );
        let client = reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| BilibiliError::Network(e.without_url().to_string()))?;
        Ok(Self {
            client,
            cookie,
            guest_cookie: std::sync::Mutex::new(None),
        })
    }

    pub(super) fn http(&self) -> &reqwest::Client {
        &self.client
    }

    pub(super) fn guest_cookie(&self) -> Option<String> {
        self.guest_cookie
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    pub(super) fn set_guest_cookie(&self, cookie: String) {
        if let Ok(mut guard) = self.guest_cookie.lock() {
            *guard = Some(cookie);
        }
    }

    pub(super) fn get(&self, path_and_query: &str) -> reqwest::RequestBuilder {
        self.get_url(format!("{API_ORIGIN}{path_and_query}"))
    }

    fn get_url(&self, url: impl reqwest::IntoUrl) -> reqwest::RequestBuilder {
        let request = self.client.get(url);
        if let Some(cookie) = &self.cookie {
            return request.header(reqwest::header::COOKIE, cookie);
        }
        if let Some(cookie) = self.guest_cookie() {
            return request.header(reqwest::header::COOKIE, cookie);
        }
        request
    }

    pub(super) async fn get_json<T: for<'de> serde::Deserialize<'de>>(
        &self,
        path_and_query: &str,
    ) -> Result<T, BilibiliError> {
        let response = self
            .get(path_and_query)
            .send()
            .await
            .map_err(|e| BilibiliError::Network(e.without_url().to_string()))?;
        Self::decode_json(response).await
    }

    pub(super) async fn get_json_query<T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, BilibiliError> {
        let mut url = reqwest::Url::parse(&format!("{API_ORIGIN}{path}"))
            .map_err(|e| BilibiliError::Parse(e.to_string()))?;
        for (key, value) in query {
            url.query_pairs_mut().append_pair(key, value);
        }
        let response = self
            .get_url(url)
            .send()
            .await
            .map_err(|e| BilibiliError::Network(e.without_url().to_string()))?;
        Self::decode_json(response).await
    }

    async fn decode_json<T: for<'de> serde::Deserialize<'de>>(
        response: reqwest::Response,
    ) -> Result<T, BilibiliError> {
        let status = response.status();
        if !status.is_success() {
            return Err(BilibiliError::Http(status.as_u16()));
        }
        response.json::<T>().await.map_err(|e| {
            if e.is_decode() {
                BilibiliError::Parse(e.without_url().to_string())
            } else {
                BilibiliError::Network(e.without_url().to_string())
            }
        })
    }

    pub async fn video_info(&self, bvid: &str) -> Result<VideoInfo, BilibiliError> {
        if !valid_bvid(bvid) {
            return Err(BilibiliError::InvalidBvid);
        }
        let envelope: ApiEnvelope<VideoInfo> = self
            .get_json(&format!("/x/web-interface/view?bvid={bvid}"))
            .await?;
        if envelope.code != 0 {
            return Err(BilibiliError::Api {
                code: envelope.code,
                message: envelope.message,
            });
        }
        envelope
            .data
            .ok_or_else(|| BilibiliError::Parse("view 响应缺少 data".into()))
    }

    /// 解析可播放音源；`cid` 为空时取视频第一 P 的 CID。
    pub async fn resolve_audio(
        &self,
        bvid: &str,
        cid: Option<i64>,
    ) -> Result<ResolvedAudio, BilibiliError> {
        if !valid_bvid(bvid) {
            return Err(BilibiliError::InvalidBvid);
        }
        let cid = match cid {
            Some(cid) if cid > 0 => cid,
            Some(_) => return Err(BilibiliError::Parse("无效的 CID".into())),
            None => self.video_info(bvid).await?.cid,
        };
        let path = format!(
            "/x/player/playurl?bvid={bvid}&cid={cid}&qn=80&fnver=0&fnval=1040&fourk=0&voice_balance=1"
        );
        let envelope: ApiEnvelope<PlayData> = self.get_json(&path).await?;
        if envelope.code != 0 {
            let code = envelope.code;
            return Err(if matches!(code, -403 | -10403 | -101) {
                BilibiliError::AccessRestricted
            } else {
                BilibiliError::Api {
                    code,
                    message: envelope.message,
                }
            });
        }
        let play = envelope
            .data
            .ok_or_else(|| BilibiliError::Parse("playurl 响应缺少 data".into()))?;
        if play.is_preview() {
            return Err(BilibiliError::PreviewOnly);
        }
        let dash = play
            .dash
            .ok_or_else(|| BilibiliError::NoSupportedAudio("未返回 DASH 音轨".into()))?;
        select_aac_lc(&dash.audio)
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
