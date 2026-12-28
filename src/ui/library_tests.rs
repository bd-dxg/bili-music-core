use bili_music_core::music::MusicService;
use bili_music_core::storage::StorageError;

use crate::ui::model::{ActiveView, WorkerCommand};
use crate::ui::service::execute;
use crate::ui::test_support::{Harness, add_song};

fn ordered_ids(harness: &Harness, playlist_id: i64) -> Vec<i64> {
    harness
        .service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect()
}

#[test]
fn empty_database_shows_empty_state_without_mock_songs() {
    let harness = Harness::in_memory();
    assert!(harness.state.songs.is_empty());
    assert_eq!(harness.state.total_songs, 0);
    assert!(harness.state.playlists.is_empty());
    assert!(!harness.state.view_loading);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.page_title, "音乐库");
    assert_eq!(snapshot.page_subtitle, "0 首歌曲");
    assert_eq!(snapshot.empty_title, "音乐库还是空的");
    assert!(snapshot.songs.is_empty());
    assert_eq!(snapshot.queue_items.len(), 0);
}

#[test]
fn multi_songs_display_title_artist_duration_favorite_and_count() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVlib000001", "晴天", "周杰伦", 269);
    let second = add_song(&service, "BVlib000002", "Lemon", "米津玄師", 255);
    service.favorites().add(first).unwrap();
    let harness = Harness::from_service(service);

    assert_eq!(harness.state.songs.len(), 2);
    assert_eq!(harness.state.total_songs, 2);
    let first_item = harness
        .state
        .songs
        .iter()
        .find(|song| song.id == first)
        .unwrap();
    assert_eq!(first_item.title, "晴天");
    assert_eq!(first_item.artist, "周杰伦");
    assert_eq!(first_item.duration, 269);
    assert!(first_item.favorite);
    let second_item = harness
        .state
        .songs
        .iter()
        .find(|song| song.id == second)
        .unwrap();
    assert!(!second_item.favorite);

    let snapshot = harness.snapshot();
    assert_eq!(snapshot.page_subtitle, "2 首歌曲");
    assert_eq!(snapshot.songs.len(), 2);
    assert_eq!(snapshot.songs[0].index_text, "1");
    assert_eq!(snapshot.queue_items.len(), 0);
}

#[test]
fn search_uses_service_results_and_clearing_restores_full_list() {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVsearch001", "晴天", "周杰伦", 269);
    add_song(&service, "BVsearch002", "Lemon", "米津玄師", 255);
    add_song(&service, "BVsearch003", "夜航星", "不才", 256);
    let mut harness = Harness::from_service(service);

    harness.state.edit_search("周杰伦");
    let commands = harness.state.request_search_refresh();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 1);
    assert_eq!(harness.state.songs[0].title, "晴天");
    assert_eq!(harness.state.total_songs, 1);
    assert_eq!(harness.snapshot().page_subtitle, "1 首歌曲");

    harness.state.edit_search("");
    let commands = harness.state.request_search_refresh();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 3);
    assert_eq!(harness.state.total_songs, 3);

    harness.state.edit_search("不存在");
    let commands = harness.state.request_search_refresh();
    harness.drive(commands);
    assert!(harness.state.songs.is_empty());
    assert_eq!(harness.snapshot().empty_title, "没有找到匹配的歌曲");
}

#[test]
fn library_pagination_append_loads_more_songs() {
    let service = MusicService::in_memory().unwrap();
    for index in 0..105 {
        add_song(
            &service,
            &format!("BVpage{index:05}"),
            &format!("分页歌曲 {index:03}"),
            "作者",
            120,
        );
    }
    let mut harness = Harness::from_service(service);
    assert_eq!(harness.state.songs.len(), 100);
    assert_eq!(harness.state.total_songs, 105);
    assert!(harness.snapshot().has_more);

    let commands = harness.state.load_more();
    harness.drive(commands);
    assert_eq!(harness.state.songs.len(), 105);
    assert!(!harness.snapshot().has_more);
    let unique: std::collections::HashSet<i64> =
        harness.state.songs.iter().map(|song| song.id).collect();
    assert_eq!(unique.len(), 105);
}

#[test]
fn deleting_song_updates_library_favorites_and_playlists() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVdel000001", "一", "作者", 100);
    let second = add_song(&service, "BVdel000002", "二", "作者", 100);
    service.favorites().add(first).unwrap();
    let playlist = service.playlists().create_playlist("测试歌单", "").unwrap();
    service
        .playlists()
        .add_songs_to_playlist(playlist.id, &[first, second])
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.state.select_song(first);

    harness.state.open_song_actions(first);
    assert!(harness.state.song_actions.is_some());
    harness.state.delete_song_from_actions();
    assert!(harness.snapshot().confirm_open);
    let commands = harness.state.accept_confirm_dialog();
    harness.drive(commands);

    assert!(harness.state.songs.iter().all(|song| song.id != first));
    assert!(
        !harness
            .snapshot()
            .songs
            .iter()
            .any(|song| song.id == first as i32)
    );
    assert_ne!(
        harness.state.current_song.as_ref().map(|song| song.id),
        Some(first)
    );
    assert_eq!(harness.service.library().song_count().unwrap(), 1);
    assert_eq!(harness.service.favorites().count().unwrap(), 0);
    assert_eq!(ordered_ids(&harness, playlist.id), vec![second]);
    let playlist_item = harness
        .state
        .playlists
        .iter()
        .find(|item| item.id == playlist.id)
        .unwrap();
    assert_eq!(playlist_item.song_count, 1);

    harness.refresh_favorites();
    assert!(harness.state.songs.is_empty());
    assert_eq!(harness.snapshot().empty_title, "还没有收藏歌曲");
}

#[test]
fn missing_song_and_playlist_operations_return_friendly_errors() {
    let service = MusicService::in_memory().unwrap();
    let song = add_song(&service, "BVerr000001", "存在", "作者", 100);
    let mut harness = Harness::from_service(service);
    assert_eq!(harness.state.active_view, ActiveView::Library);

    let event = execute(
        &harness.service,
        WorkerCommand::SetFavorite {
            song_id: 99999,
            favorite: true,
        },
    );
    let follow_ups = harness.state.handle_event(event);
    assert!(
        harness
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("歌曲不存在"))
    );
    harness.drive(follow_ups);

    let event = execute(
        &harness.service,
        WorkerCommand::DeletePlaylist { id: 99999 },
    );
    let follow_ups = harness.state.handle_event(event);
    assert!(
        harness
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("歌单不存在"))
    );
    harness.drive(follow_ups);

    let event = execute(
        &harness.service,
        WorkerCommand::RemoveSongFromPlaylist {
            playlist_id: 99999,
            song_id: song,
        },
    );
    let follow_ups = harness.state.handle_event(event);
    assert!(
        harness
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("歌单不存在"))
    );
    harness.drive(follow_ups);
}

#[test]
fn favorite_write_failure_keeps_real_state_and_shows_notice() {
    let service = MusicService::in_memory().unwrap();
    let song = add_song(&service, "BVfail00001", "失败测试", "作者", 100);
    service
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute_batch(
                "CREATE TRIGGER fail_favorite_insert BEFORE INSERT ON favorites \
                 BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    let mut harness = Harness::from_service(service);

    let commands = harness.state.request_toggle_favorite(song);
    harness.drive(commands);

    assert!(
        harness
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("音乐库"))
    );
    let song_state = harness
        .state
        .songs
        .iter()
        .find(|item| item.id == song)
        .unwrap();
    assert!(!song_state.favorite);
    assert!(!harness.service.favorites().is_favorite(song).unwrap());
    assert_eq!(harness.service.favorites().count().unwrap(), 0);
}

#[test]
fn database_read_failure_returns_friendly_error() {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVread00001", "数据", "作者", 100);
    service
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute_batch("DROP TABLE songs")?;
            Ok(())
        })
        .unwrap();
    let harness = Harness::from_service(service);
    assert!(harness.state.fatal_error.is_some());
    assert!(harness.state.notice.is_some());
    assert!(harness.state.songs.is_empty());
}
