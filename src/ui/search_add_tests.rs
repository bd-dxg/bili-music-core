use crate::ui::model::{AddSongsSummary, SearchEvent, WorkerCommand};
use crate::ui::test_support::{Harness, add_song, search_card, start_search};

#[test]
fn marks_existing_songs_and_adds_selected_single_or_batch() {
    let mut harness = Harness::in_memory();
    add_song(&harness.service, "BV1GJ411x7h7", "已在库歌曲", "UP", 200);
    harness.refresh_library();
    assert_eq!(harness.snapshot().songs.len(), 1);

    let (token, _) = start_search(&mut harness, "夜航星");
    let commands = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![
            search_card("BV1GJ411x7h7", 1, "已在库歌曲"),
            search_card("BV1ng4y1g7ZS", 2, "待添加歌曲一"),
            search_card("BV1sX8A6bEPr", 3, "待添加歌曲二"),
        ]),
    });
    harness.drive(commands);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.search_results.len(), 3);
    assert!(snapshot.search_results[0].in_library);
    assert!(!snapshot.search_results[1].in_library);
    assert!(!snapshot.search_results[2].in_library);

    let existing_key = snapshot.search_results[0].key.to_string();
    let second_key = snapshot.search_results[1].key.to_string();
    let third_key = snapshot.search_results[2].key.to_string();

    harness.state.toggle_search_result(&existing_key);
    assert_eq!(harness.snapshot().search_dialog_selected_count, 0);

    harness.state.toggle_search_result(&second_key);
    assert_eq!(harness.snapshot().search_dialog_selected_count, 1);
    let add_single = harness.state.confirm_search_add(None);
    assert!(matches!(
        add_single.as_slice(),
        [WorkerCommand::AddLibrarySongs { songs, .. }] if songs.len() == 1
    ));
    let snapshot = harness.snapshot();
    assert!(snapshot.search_dialog_submitting);

    // 重新搜索验证批量添加
    let (token, _) = start_search(&mut harness, "夜航星");
    let commands = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![
            search_card("BV1ng4y1g7ZS", 2, "待添加歌曲一"),
            search_card("BV1sX8A6bEPr", 3, "待添加歌曲二"),
        ]),
    });
    harness.drive(commands);
    harness.state.toggle_search_result(&second_key);
    harness.state.toggle_search_result(&third_key);
    let add_batch = harness.state.confirm_search_add(None);
    assert!(matches!(
        add_batch.as_slice(),
        [WorkerCommand::AddLibrarySongs { songs, .. }] if songs.len() == 2
    ));
    harness.drive(add_batch);

    let snapshot = harness.snapshot();
    assert!(!snapshot.search_dialog_has_searched);
    assert!(snapshot.notice_text.contains("已添加 2 首歌曲"));
    assert_eq!(snapshot.songs.len(), 3);
    assert!(
        snapshot
            .songs
            .iter()
            .any(|song| song.title == "待添加歌曲一")
    );
    assert!(
        snapshot
            .songs
            .iter()
            .any(|song| song.title == "待添加歌曲二")
    );
    assert_eq!(snapshot.page_subtitle, "搜索 B 站音乐并添加到音乐库");

    let stored = harness
        .service
        .library()
        .find_by_bvid_cid("BV1ng4y1g7ZS", 2)
        .unwrap()
        .expect("新歌应已入库");
    assert_eq!(stored.title, "待添加歌曲一");
    assert_eq!(stored.artist, "测试UP主");
    assert_eq!(stored.cover, "https://i0.hdslb.com/example.jpg");
    assert_eq!(stored.duration, 200);
    assert_eq!(stored.extra_json, "{}");
    assert!(harness.service.favorites().is_favorite(stored.id).unwrap());
}

#[test]
fn adds_selected_songs_to_chosen_playlist() {
    let mut harness = Harness::in_memory();
    let playlist = harness
        .service
        .playlists()
        .create_playlist("我的歌单", "")
        .unwrap();
    harness.bootstrap();
    let (token, _) = start_search(&mut harness, "夜航星");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![search_card("BV1ng4y1g7ZS", 2, "待添加歌曲")]),
    });
    harness.drive(follow);
    harness.state.toggle_search_result("BV1ng4y1g7ZS:2");
    let add = harness.state.confirm_search_add(Some(playlist.id));
    assert!(matches!(
        add.as_slice(),
        [WorkerCommand::AddLibrarySongs { songs, target: Some(target), .. }]
            if songs.len() == 1 && *target == playlist.id
    ));
    harness.drive(add);
    let snapshot = harness.snapshot();
    assert!(snapshot.notice_text.contains("已添加 1 首歌曲"));
    assert!(snapshot.notice_text.contains("已加入「我的歌单」"));
    let songs = harness
        .service
        .playlists()
        .playlist_songs(playlist.id)
        .unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].song.title, "待添加歌曲");
}

#[test]
fn duplicate_add_is_skipped_and_reported() {
    let mut harness = Harness::in_memory();
    add_song(&harness.service, "BV1GJ411x7h7", "已在库歌曲", "UP", 200);
    harness.refresh_library();
    let (token, _) = start_search(&mut harness, "BV1GJ411x7h7");
    // 故意不执行 CheckLibrarySongs 回填，直接添加已存在歌曲，验证存储层去重与提示
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![search_card("BV1GJ411x7h7", 1, "已在库歌曲")]),
    });
    assert_eq!(follow.len(), 1);
    harness.state.toggle_search_result("BV1GJ411x7h7:1");
    let add = harness.state.confirm_search_add(None);
    assert_eq!(add.len(), 1);
    harness.drive(add);

    let snapshot = harness.snapshot();
    assert!(snapshot.notice_text.contains("已在音乐库"));
    assert_eq!(snapshot.songs.len(), 1);
}

#[test]
fn stale_add_event_does_not_close_newer_dialog() {
    let mut harness = Harness::in_memory();
    let (token, _) = start_search(&mut harness, "夜航星");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![search_card("BV1ng4y1g7ZS", 2, "歌曲")]),
    });
    harness.drive(follow);
    harness.state.toggle_search_result("BV1ng4y1g7ZS:2");
    let commands = harness.state.confirm_search_add(None);
    let add_token = match commands.as_slice() {
        [WorkerCommand::AddLibrarySongs { token, .. }] => *token,
        _ => panic!("应发出添加命令"),
    };
    harness.state.reset_search_dialog();
    harness.state.handle_library_songs_added(
        add_token,
        AddSongsSummary {
            added: 1,
            duplicates: 0,
            error: None,
            added_song_ids: Vec::new(),
        },
    );
    let snapshot = harness.snapshot();
    assert!(!snapshot.search_dialog_has_searched);
    assert_eq!(snapshot.search_dialog_selected_count, 0);
    assert!(snapshot.notice_text.contains("已添加 1 首"));
}
