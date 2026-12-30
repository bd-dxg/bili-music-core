use bili_music_core::music::MusicService;

use crate::ui::test_support::{Harness, add_song};

fn song_ids(harness: &Harness) -> Vec<i64> {
    harness.state.songs.iter().map(|song| song.id).collect()
}

#[test]
fn favorite_and_unfavorite_through_controller_updates_service_and_ui() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfav000001", "晴天", "周杰伦", 269);
    let second = add_song(&service, "BVfav000002", "Lemon", "米津玄師", 255);
    let mut harness = Harness::from_service(service);

    let commands = harness.state.request_toggle_favorite(first);
    harness.drive(commands);
    assert!(harness.service.favorites().is_favorite(first).unwrap());
    assert_eq!(harness.service.favorites().count().unwrap(), 1);
    assert!(
        harness
            .state
            .songs
            .iter()
            .find(|song| song.id == first)
            .unwrap()
            .favorite
    );
    assert!(
        !harness
            .state
            .songs
            .iter()
            .find(|song| song.id == second)
            .unwrap()
            .favorite
    );

    harness.state.select_song(first);
    assert!(harness.snapshot().current_favorite);
    let commands = harness.state.request_toggle_current_favorite();
    harness.drive(commands);
    assert!(!harness.service.favorites().is_favorite(first).unwrap());
    assert_eq!(harness.service.favorites().count().unwrap(), 0);
    assert!(!harness.snapshot().current_favorite);
    assert!(
        !harness
            .state
            .songs
            .iter()
            .find(|song| song.id == first)
            .unwrap()
            .favorite
    );
}

#[test]
fn favorites_view_lists_real_favorites_and_updates_after_toggle() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfavv00001", "一", "作者", 100);
    let second = add_song(&service, "BVfavv00002", "二", "作者", 100);
    service.favorites().add(first).unwrap();
    let mut harness = Harness::from_service(service);

    harness.refresh_favorites();
    assert_eq!(song_ids(&harness), vec![first]);
    assert_eq!(harness.snapshot().page_title, "我喜欢的");
    assert_eq!(harness.snapshot().page_subtitle, "1 首收藏歌曲");

    let commands = harness.state.request_toggle_favorite(first);
    harness.drive(commands);
    assert!(harness.state.songs.is_empty());
    assert_eq!(harness.state.total_songs, 0);
    assert_eq!(harness.service.favorites().count().unwrap(), 0);
    assert_eq!(harness.snapshot().empty_title, "还没有收藏歌曲");

    harness.refresh_library();
    let commands = harness.state.request_toggle_favorite(second);
    harness.drive(commands);
    harness.refresh_favorites();
    assert_eq!(song_ids(&harness), vec![second]);
}

#[test]
fn favorite_state_reloads_from_database_after_navigation() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfavr00001", "重载收藏", "作者", 100);
    service.favorites().add(first).unwrap();
    let mut harness = Harness::from_service(service);

    for _ in 0..2 {
        harness.refresh_library();
        let item = harness
            .state
            .songs
            .iter()
            .find(|song| song.id == first)
            .unwrap();
        assert!(item.favorite);
        harness.refresh_favorites();
        assert_eq!(song_ids(&harness), vec![first]);
    }
}

#[test]
fn deleting_song_updates_favorites_view_immediately() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfavd00001", "待删除", "作者", 100);
    let second = add_song(&service, "BVfavd00002", "保留", "作者", 100);
    service.favorites().add(first).unwrap();
    service.favorites().add(second).unwrap();
    let mut harness = Harness::from_service(service);
    harness.refresh_favorites();
    assert_eq!(harness.state.songs.len(), 2);

    harness.state.open_song_actions(first);
    harness.state.delete_song_from_actions();
    let commands = harness.state.accept_confirm_dialog();
    harness.drive(commands);

    assert_eq!(song_ids(&harness), vec![second]);
    assert_eq!(harness.state.total_songs, 1);
    assert_eq!(harness.service.favorites().count().unwrap(), 1);
    assert!(harness.service.favorites().is_favorite(second).unwrap());
    assert!(harness.service.library().get_song(first).is_err());
}

#[test]
fn favorites_playlist_exposes_count_in_sidebar_and_is_protected() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfavs00001", "一", "作者", 100);
    let second = add_song(&service, "BVfavs00002", "二", "作者", 100);
    let mut harness = Harness::from_service(service);

    let favorites_id = harness
        .state
        .playlists
        .iter()
        .find(|playlist| playlist.is_favorites)
        .expect("系统歌单应存在")
        .id;
    let count_text = |harness: &Harness| -> String {
        harness
            .snapshot()
            .playlists
            .iter()
            .find(|playlist| playlist.is_favorites)
            .unwrap()
            .count_text
            .to_string()
    };
    assert_eq!(count_text(&harness), "0 首");

    let commands = harness.state.request_toggle_favorite(first);
    harness.drive(commands);
    assert_eq!(count_text(&harness), "1 首");
    let commands = harness.state.request_toggle_favorite(second);
    harness.drive(commands);
    assert_eq!(count_text(&harness), "2 首");

    harness.refresh_favorites();
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.page_title, "我喜欢的");
    assert_eq!(snapshot.page_subtitle, "2 首收藏歌曲");
    assert_eq!(snapshot.active_nav, "playlist");
    assert_eq!(snapshot.active_playlist_id, favorites_id as i32);
    assert!(
        snapshot
            .playlists
            .iter()
            .find(|playlist| playlist.is_favorites)
            .unwrap()
            .selected
    );

    assert!(harness.state.open_edit_playlist_dialog(favorites_id).is_none());
    assert!(
        harness
            .service
            .playlists()
            .update_playlist(favorites_id, Some("改名"), None)
            .is_err()
    );
    assert!(
        harness
            .service
            .playlists()
            .delete_playlist(favorites_id)
            .is_err()
    );
}

#[test]
fn removing_song_from_favorites_playlist_clears_favorite_flag() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVfavr00011", "一", "作者", 100);
    service.favorites().add(first).unwrap();
    let mut harness = Harness::from_service(service);
    harness.refresh_favorites();
    assert!(harness.snapshot().current_favorite);

    harness.state.open_song_actions(first);
    let commands = harness.state.remove_song_from_playlist_action();
    harness.drive(commands);

    assert!(harness.state.songs.is_empty());
    assert!(!harness.service.favorites().is_favorite(first).unwrap());
    assert!(!harness.snapshot().current_favorite);
    let count_text = harness
        .snapshot()
        .playlists
        .iter()
        .find(|playlist| playlist.is_favorites)
        .map(|playlist| playlist.count_text.to_string())
        .unwrap();
    assert_eq!(count_text, "0 首");
}
