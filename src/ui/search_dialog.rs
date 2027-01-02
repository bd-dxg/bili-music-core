use bili_music_core::bilibili::VideoCard;
use bili_music_core::playback::{PlaybackCommand, PlaybackItem};

use crate::ui::model::{PreviewState, SearchCommand, SearchDialogState, WorkerCommand};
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

    /// 试听搜索结果：正在试听同一首则停止，否则打断当前播放从这首开始；合集首行不能试听。
    pub(crate) fn preview_search_result(&mut self, key: &str) -> Option<PlaybackCommand> {
        if self.blocked_by_fatal() {
            return None;
        }
        if self.preview.as_ref().is_some_and(|preview| preview.key == key) {
            self.preview = None;
            return Some(PlaybackCommand::StopPreview);
        }
        let dialog = self.search_dialog.as_ref()?;
        if dialog.searching || dialog.submitting {
            return None;
        }
        let (index, card) = dialog
            .results
            .iter()
            .enumerate()
            .find(|(_, candidate)| candidate.card.key() == key)
            .filter(|(_, candidate)| !candidate.is_collection_header())
            .map(|(index, candidate)| (index, candidate.card.clone()))?;
        let item = PlaybackItem {
            // 试听不在音乐库，没有歌曲 id；用 0 避免与任何真实歌曲关联。
            song_id: 0,
            bvid: card.bvid.clone(),
            cid: card.cid,
            title: card.title.clone(),
            artist: card.artist.clone(),
            duration: card.duration,
            favorite: false,
            accent: (index % 6) as i32,
            cover: card.cover.clone(),
        };
        self.preview = Some(PreviewState {
            key: key.to_string(),
            item: item.clone(),
        });
        self.restored_playback = None;
        self.suspend_resume_position = None;
        Some(PlaybackCommand::Preview { item })
    }

    /// 按 BV 号与分 P 找回搜索结果的行标识，供播放核心回报的试听项对回结果行。
    pub(crate) fn search_key_of(&self, bvid: &str, cid: i64) -> Option<String> {
        self.search_dialog
            .as_ref()?
            .results
            .iter()
            .find(|candidate| {
                !candidate.is_collection_header()
                    && candidate.card.bvid == bvid
                    && candidate.card.cid == cid
            })
            .map(|candidate| candidate.card.key())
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
