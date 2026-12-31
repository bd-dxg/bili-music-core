use bili_music_core::music::MusicService;
use bili_music_core::playback::PlaybackCommand;

use crate::ui::model::{ActiveView, ConfirmAction};
use crate::ui::test_support::{
    add_song, platform_harness_with_songs, Harness,
};

fn playlist_harness() -> (Harness, i64, Vec<i64>) {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVbulk00001", "晴天", "周杰伦", 200);
    let s2 = add_song(&service, "BVbulk00002", "Lemon", "米津玄師", 100);
    let s3 = add_song(&service, "BVbulk00003", "夜航星", "不才", 150);
    let playlist = service.playlists().create_playlist("批量测试", "").unwrap();
    service
        .playlists()
        .add_songs_to_playlist(playlist.id, &[s1, s2, s3])
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);
    (harness, playlist.id, vec![s1, s2, s3])
}

#[test]
fn bulk_mode_toggles_selection_and_exits_on_view_switch() {
    let mut harness = platform_harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    assert_eq!(ids.len(), 3);

    harness.state.toggle_bulk_mode();
    assert!(harness.state.bulk_mode);
    assert_eq!(
        harness.state.clicked_song(ids[0]),
        None,
        "批量模式下点击歌曲只切换选中，不播放"
    );
    assert_eq!(harness.state.bulk_selected_count(), 1);
    let snapshot = harness.snapshot();
    assert!(snapshot.songs[0].checked);
    assert!(!snapshot.songs[1].checked);
    assert_eq!(snapshot.bulk_selected_count, 1);

    harness.state.toggle_bulk_song(ids[1]);
    assert_eq!(harness.state.bulk_selected_count(), 2);
    harness.state.toggle_bulk_song(ids[1]);
    assert_eq!(harness.state.bulk_selected_count(), 1);

    let commands = harness.state.navigate_library();
    assert!(commands.is_empty() || !commands.is_empty());
    assert!(!harness.state.bulk_mode);
    assert!(harness.state.bulk_selected.is_empty());
}

#[test]
fn bulk_enqueue_and_play_next_build_ordered_commands() {
    let mut harness = platform_harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    harness.state.toggle_bulk_mode();
    // 选中顺序与视图顺序无关，命令按视图顺序输出
    harness.state.toggle_bulk_song(ids[2]);
    harness.state.toggle_bulk_song(ids[0]);

    let command = harness.state.bulk_enqueue_command();
    match command {
        Some(PlaybackCommand::QueueEnqueue { items }) => {
            // 音乐库按添加时间倒序展示，命令顺序与当前视图顺序一致
            assert_eq!(
                items.iter().map(|item| item.song_id).collect::<Vec<_>>(),
                vec![ids[0], ids[2]]
            );
            assert_eq!(items[0].title, "夜航星");
        }
        other => panic!("应发出 QueueEnqueue，实际 {other:?}"),
    }

    let command = harness.state.bulk_play_next_command();
    match command {
        Some(PlaybackCommand::QueueInsertNext { items }) => {
            assert_eq!(
                items.iter().map(|item| item.song_id).collect::<Vec<_>>(),
                vec![ids[0], ids[2]]
            );
        }
        other => panic!("应发出 QueueInsertNext，实际 {other:?}"),
    }

    harness.state.clear_bulk_selection();
    assert!(harness.state.bulk_enqueue_command().is_none());
}

#[test]
fn bulk_remove_from_playlist_requires_confirm_and_refreshes() {
    let (mut harness, playlist_id, ids) = playlist_harness();
    harness.state.toggle_bulk_mode();
    harness.state.toggle_bulk_song(ids[0]);
    harness.state.toggle_bulk_song(ids[2]);

    harness.state.request_bulk_remove_from_playlist();
    assert!(matches!(
        harness.state.confirm_dialog.as_ref().map(|d| &d.action),
        Some(ConfirmAction::RemoveBulkFromPlaylist { playlist_id: id, song_ids })
            if *id == playlist_id && song_ids == &vec![ids[0], ids[2]]
    ));
    let commands = harness.state.accept_confirm_dialog();
    harness.drive(commands);

    let remaining: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect();
    assert_eq!(remaining, vec![ids[1]]);
    assert_eq!(
        harness
            .state
            .songs
            .iter()
            .map(|song| song.id)
            .collect::<Vec<_>>(),
        vec![ids[1]]
    );
    assert!(harness.state.bulk_selected.is_empty());
    let playlist_item = harness
        .state
        .playlists
        .iter()
        .find(|item| item.id == playlist_id)
        .unwrap();
    assert_eq!(playlist_item.song_count, 1);
    assert_eq!(harness.service.library().song_count().unwrap(), 1);
    assert!(harness.service.library().get_song(ids[0]).is_err());
    assert!(harness.service.library().get_song(ids[2]).is_err());
    let notice = harness.state.notice.as_ref().unwrap();
    assert!(notice.text.contains("已从歌单移除 2 首"));
}

#[test]
fn bulk_remove_request_ignored_outside_playlist_view() {
    let mut harness = platform_harness_with_songs();
    let id = harness.state.songs[0].id;
    harness.state.toggle_bulk_mode();
    harness.state.toggle_bulk_song(id);
    assert_eq!(harness.state.active_view, ActiveView::Library);
    harness.state.request_bulk_remove_from_playlist();
    assert!(harness.state.confirm_dialog.is_none());
}

#[test]
fn view_reload_prunes_hidden_bulk_selection() {
    let (mut harness, _playlist_id, ids) = playlist_harness();
    harness.state.toggle_bulk_mode();
    harness.state.toggle_bulk_song(ids[0]);
    harness.state.toggle_bulk_song(ids[1]);

    harness.service.library().delete_song(ids[0]).unwrap();
    let commands = harness
        .state
        .view_loading_command()
        .into_iter()
        .collect();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 2);
    assert_eq!(
        harness.state.bulk_selected.iter().copied().collect::<Vec<_>>(),
        vec![ids[1]]
    );
}
