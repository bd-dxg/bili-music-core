//! B 站 HTTP 客户端：负责 view / playurl 请求与登录会话，不长期保存播放 URL。

use crate::audio_core::source::ResolvedAudio;
use crate::bilibili::constants::{USER_AGENT, WEB_ORIGIN, WEB_ORIGIN_BARE};
use crate::bilibili::error::{BilibiliError, valid_bvid};
use crate::bilibili::models::{ApiEnvelope, PlayData, VideoCard, VideoInfo};
use std::time::Duration;

const API_ORIGIN: &str = "https://api.bilibili.com";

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
            reqwest::header::HeaderValue::from_static(WEB_ORIGIN_BARE),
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

    /// 把视频展开为可添加的歌曲列表：多 P 视频逐个分 P 展开，单 P 只返回一条。
    pub async fn video_cards(&self, bvid: &str) -> Result<Vec<VideoCard>, BilibiliError> {
        let info = self.video_info(bvid).await?;
        Ok(crate::bilibili::pages::expand_cards(&info, bvid))
    }

    /// 按分 P 序号取对应歌曲卡片；`page` 为 None 时取第一 P。
    pub async fn video_card_at(
        &self,
        bvid: &str,
        page: Option<u32>,
    ) -> Result<VideoCard, BilibiliError> {
        let Some(page) = page else {
            return self.video_card(bvid).await;
        };
        let info = self.video_info(bvid).await?;
        crate::bilibili::pages::card_at_page(&info, bvid, page)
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
        crate::bilibili::audio::select_aac_lc(&dash.audio)
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
