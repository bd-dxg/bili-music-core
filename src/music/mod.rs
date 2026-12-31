pub mod favorite;
pub mod history;
pub mod library;
pub mod models;
pub mod ordering;
pub mod playlist;
pub mod preferences;
pub mod service;

pub use favorite::FavoriteService;
pub use history::{HISTORY_MAX_ENTRIES, PlaybackHistoryService};
pub use library::LibraryService;
pub use models::{
    NewSong, Page, PageRequest, Playlist, PlaylistDetail, PlaylistSong, Song, SongSort, SongUpdate,
};
pub use playlist::{DeletedSong, PlaylistService, RemovalOutcome};
pub use preferences::{
    AppPreferences, PlaybackSession, PreferencesService, SETTING_LIBRARY_ORDER,
    SETTING_UPDATE_MODE,
};
pub use service::{MusicError, MusicService};
