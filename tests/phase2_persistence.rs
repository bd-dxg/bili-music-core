mod phase2_common;

use bili_music_core::music::models::{NewSong, PageRequest, SongSort, SongUpdate};
use bili_music_core::music::MusicService;
use phase2_common::TempDir;

#[test]
fn library_favorites_and_playlists_survive_restart() {
    let temp = TempDir::new("persist");
    let db_path = temp.path().join("library.db");

    let (s1, s2, s3, playlist_id, second_playlist_id) = {
        let service = MusicService::open(&db_path).unwrap();
        let s1 = service
            .library()
            .add_song(NewSong::new("BV1ps0000001", 1, "持久化一"))
            .unwrap();
        let s2 = service
            .library()
            .add_song(NewSong::new("BV1ps0000002", 2, "持久化二"))
            .unwrap();
        let s3 = service
            .library()
            .add_song(NewSong::new("BV1ps0000003", 3, "持久化三"))
            .unwrap();
        service
            .library()
            .update_song(
                s2.id,
                SongUpdate {
                    artist: Some("UP 主".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        service.favorites().add(s1.id).unwrap();
        service.favorites().add(s3.id).unwrap();
        let playlist = service.playlists().create_playlist("歌单", "描述").unwrap();
        service
            .playlists()
            .add_songs_to_playlist(playlist.id, &[s2.id, s3.id, s1.id])
            .unwrap();
        service
            .playlists()
            .reorder_playlist_songs(playlist.id, &[s3.id, s1.id, s2.id])
            .unwrap();
        let second = service.playlists().create_playlist("待删除", "").unwrap();
        service.playlists().delete_playlist(second.id).unwrap();
        (s1, s2, s3, playlist.id, second.id)
    };

    let service = MusicService::open(&db_path).unwrap();
    let lib = service.library();
    assert_eq!(lib.song_count().unwrap(), 3);
    let loaded = lib.get_song(s2.id).unwrap();
    assert_eq!(loaded.title, "持久化二");
    assert_eq!(loaded.artist, "UP 主");

    let fav_page = service
        .favorites()
        .list(PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(fav_page.total, 2);
    let fav_ids: Vec<i64> = fav_page.items.iter().map(|s| s.id).collect();
    assert_eq!(fav_ids, vec![s1.id, s3.id]);

    let detail = service.playlists().get_playlist(playlist_id).unwrap();
    assert_eq!(detail.playlist.name, "歌单");
    let song_ids: Vec<i64> = detail.songs.iter().map(|ps| ps.song.id).collect();
    assert_eq!(song_ids, vec![s3.id, s1.id, s2.id]);
    let positions: Vec<i64> = detail.songs.iter().map(|ps| ps.position).collect();
    assert_eq!(positions, vec![0, 1, 2]);

    assert!(matches!(
        service.playlists().get_playlist(second_playlist_id).unwrap_err(),
        bili_music_core::music::MusicError::PlaylistNotFound(_)
    ));

    // FTS 索引在重启后可用。
    let found = lib
        .list_songs(Some("持久化三"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].id, s3.id);

    // 重启后继续删除并级联清理，再次重启确认结果。
    drop(service);
    let service = MusicService::open(&db_path).unwrap();
    service.library().delete_song(s3.id).unwrap();
    drop(service);
    let service = MusicService::open(&db_path).unwrap();
    assert_eq!(service.library().song_count().unwrap(), 2);
    assert_eq!(service.favorites().count().unwrap(), 1);
    let detail = service.playlists().get_playlist(playlist_id).unwrap();
    let song_ids: Vec<i64> = detail.songs.iter().map(|ps| ps.song.id).collect();
    assert_eq!(song_ids, vec![s1.id, s2.id]);
    let positions: Vec<i64> = detail.songs.iter().map(|ps| ps.position).collect();
    assert_eq!(positions, vec![0, 1]);
}
