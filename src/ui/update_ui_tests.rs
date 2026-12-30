use bili_music_core::update::UpdateMode;

use crate::ui::model::{UpdateEvent, WorkerCommand};
use crate::ui::test_support::Harness;

fn select_mode(harness: &mut Harness, index: i32) {
    let commands = harness.state.set_update_mode_command(index);
    harness.drive(commands);
}

#[test]
fn update_mode_defaults_silent_and_persists() {
    let mut harness = Harness::in_memory();
    assert_eq!(harness.state.update_mode, UpdateMode::Silent);
    let rendered = harness.snapshot();
    assert_eq!(rendered.update_mode, 2, "默认应为静默更新");
    assert!(
        rendered.current_version.contains(env!("CARGO_PKG_VERSION")),
        "应显示当前版本：{}",
        rendered.current_version
    );
    assert_eq!(rendered.update_status, "尚未检查更新");

    let commands = harness.state.set_update_mode_command(1);
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::SavePreferences {
            update_mode: Some(UpdateMode::Notify),
            ..
        }]
    ));
    harness.drive(commands);
    assert_eq!(harness.state.update_mode, UpdateMode::Notify);
    assert_eq!(
        harness.service.preferences().load().unwrap().update_mode,
        UpdateMode::Notify
    );
    assert_eq!(harness.snapshot().update_mode, 1);
}

#[test]
fn off_mode_disables_check_and_hides_status() {
    let mut harness = Harness::in_memory();
    select_mode(&mut harness, 0);
    assert_eq!(harness.state.update_mode, UpdateMode::Off);
    let rendered = harness.snapshot();
    assert_eq!(rendered.update_status, "自动更新已关闭");
    assert!(!rendered.update_check_enabled);
    assert!(harness.state.request_manual_update_check().is_none());
    assert!(harness.state.request_startup_update_check().is_none());
}

#[test]
fn manual_check_blocks_reentry_and_surfaces_events() {
    let mut harness = Harness::in_memory();
    select_mode(&mut harness, 1);
    assert_eq!(
        harness.state.request_manual_update_check(),
        Some(UpdateMode::Notify)
    );
    assert!(
        harness.state.request_manual_update_check().is_none(),
        "检查中禁止重入"
    );
    let rendered = harness.snapshot();
    assert_eq!(rendered.update_status, "正在检查更新…");
    assert_eq!(rendered.update_check_label, "检查中…");
    assert!(!rendered.update_check_enabled);

    harness
        .state
        .handle_update_event(UpdateEvent::UpToDate);
    let rendered = harness.snapshot();
    assert_eq!(rendered.update_status, "当前已是最新版本");
    assert_eq!(rendered.update_check_label, "检查更新");
    assert!(rendered.update_check_enabled);

    harness.state.handle_update_event(UpdateEvent::Available {
        version: "0.2.0".into(),
        notes: "修复若干问题".into(),
    });
    let rendered = harness.snapshot();
    assert!(rendered.update_status.contains("发现新版本 v0.2.0"));
    assert!(rendered.update_status.contains("仅提示模式"));
    assert!(rendered.update_status.contains("修复若干问题"));

    harness
        .state
        .handle_update_event(UpdateEvent::Failed("模拟断网".into()));
    let rendered = harness.snapshot();
    assert!(rendered.update_status.contains("模拟断网"));
    assert_eq!(rendered.update_check_label, "重试");
    assert!(rendered.update_check_enabled);
}

#[test]
fn silent_mode_shows_download_progress_and_staged_state() {
    let mut harness = Harness::in_memory();
    assert_eq!(
        harness.state.request_manual_update_check(),
        Some(UpdateMode::Silent)
    );
    harness.state.handle_update_event(UpdateEvent::Downloading {
        version: "0.2.0".into(),
        percent: 42,
    });
    let rendered = harness.snapshot();
    assert_eq!(rendered.update_status, "正在下载 v0.2.0：42%");
    assert_eq!(rendered.update_check_label, "下载中…");
    assert!(!rendered.update_check_enabled);

    harness.state.handle_update_event(UpdateEvent::Staged {
        version: "0.2.0".into(),
    });
    let rendered = harness.snapshot();
    assert_eq!(
        rendered.update_status,
        "v0.2.0 已下载，将在退出程序时自动安装，下次启动生效"
    );
    assert!(rendered.update_check_enabled);
}

#[test]
fn startup_check_runs_only_once() {
    let mut harness = Harness::in_memory();
    assert_eq!(
        harness.state.request_startup_update_check(),
        Some(UpdateMode::Silent)
    );
    assert!(
        harness.state.request_startup_update_check().is_none(),
        "启动检查只能触发一次"
    );

    let mut notify = Harness::in_memory();
    select_mode(&mut notify, 1);
    assert_eq!(
        notify.state.request_startup_update_check(),
        Some(UpdateMode::Notify)
    );
}
