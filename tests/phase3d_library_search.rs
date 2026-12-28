use bili_music_core::music::MusicService;
use bili_music_core::music::models::NewSong;

#[test]
fn find_by_bvid_cid_matches_existing_pair_only() {
    let service = MusicService::in_memory().unwrap();
    let mut new = NewSong::new("BV1GJ411x7h7", 137649199, "测试歌曲");
    new.artist = "UP主".to_string();
    new.duration = 213;
    let song = service.library().add_song(new).unwrap();

    let found = service
        .library()
        .find_by_bvid_cid("BV1GJ411x7h7", 137649199)
        .unwrap()
        .expect("已存在歌曲应能查到");
    assert_eq!(found.id, song.id);
    assert_eq!(found.title, "测试歌曲");
    assert_eq!(found.artist, "UP主");
    assert_eq!(found.duration, 213);

    assert!(
        service
            .library()
            .find_by_bvid_cid("BV1GJ411x7h7", 1)
            .unwrap()
            .is_none()
    );
    assert!(
        service
            .library()
            .find_by_bvid_cid("BV1ng4y1g7ZS", 137649199)
            .unwrap()
            .is_none()
    );
}
