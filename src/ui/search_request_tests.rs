use crate::ui::model::{SearchCommand, SearchEvent, UiError, WorkerCommand, WorkerEvent};
use crate::ui::test_support::{Harness, search_card, start_search};

#[test]
fn dialog_rejects_empty_query_and_requires_selection() {
    let mut harness = Harness::in_memory();
    assert!(harness.state.open_search_dialog());
    assert!(harness.state.submit_search("   ").is_empty());
    let snapshot = harness.snapshot();
    assert!(snapshot.search_dialog_open);
    assert_eq!(
        snapshot.search_dialog_error,
        "请输入关键词、BV 号或视频链接"
    );

    assert!(harness.state.confirm_search_add().is_empty());
    assert_eq!(harness.snapshot().search_dialog_error, "请至少选择一首歌曲");

    harness.state.close_search_dialog();
    assert!(!harness.snapshot().search_dialog_open);
}

#[test]
fn search_submit_sends_command_and_discards_stale_results() {
    let mut harness = Harness::in_memory();
    let (token, input) = start_search(&mut harness, " 夜航星 ");
    assert_eq!(input, "夜航星");
    assert!(harness.snapshot().search_dialog_searching);

    let stale = harness.state.handle_search_event(SearchEvent::Results {
        token: token + 99,
        result: Ok(vec![search_card("BV1GJ411x7h7", 1, "过期结果")]),
    });
    assert!(stale.is_empty());
    let snapshot = harness.snapshot();
    assert!(snapshot.search_dialog_searching);
    assert!(snapshot.search_results.is_empty());

    let follow_ups = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![search_card("BV1GJ411x7h7", 1, "夜航星")]),
    });
    assert!(matches!(
        follow_ups.as_slice(),
        [WorkerCommand::CheckLibrarySongs { .. }]
    ));
    assert!(!harness.snapshot().search_dialog_searching);
    assert_eq!(harness.snapshot().search_results.len(), 1);
}

#[test]
fn newer_search_replaces_previous_request() {
    let mut harness = Harness::in_memory();
    let (first, _) = start_search(&mut harness, "第一");
    let commands = harness.state.submit_search("第二");
    let SearchCommand::Search {
        token: second,
        input,
    } = commands.into_iter().next().unwrap()
    else {
        panic!("应发出搜索命令");
    };
    assert!(second > first);
    assert_eq!(input, "第二");

    assert!(
        harness
            .state
            .handle_search_event(SearchEvent::Results {
                token: first,
                result: Ok(vec![search_card("BV1GJ411x7h7", 1, "旧结果")]),
            })
            .is_empty()
    );
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token: second,
        result: Ok(vec![search_card("BV1GJ411x7h7", 1, "新结果")]),
    });
    harness.drive(follow);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.search_results.len(), 1);
    assert_eq!(snapshot.search_results[0].title, "新结果");
}

#[test]
fn search_error_is_shown_and_clears_results() {
    let mut harness = Harness::in_memory();
    let (token, _) = start_search(&mut harness, "夜航星");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Err(UiError {
            message: "网络连接失败，请检查网络后重试".to_string(),
        }),
    });
    assert!(follow.is_empty());
    let snapshot = harness.snapshot();
    assert!(!snapshot.search_dialog_searching);
    assert!(snapshot.search_dialog_has_searched);
    assert_eq!(
        snapshot.search_dialog_error,
        "网络连接失败，请检查网络后重试"
    );
    assert!(snapshot.search_results.is_empty());
}

#[test]
fn stale_existing_check_is_ignored_after_new_search() {
    let mut harness = Harness::in_memory();
    let (token, _) = start_search(&mut harness, "旧关键词");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![search_card("BV1GJ411x7h7", 1, "旧结果")]),
    });
    let check_token = match follow.as_slice() {
        [WorkerCommand::CheckLibrarySongs { token, .. }] => *token,
        _ => panic!("应发出存在性检查命令"),
    };
    let new_commands = harness.state.submit_search("新关键词");
    assert_eq!(new_commands.len(), 1);
    harness
        .state
        .handle_event(WorkerEvent::LibrarySongsChecked {
            token: check_token,
            result: Err(UiError {
                message: "检查失败".to_string(),
            }),
        });
    let snapshot = harness.snapshot();
    assert!(snapshot.search_dialog_error.is_empty());
    assert!(snapshot.search_results.is_empty());
    assert!(snapshot.search_dialog_searching);
}
