use bili_music_core::music::MusicService;

use crate::ui::model::WorkerCommand;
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
fn add_songs_multi_select_preserves_order_and_duplicate_rule() {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVadd000001", "一", "作者", 100);
    let s2 = add_song(&service, "BVadd000002", "二", "作者", 100);
    let s3 = add_song(&service, "BVadd000003", "三", "作者", 100);
    let playlist = service.playlists().create_playlist("添加测试", "").unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);

    let commands = harness.state.open_add_songs_dialog();
    harness.drive(commands);
    let dialog = harness.state.add_dialog.as_ref().unwrap();
    assert!(!dialog.loading);
    assert_eq!(dialog.candidates.len(), 3);
    assert!(dialog.candidates.iter().all(|c| !c.in_playlist));
    let chosen: Vec<i64> = dialog
        .candidates
        .iter()
        .filter(|c| c.id == s1 || c.id == s2)
        .map(|c| c.id)
        .collect();
    assert_eq!(chosen.len(), 2);
    for id in &chosen {
        harness.state.toggle_add_candidate(*id);
    }
    assert_eq!(harness.snapshot().add_dialog_selected_count, 2);

    let commands = harness.state.confirm_add_songs();
    harness.drive(commands);
    assert!(harness.state.add_dialog.is_none());
    assert_eq!(ordered_ids(&harness, playlist.id), chosen);
    assert_eq!(
        harness.state.songs.iter().map(|s| s.id).collect::<Vec<_>>(),
        chosen
    );
    let playlist_item = harness
        .state
        .playlists
        .iter()
        .find(|item| item.id == playlist.id)
        .unwrap();
    assert_eq!(playlist_item.song_count, 2);

    let commands = harness.state.open_add_songs_dialog();
    harness.drive(commands);
    let dialog = harness.state.add_dialog.as_ref().unwrap();
    for id in &chosen {
        assert!(
            dialog
                .candidates
                .iter()
                .find(|c| c.id == *id)
                .unwrap()
                .in_playlist
        );
    }
    let event = execute(
        &harness.service,
        WorkerCommand::AddSongsToPlaylist {
            playlist_id: playlist.id,
            song_ids: vec![s3, s1],
        },
    );
    let follow_ups = harness.state.handle_event(event);
    let dialog = harness.state.add_dialog.as_ref().unwrap();
    assert!(dialog.error.contains("已在所选歌单中"));
    assert_eq!(ordered_ids(&harness, playlist.id), chosen);
    assert_eq!(harness.service.library().song_count().unwrap(), 3);
    harness.drive(follow_ups);

    harness.state.close_add_songs_dialog();
    let commands = harness.state.open_add_songs_dialog();
    harness.drive(commands);
    let commands = harness.state.confirm_add_songs();
    harness.drive(commands);
    let dialog = harness.state.add_dialog.as_ref().unwrap();
    assert!(dialog.error.contains("至少选择"));
}

#[test]
fn remove_song_from_playlist_only_removes_association() {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVrem000001", "一", "作者", 100);
    let s2 = add_song(&service, "BVrem000002", "二", "作者", 100);
    let s3 = add_song(&service, "BVrem000003", "三", "作者", 100);
    service.favorites().add(s1).unwrap();
    service.favorites().add(s2).unwrap();
    let playlist = service.playlists().create_playlist("移除测试", "").unwrap();
    service
        .playlists()
        .add_songs_to_playlist(playlist.id, &[s1, s2, s3])
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);

    harness.state.open_song_actions(s2);
    assert!(harness.snapshot().song_actions_can_remove);
    let commands = harness.state.remove_song_from_playlist_action();
    harness.drive(commands);

    assert_eq!(ordered_ids(&harness, playlist.id), vec![s1, s3]);
    assert_eq!(
        harness
            .state
            .songs
            .iter()
            .map(|song| song.id)
            .collect::<Vec<_>>(),
        vec![s1, s3]
    );
    assert_eq!(harness.service.library().song_count().unwrap(), 3);
    assert!(harness.service.favorites().is_favorite(s1).unwrap());
    assert!(harness.service.favorites().is_favorite(s2).unwrap());
    let playlist_item = harness
        .state
        .playlists
        .iter()
        .find(|item| item.id == playlist.id)
        .unwrap();
    assert_eq!(playlist_item.song_count, 2);
}

#[test]
fn removing_song_updates_playlist_order_and_counts_until_orphan() {
    let service = MusicService::in_memory().unwrap();
    let s1 = add_song(&service, "BVpd0000001", "一", "作者", 100);
    let s2 = add_song(&service, "BVpd0000002", "二", "作者", 100);
    let s3 = add_song(&service, "BVpd0000003", "三", "作者", 100);
    let playlist = service.playlists().create_playlist("顺序测试", "").unwrap();
    let other = service.playlists().create_playlist("其他歌单", "").unwrap();
    service
        .playlists()
        .add_songs_to_playlist(playlist.id, &[s1, s2, s3])
        .unwrap();
    service
        .playlists()
        .add_song_to_playlist(other.id, s2)
        .unwrap();
    let mut harness = Harness::from_service(service);
    harness.open_playlist(playlist.id);

    // 仍属于其他歌单时，从当前歌单移除不会删歌。
    harness.state.open_song_actions(s2);
    let commands = harness.state.remove_song_from_playlist_action();
    harness.drive(commands);

    assert_eq!(ordered_ids(&harness, playlist.id), vec![s1, s3]);
    assert_eq!(
        harness
            .state
            .songs
            .iter()
            .map(|song| song.id)
            .collect::<Vec<_>>(),
        vec![s1, s3]
    );
    let positions: Vec<i64> = harness
        .service
        .playlists()
        .playlist_songs(playlist.id)
        .unwrap()
        .into_iter()
        .map(|item| item.position)
        .collect();
    assert_eq!(positions, vec![0, 1]);
    assert_eq!(ordered_ids(&harness, other.id), vec![s2]);
    assert_eq!(harness.service.library().song_count().unwrap(), 3);
    for item in &harness.state.playlists {
        if item.id == playlist.id {
            assert_eq!(item.song_count, 2);
        }
        if item.id == other.id {
            assert_eq!(item.song_count, 1);
        }
    }

    // 从最后一个所属歌单也移除后，歌曲一并删除。
    harness.open_playlist(other.id);
    harness.state.open_song_actions(s2);
    let commands = harness.state.remove_song_from_playlist_action();
    harness.drive(commands);
    assert!(ordered_ids(&harness, other.id).is_empty());
    assert_eq!(harness.service.library().song_count().unwrap(), 2);
    for item in &harness.state.playlists {
        if item.id == other.id {
            assert_eq!(item.song_count, 0);
        }
    }
}
