mod phase2_common;
use bili_music_core::music::MusicError;
use bili_music_core::music::models::SongUpdate;
use phase2_common::{library, song};

#[test]
fn song_add_duplicate_detection_and_validation() {
    let lib = library();
    let mut input = song("  BV1add000001 ", 1001, "  Alpha Song  ", "  UP 主  ");
    input.extra_json = None;
    let created = lib.add_song(input).unwrap();
    assert!(created.id > 0);
    assert_eq!(created.bvid, "BV1add000001");
    assert_eq!(created.title, "Alpha Song");
    assert_eq!(created.artist, "UP 主");
    assert_eq!(created.extra_json, "{}");
    assert!(created.created_at > 0);
    assert_eq!(created.created_at, created.updated_at);

    // 同一 bvid + cid 拒绝重复。
    let err = lib
        .add_song(song("BV1add000001", 1001, "重复歌曲", "UP"))
        .unwrap_err();
    assert!(matches!(err, MusicError::DuplicateSong { .. }));

    // 同一 bvid 不同 cid、不同 bvid 同 cid 均独立识别。
    let other_cid = lib
        .add_song(song("BV1add000001", 1002, "不同分P", "UP"))
        .unwrap();
    let other_bvid = lib
        .add_song(song("BV1add000002", 1001, "不同视频", "UP"))
        .unwrap();
    assert_ne!(other_cid.id, created.id);
    assert_ne!(other_bvid.id, created.id);
    assert_eq!(lib.song_count().unwrap(), 3);

    // 非法字段拒绝。
    for bad in [
        song("", 1, "标题", "UP"),
        song("   ", 1, "标题", "UP"),
        song("BV1bad000001", 0, "标题", "UP"),
        song("BV1bad000001", -5, "标题", "UP"),
        song("BV1bad000001", 1, "", "UP"),
        song("BV1bad000001", 1, "   ", "UP"),
    ] {
        let err = lib.add_song(bad).unwrap_err();
        assert!(matches!(err, MusicError::InvalidInput(_)), "err={err}");
    }
    let mut negative = song("BV1bad000002", 1, "标题", "UP");
    negative.duration = -1;
    assert!(matches!(
        lib.add_song(negative).unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    let mut bad_json = song("BV1bad000003", 1, "标题", "UP");
    bad_json.extra_json = Some("not json".to_string());
    assert!(matches!(
        lib.add_song(bad_json).unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    let mut array_json = song("BV1bad000004", 1, "标题", "UP");
    array_json.extra_json = Some("[1,2,3]".to_string());
    assert!(matches!(
        lib.add_song(array_json).unwrap_err(),
        MusicError::InvalidInput(_)
    ));
}

#[test]
fn song_get_update_delete_and_errors() {
    let lib = library();
    let created = lib
        .add_song(song("BV1upd000001", 1, "原标题", "原UP"))
        .unwrap();

    let updated = lib
        .update_song(
            created.id,
            SongUpdate {
                title: Some("  新标题  ".to_string()),
                artist: Some("新UP".to_string()),
                cover: Some("https://example.com/new.jpg".to_string()),
                duration: Some(0),
                extra_json: Some("{\"source\":\"bilibili\"}".to_string()),
            },
        )
        .unwrap();
    assert_eq!(updated.title, "新标题");
    assert_eq!(updated.artist, "新UP");
    assert_eq!(updated.duration, 0);
    assert_eq!(updated.extra_json, "{\"source\":\"bilibili\"}");
    assert_eq!(updated.bvid, created.bvid);

    assert!(matches!(
        lib.update_song(
            created.id,
            SongUpdate {
                title: Some("  ".to_string()),
                ..Default::default()
            }
        )
        .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    assert!(matches!(
        lib.update_song(
            created.id,
            SongUpdate {
                duration: Some(-10),
                ..Default::default()
            }
        )
        .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    assert!(matches!(
        lib.update_song(
            created.id,
            SongUpdate {
                extra_json: Some("[]".to_string()),
                ..Default::default()
            }
        )
        .unwrap_err(),
        MusicError::InvalidInput(_)
    ));
    assert!(matches!(
        lib.get_song(99999).unwrap_err(),
        MusicError::SongNotFound(99999)
    ));
    assert!(matches!(
        lib.update_song(99999, SongUpdate::default()).unwrap_err(),
        MusicError::SongNotFound(99999)
    ));
    assert!(matches!(
        lib.delete_song(99999).unwrap_err(),
        MusicError::SongNotFound(99999)
    ));

    lib.delete_song(created.id).unwrap();
    assert!(matches!(
        lib.get_song(created.id).unwrap_err(),
        MusicError::SongNotFound(_)
    ));
    assert_eq!(lib.song_count().unwrap(), 0);
}
