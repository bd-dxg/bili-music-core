use bili_music_core::bilibili::VideoCard;

use crate::ui::model::{SearchCommand, SearchDialogState, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn reset_search_dialog(&mut self) {
        self.search_dialog = Some(SearchDialogState::default());
    }

    pub(crate) fn submit_search(&mut self, query: &str) -> Vec<SearchCommand> {
        if self.search_dialog.is_none() {
            return Vec::new();
        }
        if self.fatal_error.is_some() {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.error = "音乐库不可用，请重启应用后重试".to_string();
            }
            return Vec::new();
        }
        if self.search_dialog.as_ref().is_some_and(|d| d.submitting) {
            return Vec::new();
        }
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.query.clear();
                dialog.error = "请输入关键词、BV 号或视频链接".to_string();
            }
            return Vec::new();
        }
        let token = self.next_token();
        if let Some(dialog) = self.search_dialog.as_mut() {
            dialog.query = trimmed.clone();
            dialog.search_token = token;
            dialog.searching = true;
            dialog.has_searched = false;
            dialog.results.clear();
            dialog.error.clear();
            dialog.existing_token = 0;
            dialog.expanded_collections.clear();
        }
        vec![SearchCommand::Search {
            token,
            input: trimmed,
        }]
    }

    pub(crate) fn toggle_search_result(&mut self, key: &str) {
        let Some(dialog) = self.search_dialog.as_mut() else {
            return;
        };
        if dialog.searching || dialog.submitting {
            return;
        }
        let Some(index) = dialog
            .results
            .iter()
            .position(|candidate| candidate.card.key() == key)
        else {
            return;
        };
        if dialog.results[index].is_collection_header() {
            // 合集首行：勾选 = 全选/全不选本合集的所有分 P。
            let bvid = dialog.results[index].card.bvid.clone();
            let all_selected = dialog
                .results
                .iter()
                .filter(|c| c.is_collection_member() && c.card.bvid == bvid && !c.in_library)
                .all(|c| c.selected);
            for candidate in &mut dialog.results {
                if candidate.is_collection_member()
                    && candidate.card.bvid == bvid
                    && !candidate.in_library
                {
                    candidate.selected = !all_selected;
                }
            }
            return;
        }
        if dialog.results[index].in_library {
            return;
        }
        dialog.results[index].selected = !dialog.results[index].selected;
    }

    /// 展开/收起合集（不改变勾选状态）。
    pub(crate) fn toggle_search_expand(&mut self, key: &str) {
        let Some(dialog) = self.search_dialog.as_mut() else {
            return;
        };
        if dialog.searching || dialog.submitting {
            return;
        }
        let Some(bvid) = dialog
            .results
            .iter()
            .find(|c| c.card.key() == key && c.is_collection_header())
            .map(|c| c.card.bvid.clone())
        else {
            return;
        };
        if !dialog.expanded_collections.insert(bvid.clone()) {
            dialog.expanded_collections.remove(&bvid);
        }
    }

    pub(crate) fn confirm_search_add(&mut self, target: Option<i64>) -> Vec<WorkerCommand> {
        if self.search_dialog.is_none() {
            return Vec::new();
        }
        if self.fatal_error.is_some() {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.error = "音乐库不可用，请重启应用后重试".to_string();
            }
            return Vec::new();
        }
        if self.search_dialog.as_ref().is_some_and(|d| d.searching) {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.error = "正在搜索，请稍候".to_string();
            }
            return Vec::new();
        }
        if self.search_dialog.as_ref().is_some_and(|d| d.submitting) {
            return Vec::new();
        }
        if let Some(playlist_id) = target
            && !self.playlists.iter().any(|p| p.id == playlist_id)
        {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.error = "歌单不存在，请刷新后重试".to_string();
            }
            return Vec::new();
        }
        let songs: Vec<VideoCard> = self
            .search_dialog
            .as_ref()
            .map(|dialog| {
                dialog
                    .results
                    .iter()
                    .filter(|candidate| {
                        candidate.selected
                            && !candidate.in_library
                            && !candidate.is_collection_header()
                    })
                    .map(|candidate| candidate.card.clone())
                    .collect()
            })
            .unwrap_or_default();
        if songs.is_empty() {
            if let Some(dialog) = self.search_dialog.as_mut() {
                dialog.error = "请至少选择一首歌曲".to_string();
            }
            return Vec::new();
        }
        let token = self.next_token();
        if let Some(dialog) = self.search_dialog.as_mut() {
            dialog.submitting = true;
            dialog.add_token = token;
            dialog.add_target = target;
            dialog.error.clear();
        }
        vec![WorkerCommand::AddLibrarySongs {
            token,
            songs,
            target,
        }]
    }
}
