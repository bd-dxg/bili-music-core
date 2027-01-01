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

#[test]
fn existing_bvid_cids_returns_pairs_for_given_bvids_only() {
    let service = MusicService::in_memory().unwrap();
    service
        .library()
        .add_song(NewSong::new("BV1GJ411x7h7", 100, "第一首"))
        .unwrap();
    service
        .library()
        .add_song(NewSong::new("BV1GJ411x7h7", 200, "第二首"))
        .unwrap();
    service
        .library()
        .add_song(NewSong::new("BV1ng4y1g7ZS", 300, "别的合集"))
        .unwrap();

    let found = service
        .library()
        .existing_bvid_cids(&["BV1GJ411x7h7".to_string()])
        .unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.contains(&("BV1GJ411x7h7".to_string(), 100)));
    assert!(found.contains(&("BV1GJ411x7h7".to_string(), 200)));
    // 不在查询列表里的 bvid 不应被返回。
    assert!(!found.contains(&("BV1ng4y1g7ZS".to_string(), 300)));

    // 空输入直接返回空集。
    assert!(service.library().existing_bvid_cids(&[]).unwrap().is_empty());
}

#[test]
fn existing_bvid_cids_batches_more_than_sql_parameter_limit() {
    let service = MusicService::in_memory().unwrap();
    // 存两首，分别在第一批与最后一批区间，验证跨批次结果都合并回来了。
    service
        .library()
        .add_song(NewSong::new("BVfirst00001", 1, "第一批"))
        .unwrap();
    service
        .library()
        .add_song(NewSong::new("BVlast000001", 2, "最后一批"))
        .unwrap();

    let mut bvids: Vec<String> = (0..1000).map(|i| format!("BVpad{i:07}")).collect();
    bvids[0] = "BVfirst00001".to_string();
    bvids[999] = "BVlast000001".to_string();

    let found = service.library().existing_bvid_cids(&bvids).unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.contains(&("BVfirst00001".to_string(), 1)));
    assert!(found.contains(&("BVlast000001".to_string(), 2)));
}
