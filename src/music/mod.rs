pub mod favorite;
pub mod library;
pub mod models;
pub mod playlist;
pub mod service;

pub use favorite::FavoriteService;
pub use library::LibraryService;
pub use models::{
    NewSong, Page, PageRequest, Playlist, PlaylistDetail, PlaylistSong, Song, SongSort, SongUpdate,
};
pub use playlist::PlaylistService;
pub use service::{MusicError, MusicService};
