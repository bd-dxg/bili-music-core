use std::collections::HashSet;

use bili_music_core::backup::ImportSummary;
use bili_music_core::bilibili::VideoCard;
use bili_music_core::music::{DeletedSong, RemovalOutcome};
use bili_music_core::update::UpdateMode;

use super::{
    ActiveView, AddCandidate, AddSongsSummary, InitialData, OrderView, PlaylistMeta, UiError,
    UiPlaylist, ViewData,
};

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
pub(crate) enum UpdateCommand {
    Check { mode: UpdateMode },
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateEvent {
    UpToDate,
    Available {
        version: String,
        notes: String,
    },
    Downloading {
        version: String,
        percent: u8,
    },
    Staged {
        version: String,
    },
    Failed(String),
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
    AddSongsToPlaylist {
        playlist_id: i64,
        song_ids: Vec<i64>,
    },
    RemoveSongFromPlaylist {
        playlist_id: i64,
        song_id: i64,
    },
    RemoveSongsFromPlaylist {
        playlist_id: i64,
        song_ids: Vec<i64>,
    },
    MovePlaylistSong {
        playlist_id: i64,
        from_index: usize,
        to_index: usize,
    },
    MoveLibrarySong {
        from_index: usize,
        to_index: usize,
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
        target: Option<i64>,
    },
    SavePreferences {
        volume: Option<f32>,
        play_mode: Option<String>,
        close_to_tray: Option<bool>,
        hotkeys_json: Option<String>,
        update_mode: Option<UpdateMode>,
    },
    SavePlaybackSession {
        queue_song_ids: Vec<i64>,
        current_index: usize,
        position_secs: f64,
    },
    RecordPlayed {
        song_id: i64,
    },
    ClearHistory,
    ExportData {
        path: String,
    },
    ImportData {
        path: String,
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
        deleted_songs: Vec<DeletedSong>,
    },
    PlaylistCreated {
        result: Result<PlaylistMeta, UiError>,
    },
    PlaylistUpdated {
        result: Result<PlaylistMeta, UiError>,
    },
    PlaylistDeleted {
        playlist_id: i64,
        deleted_songs: Vec<DeletedSong>,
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
        result: Result<RemovalOutcome, UiError>,
    },
    SongsRemoved {
        playlist_id: i64,
        song_ids: Vec<i64>,
        result: Result<RemovalOutcome, UiError>,
    },
    PlaylistSongsMoved {
        playlist_id: i64,
        result: Result<(), UiError>,
    },
    ViewOrderMoved {
        view: OrderView,
        result: Result<(), UiError>,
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
    PreferencesSaved {
        result: Result<(), UiError>,
    },
    PlaybackSessionSaved {
        result: Result<(), UiError>,
    },
    HistoryRecorded {
        result: Result<(), UiError>,
    },
    HistoryCleared {
        result: Result<(), UiError>,
    },
    DataExported {
        path: String,
        result: Result<(), UiError>,
    },
    DataImported {
        result: Result<ImportSummary, UiError>,
    },
}
