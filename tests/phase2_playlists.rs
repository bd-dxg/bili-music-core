mod phase2_common;

use bili_music_core::music::models::NewSong;
use bili_music_core::music::{MusicError, MusicService};

fn add_song(service: &MusicService, bvid: &str, title: &str) -> i64 {
    service
        .library()
        .add_song(NewSong::new(bvid, 1, title))
        .unwrap()
        .id
}

fn ordered_ids(service: &MusicService, playlist_id: i64) -> Vec<i64> {
    service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|ps| ps.song.id)
        .collect()
}

fn ordered_positions(service: &MusicService, playlist_id: i64) -> Vec<i64> {
    service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|ps| ps.position)
        .collect()
}

#[test]
fn playlist_crud_and_membership() {
    let service = MusicService::in_memory().unwrap();
    let playlists = service.playlists();

    let created = playlists
        .create_playlist("  My Mix  ", "  描述  ")
        .unwrap();
    assert_eq!(created.name, "My Mix");
    assert_eq!(created.description, "描述");
    assert!(created.id > 0);
    assert!(matches!(
        playlists.create_playlist("   ", "").unwrap_err(),
        MusicError::InvalidInput(_)
    ));

    let listed = playlists.list_playlists().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed[0].is_favorites);
    assert_eq!(listed[0].name, "我喜欢的");
    assert_eq!(listed[1].id, created.id);

    let renamed = playlists
        .update_playlist(created.id, Some("New Name"), None)
        .unwrap();
    assert_eq!(renamed.name, "New Name");
    assert_eq!(renamed.description, "描述");
    let described = playlists
        .update_playlist(created.id, None, Some("新描述"))
        .unwrap();
    assert_eq!(described.name, "New Name");
    assert_eq!(described.description, "新描述");
    assert!(matches!(
        playlists
            .update_playlist(created.id, Some("  "), None)
            .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    assert!(matches!(
        playlists.get_playlist(99999).unwrap_err(),
        MusicError::PlaylistNotFound(99999)
    ));
    assert!(matches!(
        playlists
            .update_playlist(99999, Some("x"), None)
            .unwrap_err(),
        MusicError::PlaylistNotFound(99999)
    ));
    assert!(matches!(
        playlists.delete_playlist(99999).unwrap_err(),
        MusicError::PlaylistNotFound(99999)
    ));

    let s1 = add_song(&service, "BV1pl0000001", "一");
    let s2 = add_song(&service, "BV1pl0000002", "二");
    let s3 = add_song(&service, "BV1pl0000003", "三");
    let s4 = add_song(&service, "BV1pl0000004", "四");
    let s5 = add_song(&service, "BV1pl0000005", "五");
    let s6 = add_song(&service, "BV1pl0000006", "六");

    playlists.add_song_to_playlist(created.id, s1).unwrap();
    playlists.add_song_to_playlist(created.id, s2).unwrap();
    playlists.add_song_to_playlist(created.id, s3).unwrap();
    assert!(matches!(
        playlists
            .add_song_to_playlist(created.id, s1)
            .unwrap_err(),
        MusicError::DuplicatePlaylistSong { .. }
    ));
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s2, s3]);
    assert_eq!(ordered_positions(&service, created.id), vec![0, 1, 2]);

    // 同一首歌可以存在于多个歌单。
    let second = playlists.create_playlist("Second", "").unwrap();
    playlists.add_song_to_playlist(second.id, s1).unwrap();
    assert_eq!(ordered_ids(&service, second.id), vec![s1]);

    // 批量添加与整批回滚。
    assert_eq!(
        playlists
            .add_songs_to_playlist(created.id, &[s4, s5])
            .unwrap(),
        2
    );
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s2, s3, s4, s5]);
    assert!(matches!(
        playlists
            .add_songs_to_playlist(created.id, &[s6, s2])
            .unwrap_err(),
        MusicError::DuplicatePlaylistSong { .. }
    ));
    assert!(matches!(
        playlists
            .add_songs_to_playlist(created.id, &[s6, 99999])
            .unwrap_err(),
        MusicError::SongNotFound(99999)
    ));
    assert!(matches!(
        playlists
            .add_songs_to_playlist(created.id, &[s6, s6])
            .unwrap_err(),
        MusicError::DuplicatePlaylistSong { .. }
    ));
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s2, s3, s4, s5]);
    assert_eq!(
        playlists.add_songs_to_playlist(created.id, &[]).unwrap(),
        0
    );
    assert!(matches!(
        playlists
            .add_song_to_playlist(99999, s1)
            .unwrap_err(),
        MusicError::PlaylistNotFound(99999)
    ));
    assert!(matches!(
        playlists
            .add_song_to_playlist(created.id, 99999)
            .unwrap_err(),
        MusicError::SongNotFound(99999)
    ));

    // 移除歌曲后 position 保持从 0 连续；不再属于任何歌单的歌曲一并删除。
    assert_eq!(
        playlists
            .remove_song_from_playlist(created.id, s2)
            .unwrap()
            .removed,
        1
    );
    assert!(matches!(
        playlists
            .remove_song_from_playlist(created.id, s2)
            .unwrap_err(),
        MusicError::SongNotFound(_)
    ));
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s3, s4, s5]);
    assert_eq!(ordered_positions(&service, created.id), vec![0, 1, 2, 3]);
    assert!(matches!(
        service.library().get_song(s2).unwrap_err(),
        MusicError::SongNotFound(_)
    ));
    assert_eq!(
        playlists
            .remove_song_from_playlist(created.id, s6)
            .unwrap()
            .removed,
        0
    );
    assert!(matches!(
        playlists
            .remove_song_from_playlist(created.id, 99999)
            .unwrap_err(),
        MusicError::SongNotFound(99999)
    ));

    // 删除歌单不删仍在其他歌单中的歌曲，并清理关联。
    playlists.delete_playlist(second.id).unwrap();
    assert!(matches!(
        playlists.get_playlist(second.id).unwrap_err(),
        MusicError::PlaylistNotFound(_)
    ));
    assert_eq!(service.library().song_count().unwrap(), 5);
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s3, s4, s5]);

    // 删除歌曲时清理红心、歌单关联并重排 position。
    service.favorites().add(s3).unwrap();
    service.library().delete_song(s3).unwrap();
    assert_eq!(ordered_ids(&service, created.id), vec![s1, s4, s5]);
    assert_eq!(ordered_positions(&service, created.id), vec![0, 1, 2]);
    assert_eq!(service.favorites().count().unwrap(), 0);
    assert!(matches!(
        service.library().get_song(s3).unwrap_err(),
        MusicError::SongNotFound(_)
    ));

    let detail = playlists.get_playlist(created.id).unwrap();
    assert_eq!(detail.playlist.id, created.id);
    assert_eq!(detail.songs.len(), 3);
    assert_eq!(detail.songs[0].song.id, s1);
    assert_eq!(detail.songs[2].position, 2);
}

#[test]
fn deleting_song_renumbers_all_affected_playlists() {
    let service = MusicService::in_memory().unwrap();
    let playlists = service.playlists();
    let first = playlists.create_playlist("First", "").unwrap();
    let second = playlists.create_playlist("Second", "").unwrap();
    let s1 = add_song(&service, "BV1multi0001", "一");
    let s2 = add_song(&service, "BV1multi0002", "二");
    let s3 = add_song(&service, "BV1multi0003", "三");
    playlists
        .add_songs_to_playlist(first.id, &[s1, s2, s3])
        .unwrap();
    playlists
        .add_songs_to_playlist(second.id, &[s3, s2, s1])
        .unwrap();

    service.library().delete_song(s2).unwrap();

    assert_eq!(ordered_ids(&service, first.id), vec![s1, s3]);
    assert_eq!(ordered_positions(&service, first.id), vec![0, 1]);
    assert_eq!(ordered_ids(&service, second.id), vec![s3, s1]);
    assert_eq!(ordered_positions(&service, second.id), vec![0, 1]);
}

#[test]
fn playlist_reorder_persists_and_invalid_order_rolls_back() {
    let service = MusicService::in_memory().unwrap();
    let playlists = service.playlists();
    let playlist = playlists.create_playlist("Order", "").unwrap();
    let s1 = add_song(&service, "BV1ord000001", "A");
    let s2 = add_song(&service, "BV1ord000002", "B");
    let s3 = add_song(&service, "BV1ord000003", "C");
    playlists
        .add_songs_to_playlist(playlist.id, &[s1, s2, s3])
        .unwrap();

    playlists
        .reorder_playlist_songs(playlist.id, &[s3, s1, s2])
        .unwrap();
    assert_eq!(ordered_ids(&service, playlist.id), vec![s3, s1, s2]);
    assert_eq!(ordered_positions(&service, playlist.id), vec![0, 1, 2]);

    for invalid in [
        vec![s3, s1],
        vec![s3, s1, s2, 99999],
        vec![s3, s3, s2],
        vec![s1, s2, s3, s1],
        vec![],
    ] {
        let err = playlists
            .reorder_playlist_songs(playlist.id, &invalid)
            .unwrap_err();
        assert!(
            matches!(err, MusicError::InvalidPlaylistOrder(_)),
            "order={invalid:?}, err={err}"
        );
        // 失败后顺序保持不变。
        assert_eq!(ordered_ids(&service, playlist.id), vec![s3, s1, s2]);
        assert_eq!(ordered_positions(&service, playlist.id), vec![0, 1, 2]);
    }

    assert!(matches!(
        playlists
            .reorder_playlist_songs(99999, &[s1])
            .unwrap_err(),
        MusicError::PlaylistNotFound(99999)
    ));

    // 移除后重排，再抓取顺序确认持久化结果。
    assert_eq!(
        playlists
            .remove_song_from_playlist(playlist.id, s1)
            .unwrap()
            .removed,
        1
    );
    assert_eq!(ordered_ids(&service, playlist.id), vec![s3, s2]);
    assert_eq!(ordered_positions(&service, playlist.id), vec![0, 1]);
    playlists
        .reorder_playlist_songs(playlist.id, &[s2, s3])
        .unwrap();
    assert_eq!(ordered_ids(&service, playlist.id), vec![s2, s3]);
    assert_eq!(ordered_positions(&service, playlist.id), vec![0, 1]);
}
