use bili_music_core::music::MusicService;
use bili_music_core::storage::StorageError;
use bili_music_core::storage::repositories::history as history_repo;

use crate::ui::model::{ActiveView, ConfirmAction};
use crate::ui::test_support::{Harness, add_song};

fn harness_with_history() -> (Harness, Vec<i64>) {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVhistv0001", "晴天", "周杰伦", 200);
    let second = add_song(&service, "BVhistv0002", "Lemon", "米津玄師", 100);
    let third = add_song(&service, "BVhistv0003", "夜航星", "不才", 150);
    service
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            history_repo::record(conn, first, 100, 0.0).map_err(StorageError::from)?;
            history_repo::record(conn, second, 300, 0.0).map_err(StorageError::from)?;
            history_repo::record(conn, third, 200, 0.0).map_err(StorageError::from)?;
            Ok(())
        })
        .unwrap();
    (Harness::from_service(service), vec![first, second, third])
}

#[test]
fn history_view_loads_newest_first_with_header_and_search() {
    let (mut harness, ids) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);
    assert_eq!(harness.state.active_view, ActiveView::History);
    assert_eq!(
        harness
            .state
            .songs
            .iter()
            .map(|song| song.id)
            .collect::<Vec<_>>(),
        vec![ids[1], ids[2], ids[0]]
    );
    assert_eq!(harness.state.total_songs, 3);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.page_title, "最近播放");
    assert_eq!(snapshot.active_nav, "history");
    assert_eq!(snapshot.page_subtitle, "3 首历史记录");
}

#[test]
fn clear_history_requires_confirm_and_refreshes_view() {
    let (mut harness, _) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 3);

    harness.state.request_clear_history();
    let dialog = harness.state.confirm_dialog.clone().unwrap();
    assert!(matches!(dialog.action, ConfirmAction::ClearHistory));
    let commands = harness.state.accept_confirm_dialog();
    assert!(matches!(
        commands.as_slice(),
        [crate::ui::model::WorkerCommand::ClearHistory]
    ));
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 0);
    assert_eq!(harness.state.total_songs, 0);
    assert_eq!(harness.service.history().count().unwrap(), 0);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.empty_title, "还没有播放历史");

    // 取消确认不会清空。
    let (mut harness, _) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);
    harness.state.request_clear_history();
    harness.state.cancel_confirm_dialog();
    assert_eq!(harness.state.songs.len(), 3);
}

#[test]
fn history_song_can_be_added_to_playlist_from_song_actions() {
    let (mut harness, ids) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);

    harness.state.open_create_playlist_dialog();
    let commands = harness.state.confirm_playlist_dialog("稍后再听", "");
    harness.drive(commands);
    let playlist_id = harness
        .state
        .playlists
        .iter()
        .find(|playlist| playlist.name == "稍后再听")
        .unwrap()
        .id;

    // 创建歌单后当前视图切到该歌单，这里回到最近播放再添加。
    let commands = harness.state.navigate_history();
    harness.drive(commands);

    harness.state.open_song_actions(ids[0]);
    assert!(!harness.snapshot().song_actions_can_remove);
    let commands = harness.state.add_song_to_playlist_from_actions(playlist_id);
    harness.drive(commands);

    let song_ids: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect();
    assert_eq!(song_ids, vec![ids[0]]);
    let playlist_item = harness
        .state
        .playlists
        .iter()
        .find(|playlist| playlist.id == playlist_id)
        .unwrap();
    assert_eq!(playlist_item.song_count, 1);
    assert!(harness.state.song_actions.is_none());
    assert!(
        harness
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("已添加 1 首歌曲"))
    );
    assert_eq!(harness.state.active_view, ActiveView::History);
}

#[test]
fn deleting_song_removes_it_from_history_view() {
    let (mut harness, ids) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);
    harness.service.library().delete_song(ids[1]).unwrap();
    let commands = harness
        .state
        .view_loading_command()
        .into_iter()
        .collect();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 2);
    assert!(harness.state.songs.iter().all(|song| song.id != ids[1]));
}

#[test]
fn playing_song_records_history_and_refreshes_history_view() {
    let (mut harness, ids) = harness_with_history();
    let commands = harness.state.navigate_history();
    harness.drive(commands);
    let item_source = harness.state.songs[0].clone();
    let item = bili_music_core::playback::PlaybackItem {
        song_id: item_source.id,
        bvid: item_source.bvid.clone(),
        cid: item_source.cid,
        title: item_source.title.clone(),
        artist: item_source.artist.clone(),
        duration: item_source.duration,
        favorite: item_source.favorite,
        accent: item_source.accent,
        cover: item_source.cover.clone(),
    };
    harness
        .state
        .handle_playback_event(bili_music_core::playback::PlaybackEvent::Queue(
            bili_music_core::playback::QueueSnapshot {
                items: vec![item.clone()],
                current_index: Some(0),
                preview: None,
                status: bili_music_core::playback::PlaybackStatus::Playing,
                mode: bili_music_core::queue::PlayMode::RepeatAll,
                volume: 0.7,
            },
        ));
    let pending = harness.state.take_pending_worker();
    harness.drive(pending);
    let entries = harness.service.history().list_all().unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().any(|entry| entry.song.id == item.song_id));
    assert!(ids.contains(&item.song_id));
}
