pub mod favorites;
pub mod history;
pub mod playlists;
pub mod settings;
pub mod songs;

use rusqlite::Row;

use crate::music::models::Song;

pub(crate) const SONG_COLUMNS: &str = "s.id, s.bvid, s.cid, s.title, s.artist, s.cover, \
     s.duration, s.extra_json, s.created_at, s.updated_at";

pub(crate) fn row_to_song(row: &Row<'_>) -> rusqlite::Result<Song> {
    Ok(Song {
        id: row.get(0)?,
        bvid: row.get(1)?,
        cid: row.get(2)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        cover: row.get(5)?,
        duration: row.get(6)?,
        extra_json: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

pub use favorites::FavoriteRepository;
pub use history::PlaybackHistoryEntry;
pub use playlists::PlaylistRepository;
pub use songs::SongRepository;
