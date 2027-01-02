//! 限时测试包到期提示：弹窗内容与退出标记，与普通确认弹窗的取消行为分开。

use bili_music_core::test_build::TestBuildInfo;

use crate::ui::model::{ConfirmAction, ConfirmDialogState};
use crate::ui::state::AppState;

impl AppState {
    /// 限时测试包到期：弹出提示弹窗（已弹出时返回 false）。
    pub(crate) fn request_test_build_expired(&mut self, info: &TestBuildInfo) -> bool {
        if self
            .confirm_dialog
            .as_ref()
            .is_some_and(|dialog| matches!(dialog.action, ConfirmAction::TestBuildExpired))
        {
            return false;
        }
        self.confirm_dialog = Some(ConfirmDialogState {
            action: ConfirmAction::TestBuildExpired,
            title: "测试包已到期".to_string(),
            message: format!(
                "当前版本是限时测试包，打包日期 {}，自打包起有效期 {} 天，现已到期。",
                info.built_date, info.days
            ),
            confirm_label: "前往下载".to_string(),
        });
        true
    }

    /// 取走「测试包到期确认/取消后退出程序」标记。
    pub(crate) fn take_test_build_exit(&mut self) -> bool {
        std::mem::take(&mut self.pending_test_build_exit)
    }
}
