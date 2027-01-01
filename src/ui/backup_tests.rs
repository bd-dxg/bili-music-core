use crate::ui::model::{ConfirmAction, WorkerCommand};
use crate::ui::test_support::{Harness, TempDir, add_song};

#[test]
fn export_command_writes_file_and_shows_notice() {
    let dir = TempDir::new("backup-export");
    let mut harness = Harness::in_memory();
    add_song(&harness.service, "BVexp0000001", "导出测试", "作者", 100);
    let path = dir.path().join("backup.json");
    harness.drive(vec![WorkerCommand::ExportData {
        path: path.to_string_lossy().into_owned(),
    }]);

    assert!(path.exists());
    let notice = harness.state.notice.as_ref().expect("应显示导出通知");
    assert!(!notice.is_error);
    assert!(notice.text.contains("已导出数据到"));
    assert!(notice.text.contains("backup.json"));
}

#[test]
fn import_requires_confirm_restores_data_and_requests_quit() {
    let dir = TempDir::new("backup-import");
    let mut source = Harness::in_memory();
    add_song(&source.service, "BVimp0000001", "导入歌曲", "作者", 120);
    let export = dir.path().join("backup.json");
    source.drive(vec![WorkerCommand::ExportData {
        path: export.to_string_lossy().into_owned(),
    }]);

    let mut target = Harness::open(&dir.path().join("library.db"));
    add_song(&target.service, "BVold0000001", "旧歌曲", "作者", 100);
    target.refresh_library();

    target.state.open_settings();
    let export_text = export.to_string_lossy().into_owned();
    target.state.request_import_data(export_text.clone());
    assert!(!target.state.settings_open);
    assert!(matches!(
        target.state.confirm_dialog.as_ref().map(|dialog| &dialog.action),
        Some(ConfirmAction::ImportData { path }) if path == &export_text
    ));
    target.state.cancel_confirm_dialog();
    assert!(target.state.confirm_dialog.is_none());

    target.state.request_import_data(export_text);
    let commands = target.state.accept_confirm_dialog();
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::ImportData { .. }]
    ));
    target.drive(commands);

    assert!(target.state.notice.is_none(), "导入成功不应弹轻通知");
    assert!(target.state.quit_after_import);
    assert_eq!(target.service.library().song_count().unwrap(), 1);
    target.refresh_library();
    assert_eq!(target.state.songs[0].title, "导入歌曲");
    let has_backup = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("backup-before-import-")
        });
    assert!(has_backup, "导入前应自动备份当前数据");
}

#[test]
fn import_failure_sets_error_notice_without_quit() {
    let dir = TempDir::new("backup-fail");
    let bad = dir.path().join("bad.json");
    std::fs::write(&bad, "{\"format\":\"other\"}").unwrap();
    let mut harness = Harness::in_memory();
    harness.drive(vec![WorkerCommand::ImportData {
        path: bad.to_string_lossy().into_owned(),
    }]);

    let notice = harness.state.notice.as_ref().expect("应显示导入失败通知");
    assert!(notice.is_error);
    assert!(notice.text.contains("导入数据失败"));
    assert!(!harness.state.quit_after_import);
}
