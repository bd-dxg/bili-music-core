use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiEnvelope<T> {
    pub code: i64,
    #[serde(default)]
    pub message: String,
    pub data: Option<T>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct VideoInfo {
    pub bvid: String,
    pub cid: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub pic: String,
    #[serde(default)]
    pub owner: VideoOwner,
    #[serde(default)]
    pub stat: VideoStat,
    #[serde(default)]
    pub pages: Vec<VideoPage>,
}

/// 视频统计（只保留展示需要的播放量）。
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VideoStat {
    #[serde(default)]
    pub view: u64,
}

#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoOwner {
    #[serde(default)]
    pub name: String,
}

/// 搜索结果/视频详情整理后的可入库歌曲元数据（不含任何播放 URL）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoCard {
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub duration: i64,
    pub views: u64,
    /// 该视频的分 P 总数（单 P 为 1，旧数据/未知为 0）。
    pub page_count: u32,
    /// 当前卡片对应的分 P 序号（把整段视频作为一首时为空）。
    pub page_number: Option<u32>,
}

impl VideoCard {
    /// 卡片在搜索结果里的唯一标识；多 P 合集首行与分 P 用不同前缀，
    /// 因为首行的 cid 与第一 P 相同、否则两条会撞 key。
    pub fn key(&self) -> String {
        if let Some(page) = self.page_number {
            format!("{}:{}:p{}", self.bvid, self.cid, page)
        } else if self.page_count > 1 {
            format!("{}:collection", self.bvid)
        } else {
            format!("{}:{}", self.bvid, self.cid)
        }
    }

    /// 多 P 合集首行（page_count > 1 且无分 P 序号）。
    pub fn is_collection_header(&self) -> bool {
        self.page_count > 1 && self.page_number.is_none()
    }

    /// 多 P 合集拆出来的分 P 卡片。
    pub fn is_collection_member(&self) -> bool {
        self.page_count > 1 && self.page_number.is_some()
    }
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SearchVideo {
    #[serde(default)]
    pub bvid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub pic: String,
    #[serde(default, deserialize_with = "deserialize_search_duration")]
    pub duration: i64,
    #[serde(default, rename = "type")]
    pub item_type: String,
}

#[derive(Deserialize, Debug, Default)]
pub struct SearchData {
    #[serde(default)]
    pub result: Option<Vec<Option<SearchVideo>>>,
}

fn deserialize_search_duration<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::String(text)) => crate::bilibili::input::parse_duration_text(&text),
        Some(serde_json::Value::Number(number)) => number.as_i64().unwrap_or(0),
        _ => 0,
    })
}

#[derive(Deserialize, Debug, Clone)]
pub struct VideoPage {
    pub cid: i64,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub part: String,
    #[serde(default)]
    pub duration: u64,
}

#[derive(Deserialize, Debug)]
pub struct PlayData {
    #[serde(default)]
    pub dash: Option<DashData>,
    #[serde(default)]
    pub is_preview: serde_json::Value,
    #[serde(default)]
    pub timelength: Option<u64>,
}

impl PlayData {
    pub fn is_preview(&self) -> bool {
        self.is_preview.as_bool() == Some(true) || self.is_preview.as_u64() == Some(1)
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct DashData {
    #[serde(default, deserialize_with = "deserialize_audio")]
    pub audio: Vec<DashAudio>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct DashAudio {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub codecs: String,
    #[serde(default, rename = "mimeType")]
    pub mime_type: String,
    #[serde(default, rename = "mime_type")]
    pub mime_type_snake: String,
    #[serde(default)]
    pub bandwidth: u64,
    #[serde(default, rename = "baseUrl")]
    pub base_url: String,
    #[serde(default, rename = "base_url")]
    pub base_url_snake: String,
    #[serde(default, rename = "backupUrl")]
    pub backup_url: Vec<String>,
    #[serde(default, rename = "backup_url")]
    pub backup_url_snake: Vec<String>,
}

impl DashAudio {
    pub fn main_url(&self) -> &str {
        if self.base_url.is_empty() {
            &self.base_url_snake
        } else {
            &self.base_url
        }
    }

    pub fn backups(&self) -> &[String] {
        if self.backup_url.is_empty() {
            &self.backup_url_snake
        } else {
            &self.backup_url
        }
    }

    pub fn mime(&self) -> &str {
        if self.mime_type.is_empty() {
            &self.mime_type_snake
        } else {
            &self.mime_type
        }
    }
}

fn deserialize_audio<'de, D>(deserializer: D) -> Result<Vec<DashAudio>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let tracks = Option::<Vec<Option<DashAudio>>>::deserialize(deserializer)?;
    Ok(tracks.unwrap_or_default().into_iter().flatten().collect())
}
