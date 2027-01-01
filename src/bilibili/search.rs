use std::collections::HashSet;
use std::time::Duration;

use crate::bilibili::client::BilibiliClient;
use crate::bilibili::constants::USER_AGENT;
use crate::bilibili::error::BilibiliError;
use crate::bilibili::input::{
    bvid_from_url, clean_title, is_allowed_bilibili_link, normalize_cover,
};
use crate::bilibili::models::{ApiEnvelope, SearchData, VideoCard, VideoInfo};

const SEARCH_LIMIT: usize = 20;
const SHORT_LINK_HOPS: usize = 4;
const SEARCH_TOTAL_TIMEOUT: Duration = Duration::from_secs(15);
const VIEW_TIMEOUT: Duration = Duration::from_secs(6);
const WEB_HOME: &str = "https://www.bilibili.com/";

impl BilibiliClient {
    /// 首次搜索前访问首页获取匿名访客 Cookie（仅保存在内存，不写日志/数据库）。
    async fn ensure_guest_cookie(&self) {
        if self.guest_cookie().is_some() {
            return;
        }
        let response = self
            .http()
            .get(WEB_HOME)
            .timeout(Duration::from_secs(8))
            .send()
            .await;
        let Ok(response) = response else {
            return;
        };
        if let Some(header) = extract_guest_cookie_header(response.headers()) {
            self.set_guest_cookie(header);
        }
    }

    pub async fn search_videos(
        &self,
        keyword: &str,
        page: u32,
    ) -> Result<Vec<SearchDataItem>, BilibiliError> {
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return Err(BilibiliError::InvalidInput(
                "搜索关键词不能为空".to_string(),
            ));
        }
        self.ensure_guest_cookie().await;
        let page_text = page.to_string();
        let envelope: ApiEnvelope<SearchData> = self
            .get_json_query(
                "/x/web-interface/search/type",
                &[
                    ("search_type", "video"),
                    ("keyword", keyword),
                    ("page", page_text.as_str()),
                ],
            )
            .await?;
        if envelope.code != 0 {
            return Err(BilibiliError::Api {
                code: envelope.code,
                message: envelope.message,
            });
        }
        let data = envelope
            .data
            .ok_or_else(|| BilibiliError::Parse("搜索响应缺少 data".into()))?;
        Ok(data
            .result
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .filter(|item| item.item_type.is_empty() || item.item_type == "video")
            .filter(|item| crate::bilibili::error::valid_bvid(&item.bvid))
            .take(SEARCH_LIMIT)
            .map(|item| SearchDataItem {
                bvid: item.bvid,
                title: clean_title(&item.title),
                author: item.author.trim().to_string(),
                cover: normalize_cover(&item.pic),
                duration: item.duration,
            })
            .collect())
    }

    pub async fn video_card(&self, bvid: &str) -> Result<VideoCard, BilibiliError> {
        let info = self.video_info(bvid).await?;
        Ok(video_card_from_info(info, bvid))
    }

    /// 关键词搜索并逐条补充视频详情（CID/准确标题/UP 主/封面/时长）。
    /// 逐条顺序请求以避免并发触发 B 站风控限速，并跳过个别失效视频；整批补充有总时长上限。
    /// 多 P 合集除保留合集首条外，还会附上每个分 P 卡片（带 `page_number`），
    /// 避免把几小时的合集当成一首歌添加进去。
    pub async fn search_video_cards(&self, keyword: &str) -> Result<Vec<VideoCard>, BilibiliError> {
        let videos = self.search_videos(keyword, 1).await?;
        let mut cards = Vec::with_capacity(videos.len());
        let mut seen = HashSet::new();
        let mut last_error = None;
        let started = tokio::time::Instant::now();
        for video in videos {
            if !seen.insert(video.bvid.clone()) {
                continue;
            }
            let elapsed = started.elapsed();
            if elapsed >= SEARCH_TOTAL_TIMEOUT {
                break;
            }
            let remaining = SEARCH_TOTAL_TIMEOUT
                .saturating_sub(elapsed)
                .min(VIEW_TIMEOUT);
            match tokio::time::timeout(remaining, self.video_info(&video.bvid)).await {
                Ok(Ok(info)) => {
                    let mut items = collection_cards(&info, &video.bvid);
                    cards.append(&mut items);
                }
                Ok(Err(err)) => last_error = Some(err),
                Err(_) => {
                    last_error = Some(BilibiliError::Network("获取视频详情超时".to_string()));
                }
            }
        }
        if cards.is_empty()
            && let Some(err) = last_error
        {
            return Err(err);
        }
        Ok(cards)
    }

    /// 解析 b23.tv 等短链，仅跟随 B 站白名单域名重定向并提取 BV 号。
    pub async fn resolve_short_bvid(&self, raw: &str) -> Result<String, BilibiliError> {
        let mut current = reqwest::Url::parse(raw.trim())
            .map_err(|_| BilibiliError::InvalidInput("视频链接格式无效".to_string()))?;
        if current.scheme() == "http" {
            let _ = current.set_scheme("https");
        }
        if !is_allowed_bilibili_link(&current) {
            return Err(BilibiliError::InvalidInput(
                "仅支持 B 站视频链接".to_string(),
            ));
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| BilibiliError::Network(e.without_url().to_string()))?;

        for _ in 0..SHORT_LINK_HOPS {
            if let Some(bvid) = bvid_from_url(current.as_str()) {
                return Ok(bvid);
            }
            let response = client
                .get(current.clone())
                .header(reqwest::header::USER_AGENT, USER_AGENT)
                .header(reqwest::header::REFERER, WEB_HOME)
                .send()
                .await
                .map_err(|e| BilibiliError::Network(e.without_url().to_string()))?;
            if !response.status().is_redirection() {
                return Err(BilibiliError::InvalidInput(
                    "短链接未跳转到 B 站视频页面".to_string(),
                ));
            }
            let Some(location) = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
            else {
                return Err(BilibiliError::InvalidInput(
                    "短链接缺少跳转地址".to_string(),
                ));
            };
            let next = current
                .join(location)
                .map_err(|_| BilibiliError::InvalidInput("短链接跳转地址无效".to_string()))?;
            if !is_allowed_bilibili_link(&next) {
                return Err(BilibiliError::InvalidInput(
                    "短链接跳转到了非 B 站地址".to_string(),
                ));
            }
            current = next;
        }
        Err(BilibiliError::InvalidInput(
            "短链接跳转次数过多，未找到 BV 号".to_string(),
        ))
    }
}

/// 把详情整理成搜索页要展示的卡片列表：
/// 单 P 只给一首；多 P 合集除保留合集首条以外，再追加每个分 P 供展开选择。
fn collection_cards(info: &VideoInfo, requested_bvid: &str) -> Vec<VideoCard> {
    let mut cards = vec![video_card_from_info(info.clone(), requested_bvid)];
    if info.pages.len() <= 1 {
        return cards;
    }
    let bvid = cards[0].bvid.clone();
    cards.extend(crate::bilibili::pages::expand_cards(info, &bvid));
    cards
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDataItem {
    pub bvid: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    pub duration: i64,
}

pub(crate) fn video_card_from_info(info: VideoInfo, requested_bvid: &str) -> VideoCard {
    let bvid = if crate::bilibili::error::valid_bvid(&info.bvid) {
        info.bvid
    } else {
        requested_bvid.to_string()
    };
    let title = clean_title(&info.title);
    let page_count = u32::try_from(info.pages.len()).unwrap_or(u32::MAX);
    VideoCard {
        bvid,
        cid: info.cid,
        title: if title.is_empty() {
            "未命名视频".to_string()
        } else {
            title
        },
        artist: info.owner.name.trim().to_string(),
        cover: normalize_cover(&info.pic),
        duration: i64::try_from(info.duration).unwrap_or(i64::MAX),
        views: info.stat.view,
        page_count,
        page_number: None,
    }
}

/// 从首页响应头提取匿名访客 Cookie（仅白名单字段，不记录具体值）。
pub(crate) fn extract_guest_cookie_header(headers: &reqwest::header::HeaderMap) -> Option<String> {
    const ALLOWED: [&str; 5] = ["buvid3", "buvid4", "b_nut", "b_lsid", "_uuid"];
    let mut pairs = Vec::new();
    for value in headers.get_all(reqwest::header::SET_COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        let Some(pair) = raw.split(';').next() else {
            continue;
        };
        let Some((name, val)) = pair.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let val = val.trim();
        if ALLOWED.contains(&name)
            && !val.is_empty()
            && val
                .chars()
                .all(|c| c.is_ascii_graphic() && c != ';' && c != ',' && c != '"')
        {
            pairs.push(format!("{name}={val}"));
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
