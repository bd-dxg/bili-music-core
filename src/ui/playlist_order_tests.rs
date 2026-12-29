use bili_music_core::music::{
    MusicService, SETTING_FAVORITES_ORDER, SETTING_LIBRARY_ORDER,
};

use crate::ui::model::WorkerCommand;
use crate::ui::test_support::{add_song, Harness};

fn setup() -> (Harness, i64, Vec<i64>) {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVord0000001", "一", "作者", 100);
    let s2 = add_song(&service, "BVord0000002", "二", "作者", 100);
    let s3 = add_song(&service, "BVord0000003", "三", "作者", 100);
    let playlist = service.playlists().create_playlist("排序测试", "").unwrap();
    service
        .playlists()
        .add_songs_to_playlist(playlist.id, &[s1, s2, s3])
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);
    (harness, playlist.id, vec![s1, s2, s3])
}

fn view_ids(harness: &Harness) -> Vec<i64> {
    harness.state.songs.iter().map(|song| song.id).collect()
}

#[test]
fn move_playlist_song_persists_new_order() {
    let (mut harness, playlist_id, ids) = setup();
    let commands = harness.state.reorder_songs_command(0, 2);
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::MovePlaylistSong { from_index: 0, to_index: 2, .. }]
    ));
    harness.drive(commands);

    let expected = vec![ids[1], ids[2], ids[0]];
    assert_eq!(view_ids(&harness), expected);
    let stored: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect();
    assert_eq!(stored, expected);
    let positions: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.position)
        .collect();
    assert_eq!(positions, vec![0, 1, 2]);

    let commands = harness.state.reorder_songs_command(2, 0);
    harness.drive(commands);
    assert_eq!(view_ids(&harness), vec![ids[0], ids[1], ids[2]]);
}

#[test]
fn move_playlist_song_rejects_invalid_context() {
    let (mut harness, _playlist_id, _ids) = setup();
    assert!(harness.state.reorder_songs_command(1, 1).is_empty());
    assert!(harness.state.reorder_songs_command(0, 9).is_empty());
    assert!(harness.state.reorder_songs_command(9, 0).is_empty());

    harness.state.edit_search("一");
    assert!(harness.state.reorder_songs_command(0, 1).is_empty());
    harness.state.edit_search("");

    harness.state.toggle_bulk_mode();
    assert!(harness.state.reorder_songs_command(0, 1).is_empty());
    harness.state.toggle_bulk_mode();

    harness.state.exit_bulk_mode();
    harness.state.active_view = crate::ui::model::ActiveView::History;
    assert!(harness.state.reorder_songs_command(0, 1).is_empty());
}

#[test]
fn move_playlist_song_out_of_range_backend_errors_without_corrupting_order() {
    let (mut harness, playlist_id, ids) = setup();
    let event = crate::ui::service::execute(
        &harness.service,
        WorkerCommand::MovePlaylistSong {
            playlist_id,
            from_index: 0,
            to_index: 99,
        },
    );
    let commands = harness.state.handle_event(event);
    assert!(harness.state.notice.as_ref().is_some_and(|n| n.is_error));
    assert_eq!(view_ids(&harness), ids);
    let stored: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect();
    assert_eq!(stored, ids);
    let _ = commands;
}

#[test]
fn library_move_persists_custom_order_and_puts_new_song_first() {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVlib0000001", "甲", "作者", 100);
    add_song(&service, "BVlib0000002", "乙", "作者", 100);
    let s3 = add_song(&service, "BVlib0000003", "丙", "作者", 100);
    let mut harness = Harness::from_service(service);
    // 默认添加时间倒序（同秒内按 id 倒序）
    let default_ids = view_ids(&harness);
    assert_eq!(default_ids.len(), 3);
    let s1 = default_ids[2];
    let s2 = default_ids[1];

    let commands = harness.state.reorder_songs_command(0, 2);
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::MoveLibrarySong { from_index: 0, to_index: 2 }]
    ));
    harness.drive(commands);
    let expected = vec![s2, s1, s3];
    assert_eq!(view_ids(&harness), expected);
    assert_eq!(
        harness
            .service
            .preferences()
            .load_custom_order(SETTING_LIBRARY_ORDER)
            .unwrap(),
        Some(expected.clone())
    );

    harness.refresh_library();
    assert_eq!(view_ids(&harness), expected);

    let s4 = add_song(&harness.service, "BVlib0000004", "丁", "作者", 100);
    harness.refresh_library();
    assert_eq!(view_ids(&harness), vec![s4, s2, s1, s3]);
}

#[test]
fn favorites_move_persists_custom_order() {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVfav0000001", "甲", "作者", 100);
    let s2 = add_song(&service, "BVfav0000002", "乙", "作者", 100);
    let s3 = add_song(&service, "BVfav0000003", "丙", "作者", 100);
    for id in [s1, s2, s3] {
        service.favorites().add(id).unwrap();
    }
    let mut harness = Harness::from_service(service);
    let commands = harness.state.navigate_favorites();
    harness.drive(commands);
    assert_eq!(view_ids(&harness), vec![s3, s2, s1]);

    let commands = harness.state.reorder_songs_command(0, 2);
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::MoveFavoriteSong { from_index: 0, to_index: 2 }]
    ));
    harness.drive(commands);
    assert_eq!(view_ids(&harness), vec![s2, s1, s3]);
    assert_eq!(
        harness
            .service
            .preferences()
            .load_custom_order(SETTING_FAVORITES_ORDER)
            .unwrap(),
        Some(vec![s2, s1, s3])
    );
    harness.refresh_favorites();
    assert_eq!(view_ids(&harness), vec![s2, s1, s3]);
}

#[test]
fn library_move_rejected_while_searching_or_bulk() {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVlibr000001", "甲", "作者", 100);
    add_song(&service, "BVlibr000002", "乙", "作者", 100);
    let mut harness = Harness::from_service(service);
    harness.state.edit_search("甲");
    assert!(harness.state.reorder_songs_command(0, 1).is_empty());
    harness.state.edit_search("");
    harness.state.toggle_bulk_mode();
    assert!(harness.state.reorder_songs_command(0, 1).is_empty());
}
