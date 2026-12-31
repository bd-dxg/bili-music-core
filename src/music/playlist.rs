use std::collections::HashSet;
use std::sync::Arc;

use crate::music::models::{Playlist, PlaylistDetail, PlaylistSong};
use crate::music::service::{MusicError, normalize_required};
use crate::storage::repositories::{PlaylistRepository, SongRepository};
use crate::storage::{Database, StorageError, now_unix_seconds};

/// 随移除操作一并删除的歌曲信息（用于清理本地缓存）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedSong {
    pub id: i64,
    pub bvid: String,
    pub cid: i64,
}

/// 从歌单移除歌曲的结果：`removed` 为实际移除的关联数，`deleted_songs` 为
/// 不再属于任何歌单、随之从歌曲表删除的歌曲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalOutcome {
    pub removed: usize,
    pub deleted_songs: Vec<DeletedSong>,
}

#[derive(Clone)]
pub struct PlaylistService {
    db: Arc<Database>,
}

impl PlaylistService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    pub fn create_playlist(
        &self,
        name: &str,
        description: &str,
    ) -> Result<Playlist, MusicError> {
        let name = normalize_required("歌单名称", name)?;
        let description = description.trim().to_string();
        let now = now_unix_seconds();
        let playlist = self
            .db
            .with_conn(|conn| PlaylistRepository::create(conn, &name, &description, now))?;
        Ok(playlist)
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>, MusicError> {
        Ok(self.db.with_conn(PlaylistRepository::list)?)
    }

    pub fn get_playlist(&self, id: i64) -> Result<PlaylistDetail, MusicError> {
        let detail = self.db.with_conn(|conn| -> Result<PlaylistDetail, MusicError> {
            let playlist = PlaylistRepository::get(conn, id)?
                .ok_or(MusicError::PlaylistNotFound(id))?;
            let songs = PlaylistRepository::list_songs(conn, id)?;
            Ok(PlaylistDetail { playlist, songs })
        })?;
        Ok(detail)
    }

    pub fn update_playlist(
        &self,
        id: i64,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<Playlist, MusicError> {
        let name = match name {
            Some(value) => Some(normalize_required("歌单名称", value)?),
            None => None,
        };
        let description = description.map(|value| value.trim().to_string());
        let now = now_unix_seconds();
        let playlist = self.db.with_conn(|conn| -> Result<Playlist, MusicError> {
            let current = PlaylistRepository::get(conn, id)?
                .ok_or(MusicError::PlaylistNotFound(id))?;
            if current.is_favorites {
                return Err(MusicError::InvalidInput(
                    "「我喜欢的」是系统歌单，不能修改".to_string(),
                ));
            }
            let updated = PlaylistRepository::update(
                conn,
                id,
                name.as_deref(),
                description.as_deref(),
                now,
            )?;
            updated.ok_or(MusicError::PlaylistNotFound(id))
        })?;
        Ok(playlist)
    }

    /// 删除歌单；原本只属于该歌单的歌曲会一并删除并返回其信息。
    pub fn delete_playlist(&self, id: i64) -> Result<Vec<DeletedSong>, MusicError> {
        self.db
            .transaction(|tx| -> Result<Vec<DeletedSong>, MusicError> {
                let playlist = PlaylistRepository::get(tx, id)?
                    .ok_or(MusicError::PlaylistNotFound(id))?;
                if playlist.is_favorites {
                    return Err(MusicError::InvalidInput(
                        "「我喜欢的」是系统歌单，不能删除".to_string(),
                    ));
                }
                let song_ids: Vec<i64> = PlaylistRepository::list_songs(tx, id)?
                    .into_iter()
                    .map(|item| item.song.id)
                    .collect();
                PlaylistRepository::delete(tx, id)?;
                cleanup_orphan_songs(tx, &song_ids)
            })
    }

    pub fn add_song_to_playlist(
        &self,
        playlist_id: i64,
        song_id: i64,
    ) -> Result<(), MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            ensure_playlist_exists(tx, playlist_id)?;
            ensure_song_exists(tx, song_id)?;
            PlaylistRepository::add_song(tx, playlist_id, song_id, now)?;
            Ok(())
        })
    }

    /// 批量添加；任一歌曲不存在、批次内重复或已在歌单中时整批拒绝并回滚。
    pub fn add_songs_to_playlist(
        &self,
        playlist_id: i64,
        song_ids: &[i64],
    ) -> Result<usize, MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            ensure_playlist_exists(tx, playlist_id)?;
            let mut seen = HashSet::new();
            for &song_id in song_ids {
                ensure_song_exists(tx, song_id)?;
                if !seen.insert(song_id) {
                    return Err(MusicError::DuplicatePlaylistSong {
                        playlist_id,
                        song_id,
                    });
                }
            }
            let added = PlaylistRepository::add_songs(tx, playlist_id, song_ids, now)?;
            Ok(added)
        })
    }

    /// 从歌单移除歌曲；若歌曲已不属于任何歌单，一并从歌曲表删除。
    pub fn remove_song_from_playlist(
        &self,
        playlist_id: i64,
        song_id: i64,
    ) -> Result<RemovalOutcome, MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            ensure_playlist_exists(tx, playlist_id)?;
            ensure_song_exists(tx, song_id)?;
            let removed = PlaylistRepository::remove_song(tx, playlist_id, song_id, now)?;
            let deleted_songs = if removed {
                cleanup_orphan_songs(tx, &[song_id])?
            } else {
                Vec::new()
            };
            Ok(RemovalOutcome {
                removed: usize::from(removed),
                deleted_songs,
            })
        })
    }

    /// 批量从歌单移除歌曲（同一事务）；不存在的歌曲或关联跳过。
    pub fn remove_songs_from_playlist(
        &self,
        playlist_id: i64,
        song_ids: &[i64],
    ) -> Result<RemovalOutcome, MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            ensure_playlist_exists(tx, playlist_id)?;
            let mut removed = 0;
            let mut candidates = Vec::new();
            for &song_id in song_ids {
                if PlaylistRepository::remove_song(tx, playlist_id, song_id, now)? {
                    removed += 1;
                    candidates.push(song_id);
                }
            }
            let deleted_songs = cleanup_orphan_songs(tx, &candidates)?;
            Ok(RemovalOutcome {
                removed,
                deleted_songs,
            })
        })
    }

    pub fn reorder_playlist_songs(
        &self,
        playlist_id: i64,
        ordered_song_ids: &[i64],
    ) -> Result<(), MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            ensure_playlist_exists(tx, playlist_id)?;
            match PlaylistRepository::reorder_songs(tx, playlist_id, ordered_song_ids, now) {
                Ok(()) => Ok(()),
                Err(StorageError::InvalidInput(msg)) => Err(MusicError::InvalidPlaylistOrder(msg)),
                Err(other) => Err(MusicError::from(other)),
            }
        })
    }

    pub fn playlist_songs(&self, playlist_id: i64) -> Result<Vec<PlaylistSong>, MusicError> {
        let songs = self.db.with_conn(|conn| -> Result<Vec<PlaylistSong>, MusicError> {
            ensure_playlist_exists(conn, playlist_id)?;
            Ok(PlaylistRepository::list_songs(conn, playlist_id)?)
        })?;
        Ok(songs)
    }

    pub fn playlist_song_count(&self, playlist_id: i64) -> Result<u64, MusicError> {
        let count = self.db.with_conn(|conn| -> Result<u64, MusicError> {
            ensure_playlist_exists(conn, playlist_id)?;
            Ok(PlaylistRepository::count_songs(conn, playlist_id)?)
        })?;
        Ok(count)
    }
}

/// 删除已不属于任何歌单的歌曲记录，返回被删除歌曲的信息。
pub(crate) fn cleanup_orphan_songs(
    conn: &rusqlite::Connection,
    song_ids: &[i64],
) -> Result<Vec<DeletedSong>, MusicError> {
    let mut deleted = Vec::new();
    for &song_id in song_ids {
        if !PlaylistRepository::playlist_ids_for_song(conn, song_id)?.is_empty() {
            continue;
        }
        let Some(song) = SongRepository::get(conn, song_id)? else {
            continue;
        };
        if SongRepository::delete(conn, song_id)? {
            deleted.push(DeletedSong {
                id: song.id,
                bvid: song.bvid,
                cid: song.cid,
            });
        }
    }
    Ok(deleted)
}

fn ensure_playlist_exists(
    conn: &rusqlite::Connection,
    playlist_id: i64,
) -> Result<(), MusicError> {
    if PlaylistRepository::get(conn, playlist_id)?.is_none() {
        return Err(MusicError::PlaylistNotFound(playlist_id));
    }
    Ok(())
}

fn ensure_song_exists(conn: &rusqlite::Connection, song_id: i64) -> Result<(), MusicError> {
    if SongRepository::get(conn, song_id)?.is_none() {
        return Err(MusicError::SongNotFound(song_id));
    }
    Ok(())
}
