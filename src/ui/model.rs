use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;
use bili_music_core::cache::CacheEntryStatus;
use bili_music_core::music::AppPreferences;
use bili_music_core::playback::PlaybackItem;

#[path = "model_workers.rs"]
mod model_workers;

pub(crate) use model_workers::{
    CoverCommand, CoverEvent, SearchCommand, SearchEvent, UpdateCommand, UpdateEvent, WorkerCommand,
    WorkerEvent,
};

pub(crate) const PAGE_SIZE: u32 = 100;
pub(crate) const ADD_CANDIDATE_LIMIT: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActiveView {
    Library,
    History,
    Playlist(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OrderView {
    Library,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UiError {
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UiSong {
    pub id: i64,
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub duration: i64,
    pub favorite: bool,
    pub accent: i32,
    pub cover: String,
    pub cache_status: Option<CacheEntryStatus>,
    /// 多 P 视频的分 P 序号（1 起）；未知或单 P 时为 `None`。
    pub page: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaylistMeta {
    pub id: i64,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UiPlaylist {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub song_count: u64,
    pub is_favorites: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ViewData {
    pub items: Vec<UiSong>,
    pub total: u64,
    pub playlist: Option<PlaylistMeta>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RestoredPlayback {
    pub items: Vec<PlaybackItem>,
    pub current_index: usize,
    pub position_secs: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InitialData {
    pub view: ViewData,
    pub playlists: Vec<UiPlaylist>,
    pub preferences: AppPreferences,
    pub restore: Option<RestoredPlayback>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AddCandidate {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub duration: i64,
    pub in_playlist: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchCandidate {
    pub card: VideoCard,
    pub in_library: bool,
    pub selected: bool,
}

/// 正在试听的搜索结果：`key` 对应结果行的标识，用来高亮行与切换停止/播放。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewState {
    pub key: String,
    pub item: PlaybackItem,
}

impl SearchCandidate {
    /// 合集首行：只能展开/收起，不能直接当成一首歌添加。
    pub(crate) fn is_collection_header(&self) -> bool {
        self.card.is_collection_header()
    }

    /// 合集拆出来的分 P 行。
    pub(crate) fn is_collection_member(&self) -> bool {
        self.card.is_collection_member()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SearchDialogState {
    pub query: String,
    pub searching: bool,
    pub has_searched: bool,
    pub results: Vec<SearchCandidate>,
    pub error: String,
    pub submitting: bool,
    pub search_token: u64,
    pub existing_token: u64,
    pub add_token: u64,
    pub add_target: Option<i64>,
    /// 已展开的合集（按 bvid 记录）。
    pub expanded_collections: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AddSongsSummary {
    pub added: usize,
    pub duplicates: usize,
    pub error: Option<String>,
    pub added_song_ids: Vec<i64>,
}

#[derive(Clone, Debug)]
pub(crate) enum PlaylistDialogMode {
    Create,
    Edit { id: i64 },
}

#[derive(Clone, Debug)]
pub(crate) struct PlaylistDialogState {
    pub mode: PlaylistDialogMode,
}

#[derive(Clone, Debug)]
pub(crate) enum ConfirmAction {
    DeletePlaylist { id: i64 },
    ClearCache,
    ClearHistory,
    ImportData { path: String },
    ClearQueue,
    RemoveBulkFromPlaylist { playlist_id: i64, song_ids: Vec<i64> },
    /// 限时测试包已到期：确认后打开官网下载正式版并退出程序。
    TestBuildExpired,
}

#[derive(Clone, Debug)]
pub(crate) struct ConfirmDialogState {
    pub action: ConfirmAction,
    pub title: String,
    pub message: String,
    pub confirm_label: String,
}

impl ConfirmDialogState {
    /// 需要加粗强调的补充说明（默认无）。
    pub(crate) fn emphasis(&self) -> &str {
        match self.action {
            ConfirmAction::ImportData { .. } => "程序会自动重启",
            ConfirmAction::TestBuildExpired => "请下载正式版继续使用",
            _ => "",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SongActionsState {
    pub song_id: i64,
    pub title: String,
    pub playlist_id: Option<i64>,
}

#[derive(Clone, Debug)]
pub(crate) struct AddDialogState {
    pub playlist_id: i64,
    pub playlist_name: String,
    pub candidates: Vec<AddCandidate>,
    pub selected: HashSet<i64>,
    pub loading: bool,
    pub submitting: bool,
    pub error: String,
    pub token: u64,
}
