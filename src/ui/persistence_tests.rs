use bili_music_core::music::MusicService;

use crate::ui::model::ActiveView;
use crate::ui::test_support::{Harness, TempDir, add_song};

#[test]
fn library_favorites_playlists_and_order_survive_reopen() {
    let dir = TempDir::new("persistence");
    let path = dir.path().join("library.db");
    let playlist_id;
    let first;
    let second;
    {
        let service = MusicService::open(&path).unwrap();
        first = add_song(&service, "BVper000001", "第一首", "作者甲", 200);
        second = add_song(&service, "BVper000002", "第二首", "作者乙", 210);
        service.favorites().add(first).unwrap();
        let mut harness = Harness::from_service(service);

        harness.state.open_create_playlist_dialog();
        let commands = harness
            .state
            .confirm_playlist_dialog("持久化歌单", "重启后保留");
        harness.drive(commands);
        playlist_id = harness
            .state
            .playlists
            .iter()
            .find(|playlist| playlist.name == "持久化歌单")
            .unwrap()
            .id;

        let commands = harness.state.open_add_songs_dialog();
        harness.drive(commands);
        harness.state.toggle_add_candidate(second);
        let commands = harness.state.confirm_add_songs();
        harness.drive(commands);

        let commands = harness.state.request_toggle_favorite(second);
        harness.drive(commands);
        let created = harness
            .state
            .playlists
            .iter()
            .find(|playlist| playlist.id == playlist_id)
            .unwrap();
        assert_eq!(created.song_count, 1);
        assert!(created.name == "持久化歌单");
    }

    {
        let mut harness = Harness::open(&path);
        assert_eq!(harness.state.songs.len(), 2);
        assert_eq!(harness.state.total_songs, 2);
        let loaded_first = harness
            .state
            .songs
            .iter()
            .find(|song| song.id == first)
            .unwrap();
        assert_eq!(loaded_first.title, "第一首");
        assert!(loaded_first.favorite);
        let loaded_second = harness
            .state
            .songs
            .iter()
            .find(|song| song.id == second)
            .unwrap();
        assert_eq!(loaded_second.title, "第二首");
        assert!(loaded_second.favorite);
        assert_eq!(harness.state.playlists.len(), 2);
        assert!(harness.state.playlists[0].is_favorites);
        assert_eq!(harness.state.playlists[0].song_count, 2);
        let restored = harness
            .state
            .playlists
            .iter()
            .find(|playlist| playlist.id == playlist_id)
            .unwrap();
        assert_eq!(restored.id, playlist_id);
        assert_eq!(restored.name, "持久化歌单");
        assert_eq!(restored.description, "重启后保留");
        assert_eq!(restored.song_count, 1);

        harness.open_playlist(playlist_id);
        assert_eq!(harness.state.active_view, ActiveView::Playlist(playlist_id));
        assert_eq!(
            harness
                .state
                .songs
                .iter()
                .map(|song| song.id)
                .collect::<Vec<_>>(),
            vec![second]
        );
        harness.refresh_favorites();
        let favorite_ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
        assert_eq!(favorite_ids.len(), 2);
        assert!(favorite_ids.contains(&first));
        assert!(favorite_ids.contains(&second));
    }
}

#[test]
fn reopen_database_preserves_playlist_song_order() {
    let dir = TempDir::new("order");
    let path = dir.path().join("library.db");
    let playlist_id;
    let expected;
    {
        let service = MusicService::open(&path).unwrap();
        let s1 = add_song(&service, "BVordr00001", "一", "作者", 100);
        let s2 = add_song(&service, "BVordr00002", "二", "作者", 100);
        let s3 = add_song(&service, "BVordr00003", "三", "作者", 100);
        let playlist = service.playlists().create_playlist("顺序", "").unwrap();
        playlist_id = playlist.id;
        service
            .playlists()
            .add_songs_to_playlist(playlist_id, &[s3, s1, s2])
            .unwrap();
        expected = vec![s3, s1, s2];
        let mut harness = Harness::from_service(service);
        harness.open_playlist(playlist_id);
        assert_eq!(
            harness
                .state
                .songs
                .iter()
                .map(|song| song.id)
                .collect::<Vec<_>>(),
            expected
        );
    }

    let mut harness = Harness::open(&path);
    harness.open_playlist(playlist_id);
    assert_eq!(
        harness
            .state
            .songs
            .iter()
            .map(|song| song.id)
            .collect::<Vec<_>>(),
        expected
    );
    let stored: Vec<i64> = service_playlist_ids(&path, playlist_id);
    assert_eq!(stored, expected);
}

fn service_playlist_ids(path: &std::path::Path, playlist_id: i64) -> Vec<i64> {
    let service = MusicService::open(path).unwrap();
    service
        .playlists()
        .playlist_songs(playlist_id)
        .unwrap()
        .into_iter()
        .map(|item| item.song.id)
        .collect()
}
