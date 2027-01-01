use bili_music_core::bilibili::VideoCard;

use crate::ui::model::SearchEvent;
use crate::ui::test_support::{Harness, collection_card, search_card, start_search};

/// 合集首行：page_count 为分 P 总数、page_number 为空。
fn collection_header(bvid: &str, cid: i64, title: &str, page_count: u32) -> VideoCard {
    VideoCard {
        page_count,
        page_number: None,
        ..search_card(bvid, cid, title)
    }
}

fn collection_results() -> Vec<VideoCard> {
    vec![
        // 普通单 P 歌曲
        search_card("BV1single0001", 10, "普通歌曲"),
        // 多 P 合集首行：总时长是 150 首歌之和（这里用 40001 秒模拟 450:31）
        VideoCard {
            duration: 40001,
            ..collection_header("BV1hE4Q6KEUg", 1, "【真无损5.1声道】经典老歌", 150)
        },
        // 合集内的分 P
        collection_card("BV1hE4Q6KEUg", 11, "01.吻别 - 张学友", 150, 1),
        collection_card("BV1hE4Q6KEUg", 12, "02.值得 - 郑秀文", 150, 2),
    ]
}

fn header_key(harness: &Harness) -> String {
    harness
        .snapshot()
        .search_results
        .iter()
        .find(|item| item.is_collection)
        .map(|item| item.key.to_string())
        .expect("应有合集首行")
}

fn member_keys(harness: &Harness) -> Vec<String> {
    harness
        .snapshot()
        .search_results
        .iter()
        .filter(|item| item.is_member)
        .map(|item| item.key.to_string())
        .collect()
}

fn search_collection(harness: &mut Harness) {
    let (token, _) = start_search(harness, "无损");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(collection_results()),
    });
    harness.drive(follow);
}

#[test]
fn collection_members_are_hidden_until_expanded() {
    let mut harness = Harness::in_memory();
    search_collection(&mut harness);

    let snapshot = harness.snapshot();
    let titles: Vec<String> = snapshot
        .search_results
        .iter()
        .map(|item| item.title.to_string())
        .collect();
    assert_eq!(titles, vec!["普通歌曲", "【真无损5.1声道】经典老歌"]);

    let collection = snapshot
        .search_results
        .iter()
        .find(|item| item.title == "【真无损5.1声道】经典老歌")
        .expect("合集首行应存在");
    assert!(collection.is_collection);
    assert!(!collection.collection_expanded);
    assert_eq!(collection.page_count_text.as_str(), "150 首");
}

#[test]
fn arrow_expands_and_collapses_members() {
    let mut harness = Harness::in_memory();
    search_collection(&mut harness);
    let key = header_key(&harness);

    harness.state.toggle_search_expand(&key);
    let expanded = harness.snapshot();
    assert_eq!(expanded.search_results.len(), 4);
    assert!(
        expanded
            .search_results
            .iter()
            .find(|item| item.is_collection)
            .is_some_and(|item| item.collection_expanded)
    );
    assert!(expanded.search_results.iter().any(|item| item.is_member));

    harness.state.toggle_search_expand(&key);
    assert_eq!(harness.snapshot().search_results.len(), 2);
}

#[test]
fn clicking_collection_header_selects_and_unselects_whole_collection() {
    let mut harness = Harness::in_memory();
    search_collection(&mut harness);
    let key = header_key(&harness);

    // 点合集首行 = 整个合集加入（无需展开）
    harness.state.toggle_search_result(&key);
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.search_dialog_selected_count, 2);
    assert!(
        snapshot
            .search_results
            .iter()
            .find(|item| item.is_collection)
            .is_some_and(|item| item.selected)
    );

    // 再点一次取消整个合集
    harness.state.toggle_search_result(&key);
    assert_eq!(harness.snapshot().search_dialog_selected_count, 0);
}

#[test]
fn whole_collection_add_includes_every_member() {
    let mut harness = Harness::in_memory();
    search_collection(&mut harness);
    let key = header_key(&harness);
    harness.state.toggle_search_result(&key);

    let commands = harness.state.confirm_search_add(None);
    let songs = match commands.as_slice() {
        [crate::ui::model::WorkerCommand::AddLibrarySongs { songs, .. }] => songs.clone(),
        _ => panic!("应发出添加命令"),
    };
    assert_eq!(songs.len(), 2);
    assert!(songs.iter().all(|card| card.page_number.is_some()));
    assert!(songs.iter().all(|card| card.page_count == 150));
}

#[test]
fn members_selected_individually_also_work() {
    let mut harness = Harness::in_memory();
    search_collection(&mut harness);
    let key = header_key(&harness);
    harness.state.toggle_search_expand(&key);

    let keys = member_keys(&harness);
    assert_eq!(keys.len(), 2);
    for key in &keys {
        harness.state.toggle_search_result(key);
    }
    assert_eq!(harness.snapshot().search_dialog_selected_count, 2);

    let commands = harness.state.confirm_search_add(None);
    let songs = match commands.as_slice() {
        [crate::ui::model::WorkerCommand::AddLibrarySongs { songs, .. }] => songs.clone(),
        _ => panic!("应发出添加命令"),
    };
    assert_eq!(songs.len(), 2);
}

#[test]
fn header_still_expands_when_first_page_already_in_library() {
    // 第一 P 已在库时，合集首行不能被「已入库」锁死，否则点不开。
    let mut harness = Harness::in_memory();
    crate::ui::test_support::add_song(&harness.service, "BV1hE4Q6KEUg", "已有歌曲", "UP", 200);
    harness.refresh_library();
    // 把已入库歌曲的 cid 改成第一 P 的 cid，模拟第一 P 已存在
    harness.service.library().find_by_bvid_cid("BV1hE4Q6KEUg", 1).unwrap();

    search_collection(&mut harness);
    let snapshot = harness.snapshot();
    let collection = snapshot
        .search_results
        .iter()
        .find(|item| item.is_collection)
        .expect("应有合集首行");
    assert!(!collection.in_library, "合集首行不应被标记为已入库");
}

#[test]
fn single_member_from_page_link_is_visible_without_header() {
    // 带 `?p=N` 的链接直接搜到单个分 P：结果里没有合集首行可展开，
    // 不能按「分 P 默认折叠」过滤掉，否则界面永远显示无结果。
    let mut harness = Harness::in_memory();
    let (token, _) = start_search(&mut harness, "https://www.bilibili.com/video/BV1hE4Q6KEUg?p=4");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![collection_card("BV1hE4Q6KEUg", 14, "03.爱情转移", 150, 4)]),
    });
    harness.drive(follow);

    let snapshot = harness.snapshot();
    assert_eq!(snapshot.search_results.len(), 1, "单个分 P 应直接显示");
    assert!(!snapshot.search_results[0].is_collection);
    assert!(
        !snapshot.search_results[0].is_member,
        "没有合集首行时不应缩进成合集分 P 行"
    );
    assert_eq!(snapshot.search_results[0].title.as_str(), "03.爱情转移");
    // 展开回调不会把它当合集首行，但能正常勾选添加。
    let key = snapshot.search_results[0].key.to_string();
    harness.state.toggle_search_result(&key);
    assert_eq!(harness.snapshot().search_dialog_selected_count, 1);
}
