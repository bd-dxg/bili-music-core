#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    pub id: i64,
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub duration: i64,
    pub extra_json: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSong {
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub duration: i64,
    pub extra_json: Option<String>,
}

impl NewSong {
    pub fn new(bvid: impl Into<String>, cid: i64, title: impl Into<String>) -> Self {
        Self {
            bvid: bvid.into(),
            cid,
            title: title.into(),
            artist: String::new(),
            cover: String::new(),
            duration: 0,
            extra_json: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongUpdate {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover: Option<String>,
    pub duration: Option<i64>,
    pub extra_json: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SongSort {
    #[default]
    CreatedAtDesc,
    CreatedAtAsc,
    TitleAsc,
    TitleDesc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub limit: u32,
    pub offset: u32,
}

impl PageRequest {
    pub const fn new(limit: u32, offset: u32) -> Self {
        Self { limit, offset }
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            limit: 50,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// 是否为系统「我喜欢的」歌单：唯一置真，不接受重命名与删除。
    pub is_favorites: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistSong {
    pub song: Song,
    pub position: i64,
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub songs: Vec<PlaylistSong>,
}
