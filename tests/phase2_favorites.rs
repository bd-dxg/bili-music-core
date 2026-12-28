mod phase2_common;

use bili_music_core::music::models::{NewSong, PageRequest};
use bili_music_core::music::{MusicError, MusicService};
use bili_music_core::storage::StorageError;
use rusqlite::params;

fn add_song(service: &MusicService, bvid: &str, title: &str) -> i64 {
    service
        .library()
        .add_song(NewSong::new(bvid, 1, title))
        .unwrap()
        .id
}

#[test]
fn favorites_add_remove_status_and_errors() {
    let service = MusicService::in_memory().unwrap();
    let fav = service.favorites();
    let song_id = add_song(&service, "BV1fav000001", "收藏歌曲");

    assert!(!fav.is_favorite(song_id).unwrap());
    assert!(fav.add(song_id).unwrap());
    assert!(!fav.add(song_id).unwrap()); // 幂等
    assert!(fav.is_favorite(song_id).unwrap());
    assert_eq!(fav.count().unwrap(), 1);

    assert!(fav.remove(song_id).unwrap());
    assert!(!fav.remove(song_id).unwrap());
    assert!(!fav.is_favorite(song_id).unwrap());
    assert_eq!(fav.count().unwrap(), 0);

    for result in [
        fav.add(99999).map(|_| ()),
        fav.remove(99999).map(|_| ()),
        fav.is_favorite(99999).map(|_| ()),
    ] {
        assert!(matches!(
            result.unwrap_err(),
            MusicError::SongNotFound(99999)
        ));
    }
}

#[test]
fn favorites_list_orders_by_favorite_time_and_paginates() {
    let service = MusicService::in_memory().unwrap();
    let fav = service.favorites();
    let s1 = add_song(&service, "BV1fav000011", "第一首");
    let s2 = add_song(&service, "BV1fav000012", "第二首");
    let s3 = add_song(&service, "BV1fav000013", "第三首");

    fav.add(s1).unwrap();
    fav.add(s2).unwrap();
    fav.add(s3).unwrap();
    service
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute(
                "UPDATE favorites SET created_at = ?1 WHERE song_id = ?2",
                params![100, s1],
            )?;
            conn.execute(
                "UPDATE favorites SET created_at = ?1 WHERE song_id = ?2",
                params![300, s2],
            )?;
            conn.execute(
                "UPDATE favorites SET created_at = ?1 WHERE song_id = ?2",
                params![200, s3],
            )?;
            Ok(())
        })
        .unwrap();

    let page = fav.list(PageRequest::new(10, 0)).unwrap();
    assert_eq!(page.total, 3);
    let ids: Vec<i64> = page.items.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![s2, s3, s1]);

    let second = fav.list(PageRequest::new(1, 1)).unwrap();
    assert_eq!(second.total, 3);
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].id, s3);

    // 删除歌曲后收藏随外键级联清理。
    service.library().delete_song(s2).unwrap();
    assert_eq!(fav.count().unwrap(), 2);
    let after_delete = fav.list(PageRequest::new(10, 0)).unwrap();
    let ids: Vec<i64> = after_delete.items.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![s3, s1]);

    assert!(matches!(
        fav.list(PageRequest::new(0, 0)).unwrap_err(),
        MusicError::InvalidInput(_)
    ));
}
