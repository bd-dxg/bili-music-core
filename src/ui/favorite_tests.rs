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
