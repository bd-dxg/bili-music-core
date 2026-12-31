use bili_music_core::music::MusicService;

use crate::ui::model::{ActiveView, PlaylistDialogMode};
use crate::ui::test_support::{Harness, add_song};
#[test]
fn create_playlist_validates_blank_name_and_refreshes_navigation() {
    let mut harness = Harness::in_memory();
    harness.state.open_create_playlist_dialog();
    assert!(harness.snapshot().playlist_dialog_open);

    let commands = harness.state.confirm_playlist_dialog("   ", "描述");
    harness.drive(commands);
    assert!(harness.state.playlist_dialog.is_some());
    assert!(
        harness
            .state
            .playlist_dialog_error
            .contains("歌单名称不能为空")
    );
    assert!(
        harness
            .service
            .playlists()
            .list_playlists()
            .unwrap()
            .iter()
            .all(|playlist| playlist.is_favorites)
    );
    let snapshot = harness.snapshot();
    assert!(snapshot.playlist_dialog_open);
    assert!(snapshot.playlist_dialog_error.contains("歌单名称不能为空"));

    let commands = harness
        .state
        .confirm_playlist_dialog("  新歌单  ", "  测试描述  ");
    harness.drive(commands);
    assert!(harness.state.playlist_dialog.is_none());
    assert_eq!(harness.state.playlists.len(), 2);
    let playlist = harness
        .state
        .playlists
        .iter()
        .find(|playlist| !playlist.is_favorites)
        .unwrap();
    assert_eq!(playlist.name, "新歌单");
    assert_eq!(playlist.description, "测试描述");
    assert_eq!(playlist.song_count, 0);
    assert_eq!(harness.state.active_view, ActiveView::Playlist(playlist.id));
    assert_eq!(harness.snapshot().page_title, "新歌单");
    let stored = harness
        .service
        .playlists()
        .get_playlist(playlist.id)
        .unwrap();
    assert_eq!(stored.playlist.name, "新歌单");
    assert!(stored.songs.is_empty());
}

#[test]
fn rename_playlist_keeps_id_and_updates_nav_and_title() {
    let service = MusicService::in_memory().unwrap();
    let playlist = service
        .playlists()
        .create_playlist("旧名字", "旧描述")
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);

    let prefill = harness
        .state
        .open_edit_playlist_dialog(playlist.id)
        .unwrap();
    assert_eq!(prefill, ("旧名字".to_string(), "旧描述".to_string()));
    assert!(matches!(
        harness.state.playlist_dialog_mode(),
        Some(PlaylistDialogMode::Edit { id }) if id == playlist.id
    ));

    let commands = harness.state.confirm_playlist_dialog("新名字", "新描述");
    harness.drive(commands);
    assert!(harness.state.playlist_dialog.is_none());
    assert_eq!(harness.state.playlists.len(), 2);
    let renamed = harness
        .state
        .playlists
        .iter()
        .find(|item| item.id == playlist.id)
        .unwrap();
    assert_eq!(renamed.id, playlist.id);
    assert_eq!(renamed.name, "新名字");
    assert_eq!(harness.snapshot().page_title, "新名字");
    assert_eq!(
        harness
            .service
            .playlists()
            .get_playlist(playlist.id)
            .unwrap()
            .playlist
            .name,
        "新名字"
    );

    assert!(
        harness
            .state
            .open_edit_playlist_dialog(playlist.id)
            .is_some()
    );
    let commands = harness.state.confirm_playlist_dialog("  ", "");
    harness.drive(commands);
    assert!(harness.state.playlist_dialog.is_some());
    assert!(
        harness
            .state
            .playlist_dialog_error
            .contains("歌单名称不能为空")
    );
    assert_eq!(
        harness
            .service
            .playlists()
            .get_playlist(playlist.id)
            .unwrap()
            .playlist
            .name,
        "新名字"
    );
}

#[test]
fn delete_playlist_removes_orphan_songs_and_returns_to_library() {
    let service = MusicService::in_memory().unwrap();
    let song = add_song(&service, "BVpld000001", "孤儿歌曲", "作者", 100);
    let kept = add_song(&service, "BVpld000002", "保留歌曲", "作者", 100);
    service.favorites().add(kept).unwrap();
    let playlist = service.playlists().create_playlist("删除我", "").unwrap();
    service
        .playlists()
        .add_song_to_playlist(playlist.id, song)
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);
    assert_eq!(harness.snapshot().page_title, "删除我");

    harness.state.open_edit_playlist_dialog(playlist.id);
    harness.state.request_delete_playlist_from_dialog();
    assert!(harness.state.playlist_dialog.is_none());
    assert!(harness.snapshot().confirm_open);
    assert_eq!(harness.snapshot().confirm_title, "删除歌单");
    assert!(
        harness
            .snapshot()
            .confirm_message
            .contains("只属于这个歌单的歌曲会从本地一并移除")
    );

    harness.state.cancel_confirm_dialog();
    assert_eq!(harness.service.playlists().list_playlists().unwrap().len(), 2);

    harness.state.open_edit_playlist_dialog(playlist.id);
    harness.state.request_delete_playlist_from_dialog();
    let commands = harness.state.accept_confirm_dialog();
    harness.drive(commands);

    assert_eq!(harness.state.active_view, ActiveView::Library);
    assert_eq!(harness.state.playlists.len(), 1);
    assert!(harness.state.playlists[0].is_favorites);
    assert_eq!(
        harness.state.songs.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![kept]
    );
    assert!(harness.service.library().get_song(song).is_err());
    assert_eq!(
        harness.service.playlists().list_playlists().unwrap().len(),
        1
    );
    assert_eq!(harness.service.library().song_count().unwrap(), 1);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.active_nav, "library");
    assert!(!snapshot.confirm_open);
}
