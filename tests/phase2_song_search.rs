mod phase2_common;
use bili_music_core::music::MusicError;
use bili_music_core::music::models::{PageRequest, SongSort, SongUpdate};
use phase2_common::{library, song};

#[test]
fn song_list_filter_sort_paginate_and_fts_sync() {
    let lib = library();
    let a = lib
        .add_song(song("BV1list000001", 1, "Alpha Song", "DJ Mix"))
        .unwrap();
    let b = lib
        .add_song(song("BV1list000002", 2, "Beta Track", "Singer Two"))
        .unwrap();
    let c = lib
        .add_song(song("BV1list000003", 3, "Gamma 中文歌曲", "DJ 中文"))
        .unwrap();
    let d = lib
        .add_song(song("BV1list000004", 4, "Delta Song", "Band"))
        .unwrap();

    let page = lib
        .list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(page.total, 4);
    let ids: Vec<i64> = page.items.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![d.id, c.id, b.id, a.id]);

    let asc = lib
        .list_songs(None, SongSort::CreatedAtAsc, PageRequest::new(10, 0))
        .unwrap();
    let ids: Vec<i64> = asc.items.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![a.id, b.id, c.id, d.id]);

    let title_asc = lib
        .list_songs(None, SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    let titles: Vec<&str> = title_asc.items.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["Alpha Song", "Beta Track", "Delta Song", "Gamma 中文歌曲"]
    );
    let title_desc = lib
        .list_songs(None, SongSort::TitleDesc, PageRequest::new(10, 0))
        .unwrap();
    let titles: Vec<&str> = title_desc.items.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["Gamma 中文歌曲", "Delta Song", "Beta Track", "Alpha Song"]
    );

    let first_two = lib
        .list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(2, 0))
        .unwrap();
    assert_eq!(first_two.total, 4);
    assert_eq!(first_two.items.len(), 2);
    assert_eq!(first_two.items[0].id, d.id);
    assert_eq!(first_two.items[1].id, c.id);
    let next_two = lib
        .list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(2, 2))
        .unwrap();
    assert_eq!(next_two.total, 4);
    assert_eq!(next_two.items[0].id, b.id);
    assert_eq!(next_two.items[1].id, a.id);

    let blank = lib
        .list_songs(
            Some("   "),
            SongSort::CreatedAtDesc,
            PageRequest::new(10, 0),
        )
        .unwrap();
    assert_eq!(blank.total, 4);

    // 3 个字符及以上走 FTS5 trigram。
    let fts_cn = lib
        .list_songs(Some("中文歌"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(fts_cn.total, 1);
    assert_eq!(fts_cn.items[0].id, c.id);

    let fts_bvid = lib
        .list_songs(
            Some("list000002"),
            SongSort::TitleAsc,
            PageRequest::new(10, 0),
        )
        .unwrap();
    assert_eq!(fts_bvid.total, 1);
    assert_eq!(fts_bvid.items[0].id, b.id);

    // 少于 3 个字符退回 LIKE 过滤。
    let short_cn = lib
        .list_songs(Some("中文"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(short_cn.total, 1);
    assert_eq!(short_cn.items[0].id, c.id);
    let short_artist = lib
        .list_songs(Some("DJ"), SongSort::CreatedAtDesc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(short_artist.total, 2);
    assert_eq!(short_artist.items[0].id, c.id);
    assert_eq!(short_artist.items[1].id, a.id);

    let wildcard = lib
        .list_songs(Some("%"), SongSort::CreatedAtDesc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(wildcard.total, 0);
    let quote = lib
        .list_songs(
            Some("Quote\"Test"),
            SongSort::CreatedAtDesc,
            PageRequest::new(10, 0),
        )
        .unwrap();
    assert_eq!(quote.total, 0);

    // 更新标题后 FTS 索引同步。
    lib.update_song(
        a.id,
        SongUpdate {
            title: Some("Omega 曲目".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    let old = lib
        .list_songs(Some("Alpha"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(old.total, 0);
    let new = lib
        .list_songs(Some("Omega"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(new.total, 1);
    assert_eq!(new.items[0].id, a.id);

    // 删除歌曲后列表与 FTS 都清理。
    lib.delete_song(d.id).unwrap();
    let deleted = lib
        .list_songs(Some("Delta"), SongSort::TitleAsc, PageRequest::new(10, 0))
        .unwrap();
    assert_eq!(deleted.total, 0);
    assert_eq!(lib.song_count().unwrap(), 3);

    assert!(matches!(
        lib.list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(0, 0))
            .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    assert!(matches!(
        lib.list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(1001, 0))
            .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
}
