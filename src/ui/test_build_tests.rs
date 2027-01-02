use bili_music_core::test_build::TestBuildInfo;

use crate::ui::test_support::Harness;

fn info() -> TestBuildInfo {
    TestBuildInfo {
        built_date: "2026-12-21".to_string(),
        days: 10,
        expires_at: 1_798_646_400,
    }
}

#[test]
fn expired_notice_shows_once_and_accept_requests_exit() {
    let mut harness = Harness::in_memory();
    assert!(harness.state.request_test_build_expired(&info()));
    let snapshot = harness.snapshot();
    assert!(snapshot.confirm_open);
    assert_eq!(snapshot.confirm_title, "测试包已到期");
    assert_eq!(snapshot.confirm_label, "前往下载");
    assert!(snapshot.confirm_message.contains("2026-12-21"));
    assert!(snapshot.confirm_message.contains("10 天"));
    assert!(snapshot.confirm_emphasis.contains("正式版"));

    // 已经显示时不再重复弹。
    assert!(!harness.state.request_test_build_expired(&info()));

    let commands = harness.state.accept_confirm_dialog();
    assert!(commands.is_empty());
    assert!(harness.state.take_test_build_exit());
    assert!(!harness.state.take_test_build_exit());
}

#[test]
fn expired_notice_cannot_be_cancelled_but_also_exits() {
    let mut harness = Harness::in_memory();
    harness.state.request_test_build_expired(&info());
    harness.state.cancel_confirm_dialog();
    assert!(harness.state.confirm_dialog.is_some());
    assert!(harness.state.take_test_build_exit());
}
