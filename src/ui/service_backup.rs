use std::path::Path;

use bili_music_core::music::MusicService;

use crate::ui::model::{UiError, WorkerEvent};

/// 导出用户数据到指定 JSON 文件，返回带结果的事件。
pub(crate) fn export_event(service: &MusicService, path: String) -> WorkerEvent {
    let result = bili_music_core::backup::export_to_file(service.db(), Path::new(&path))
        .map(|_| ())
        .map_err(|err| UiError {
            message: format!("导出数据失败：{err}"),
        });
    WorkerEvent::DataExported { path, result }
}

/// 从指定 JSON 文件覆盖导入用户数据（导入前自动备份），返回带结果的事件。
pub(crate) fn import_event(service: &MusicService, path: String) -> WorkerEvent {
    let result = bili_music_core::backup::import_from_file(service.db(), Path::new(&path)).map_err(
        |err| UiError {
            message: format!("导入数据失败：{err}"),
        },
    );
    WorkerEvent::DataImported { result }
}
