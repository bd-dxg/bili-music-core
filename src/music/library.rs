use std::sync::Arc;

use crate::music::models::{NewSong, Page, PageRequest, Song, SongSort, SongUpdate};
use crate::music::service::{MusicError, normalize_required, validate_extra_json, validate_page};
use crate::storage::repositories::{PlaylistRepository, SongRepository};
use crate::storage::{Database, now_unix_seconds};

#[derive(Clone)]
pub struct LibraryService {
    db: Arc<Database>,
}

impl LibraryService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    pub fn add_song(&self, new: NewSong) -> Result<Song, MusicError> {
        let new = validate_new_song(new)?;
        let now = now_unix_seconds();
        let song = self
            .db
            .with_conn(|conn| SongRepository::insert(conn, &new, now))?;
        Ok(song)
    }

    pub fn get_song(&self, id: i64) -> Result<Song, MusicError> {
        self.db
            .with_conn(|conn| SongRepository::get(conn, id))?
            .ok_or(MusicError::SongNotFound(id))
    }

    /// 批量查询给定 bvid 下已有的 (bvid, cid)，用于搜索结果入库校验。
    pub fn existing_bvid_cids(
        &self,
        bvids: &[String],
    ) -> Result<std::collections::HashSet<(String, i64)>, MusicError> {
        let found = self
            .db
            .with_conn(|conn| SongRepository::existing_bvid_cid_for_bvids(conn, bvids))?;
        Ok(found)
    }

    /// 按 (bvid, cid) 查询歌曲是否已存在（用于搜索结果重复识别）。
    pub fn find_by_bvid_cid(&self, bvid: &str, cid: i64) -> Result<Option<Song>, MusicError> {
        let song = self
            .db
            .with_conn(|conn| SongRepository::find_by_bvid_cid(conn, bvid, cid))?;
        Ok(song)
    }

    pub fn list_songs(
        &self,
        keyword: Option<&str>,
        sort: SongSort,
        page: PageRequest,
    ) -> Result<Page<Song>, MusicError> {
        validate_page(page)?;
        let (items, total) = self.db.with_conn(|conn| {
            SongRepository::list(conn, keyword, sort, page.limit, page.offset)
        })?;
        Ok(Page {
            items,
            total,
            limit: page.limit,
            offset: page.offset,
        })
    }

    pub fn update_song(&self, id: i64, update: SongUpdate) -> Result<Song, MusicError> {
        let update = validate_song_update(update)?;
        let now = now_unix_seconds();
        let song = self.db.with_conn(|conn| {
            if SongRepository::get(conn, id)?.is_none() {
                return Err(MusicError::SongNotFound(id));
            }
            SongRepository::update(conn, id, &update, now)?
                .ok_or(MusicError::SongNotFound(id))
        })?;
        Ok(song)
    }

    /// 删除歌曲并级联清理收藏与歌单关联，同时重排受影响歌单的 position。
    pub fn delete_song(&self, id: i64) -> Result<(), MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| {
            if SongRepository::get(tx, id)?.is_none() {
                return Err(MusicError::SongNotFound(id));
            }
            let affected_playlists = PlaylistRepository::playlist_ids_for_song(tx, id)?;
            SongRepository::delete(tx, id)?;
            for playlist_id in affected_playlists {
                PlaylistRepository::renumber_positions(tx, playlist_id)?;
                PlaylistRepository::touch(tx, playlist_id, now)?;
            }
            Ok(())
        })
    }

    pub fn song_count(&self) -> Result<u64, MusicError> {
        Ok(self.db.with_conn(SongRepository::count)?)
    }
}

fn validate_new_song(new: NewSong) -> Result<NewSong, MusicError> {
    let bvid = normalize_required("bvid", &new.bvid)?;
    if new.cid <= 0 {
        return Err(MusicError::InvalidInput("cid 必须大于 0".to_string()));
    }
    let title = normalize_required("title", &new.title)?;
    if new.duration < 0 {
        return Err(MusicError::InvalidInput(
            "duration 不能为负数".to_string(),
        ));
    }
    let extra_json = match new.extra_json.as_deref() {
        Some(value) => validate_extra_json(value)?,
        None => "{}".to_string(),
    };
    Ok(NewSong {
        bvid,
        cid: new.cid,
        title,
        artist: new.artist.trim().to_string(),
        cover: new.cover.trim().to_string(),
        duration: new.duration,
        extra_json: Some(extra_json),
    })
}

fn validate_song_update(update: SongUpdate) -> Result<SongUpdate, MusicError> {
    let title = match update.title {
        Some(value) => Some(normalize_required("title", &value)?),
        None => None,
    };
    if let Some(duration) = update.duration
        && duration < 0
    {
        return Err(MusicError::InvalidInput(
            "duration 不能为负数".to_string(),
        ));
    }
    let extra_json = match update.extra_json {
        Some(value) => Some(validate_extra_json(&value)?),
        None => None,
    };
    Ok(SongUpdate {
        title,
        artist: update.artist.map(|v| v.trim().to_string()),
        cover: update.cover.map(|v| v.trim().to_string()),
        duration: update.duration,
        extra_json,
    })
}
