use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;
use bili_music_core::cache::CacheEntryStatus;

pub(crate) const PAGE_SIZE: u32 = 100;
pub(crate) const ADD_CANDIDATE_LIMIT: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActiveView {
    Library,
    Favorites,
    Playlist(i64),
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ViewData {
    pub items: Vec<UiSong>,
    pub total: u64,
    pub playlist: Option<PlaylistMeta>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InitialData {
    pub view: ViewData,
    pub playlists: Vec<UiPlaylist>,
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

#[derive(Clone, Debug)]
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AddSongsSummary {
    pub added: usize,
    pub duplicates: usize,
    pub error: Option<String>,
    pub added_song_ids: Vec<i64>,
}

#[derive(Clone, Debug)]
pub(crate) enum SearchCommand {
    Search { token: u64, input: String },
    Shutdown,
}

#[derive(Clone, Debug)]
pub(crate) enum SearchEvent {
    Results {
        token: u64,
        result: Result<Vec<VideoCard>, UiError>,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum CoverCommand {
    Request { url: String },
    Shutdown,
}

#[derive(Clone, Debug)]
pub(crate) enum CoverEvent {
    Ready {
        url: String,
        path: std::path::PathBuf,
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
    Failed {
        url: String,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum WorkerCommand {
    LoadView {
        token: u64,
        view: ActiveView,
        query: String,
        offset: u32,
        append: bool,
    },
    LoadPlaylists {
        token: u64,
    },
    SetFavorite {
        song_id: i64,
        favorite: bool,
    },
    CreatePlaylist {
        name: String,
        description: String,
    },
    UpdatePlaylist {
        id: i64,
        name: String,
        description: String,
    },
    DeletePlaylist {
        id: i64,
    },
    DeleteSong {
        id: i64,
    },
    AddSongsToPlaylist {
        playlist_id: i64,
        song_ids: Vec<i64>,
    },
    RemoveSongFromPlaylist {
        playlist_id: i64,
        song_id: i64,
    },
    LoadAddCandidates {
        token: u64,
        playlist_id: i64,
    },
    CheckLibrarySongs {
        token: u64,
        keys: Vec<(String, i64)>,
    },
    AddLibrarySongs {
        token: u64,
        songs: Vec<VideoCard>,
    },
    Shutdown,
}

#[derive(Clone, Debug)]
pub(crate) enum WorkerEvent {
    Initialized(Result<InitialData, UiError>),
    Fatal(UiError),
    ViewLoaded {
        token: u64,
        append: bool,
        result: Result<ViewData, UiError>,
    },
    PlaylistsLoaded {
        token: u64,
        result: Result<Vec<UiPlaylist>, UiError>,
    },
    FavoriteChanged {
        song_id: i64,
        result: Result<bool, UiError>,
        actual: Option<bool>,
    },
    PlaylistCreated {
        result: Result<PlaylistMeta, UiError>,
    },
    PlaylistUpdated {
        result: Result<PlaylistMeta, UiError>,
    },
    PlaylistDeleted {
        playlist_id: i64,
        result: Result<(), UiError>,
    },
    SongDeleted {
        song_id: i64,
        result: Result<(), UiError>,
    },
    SongsAdded {
        playlist_id: i64,
        song_ids: Vec<i64>,
        result: Result<usize, UiError>,
    },
    SongRemoved {
        playlist_id: i64,
        song_id: i64,
        result: Result<bool, UiError>,
    },
    AddCandidatesLoaded {
        token: u64,
        playlist_id: i64,
        result: Result<Vec<AddCandidate>, UiError>,
    },
    LibrarySongsChecked {
        token: u64,
        result: Result<HashSet<(String, i64)>, UiError>,
    },
    LibrarySongsAdded {
        token: u64,
        result: AddSongsSummary,
    },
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
    DeleteSong { id: i64 },
    DeletePlaylist { id: i64 },
    ClearCache,
}

#[derive(Clone, Debug)]
pub(crate) struct ConfirmDialogState {
    pub action: ConfirmAction,
    pub title: String,
    pub message: String,
    pub confirm_label: String,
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
