use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;

use crate::ui::model::{
    AddSongsSummary, SearchCandidate, SearchCommand, SearchDialogState, SearchEvent, UiError,
    WorkerCommand,
};
use crate::ui::state::{AppState, Notice};

impl AppState {
    pub(crate) fn open_search_dialog(&mut self) -> bool {
        if self.blocked_by_fatal() {
            return false;
        }
        self.search_dialog = Some(SearchDialogState {
            query: String::new(),
            searching: false,
            has_searched: false,
            results: Vec::new(),
            error: String::new(),
            submitting: false,
            search_token: 0,
            existing_token: 0,
            add_token: 0,
        });
        true
    }

    pub(crate) fn close_search_dialog(&mut self) {
        self.search_dialog = None;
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
        let Some(candidate) = dialog.results.iter_mut().find(|c| c.card.key() == key) else {
            return;
        };
        if candidate.in_library {
            return;
        }
        candidate.selected = !candidate.selected;
    }

    pub(crate) fn confirm_search_add(&mut self) -> Vec<WorkerCommand> {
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
        let songs: Vec<VideoCard> = self
            .search_dialog
            .as_ref()
            .map(|dialog| {
                dialog
                    .results
                    .iter()
                    .filter(|candidate| candidate.selected && !candidate.in_library)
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
            dialog.error.clear();
        }
        vec![WorkerCommand::AddLibrarySongs { token, songs }]
    }

    pub(crate) fn handle_search_event(&mut self, event: SearchEvent) -> Vec<WorkerCommand> {
        let SearchEvent::Results { token, result } = event;
        let keys: Vec<(String, i64)> = {
            let Some(dialog) = self.search_dialog.as_mut() else {
                return Vec::new();
            };
            if dialog.search_token != token {
                return Vec::new();
            }
            dialog.searching = false;
            dialog.has_searched = true;
            match result {
                Ok(cards) => {
                    let keys = cards
                        .iter()
                        .map(|card| (card.bvid.clone(), card.cid))
                        .collect();
                    dialog.results = cards
                        .into_iter()
                        .map(|card| SearchCandidate {
                            card,
                            in_library: false,
                            selected: false,
                        })
                        .collect();
                    dialog.error.clear();
                    keys
                }
                Err(err) => {
                    dialog.results.clear();
                    dialog.error = err.message;
                    return Vec::new();
                }
            }
        };
        if keys.is_empty() {
            return Vec::new();
        }
        let token = self.next_token();
        if let Some(dialog) = self.search_dialog.as_mut() {
            dialog.existing_token = token;
        }
        vec![WorkerCommand::CheckLibrarySongs { token, keys }]
    }

    pub(crate) fn handle_library_songs_checked(
        &mut self,
        token: u64,
        result: Result<HashSet<(String, i64)>, UiError>,
    ) {
        let Some(dialog) = self.search_dialog.as_mut() else {
            return;
        };
        if dialog.existing_token != token {
            return;
        }
        match result {
            Ok(existing) => {
                for candidate in &mut dialog.results {
                    let key = (candidate.card.bvid.clone(), candidate.card.cid);
                    candidate.in_library = existing.contains(&key);
                    if candidate.in_library {
                        candidate.selected = false;
                    }
                }
            }
            Err(err) => dialog.error = err.message,
        }
    }

    pub(crate) fn handle_library_songs_added(
        &mut self,
        token: u64,
        summary: AddSongsSummary,
    ) -> Vec<WorkerCommand> {
        let closes_dialog = self
            .search_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.submitting && dialog.add_token == token);
        if closes_dialog {
            self.search_dialog = None;
        }
        let text = format_add_summary(&summary);
        if !summary.added_song_ids.is_empty() {
            self.pending_cache
                .push(bili_music_core::cache::CacheCommand::EnqueueSongIds(
                    summary.added_song_ids.clone(),
                ));
        }
        let is_error = summary.error.is_some();
        self.notice = Some(Notice { text, is_error });
        self.view_loading_command().into_iter().collect()
    }
}

fn format_add_summary(summary: &AddSongsSummary) -> String {
    if let Some(error) = &summary.error {
        if summary.added > 0 {
            return format!("已添加 {} 首歌曲，另有歌曲添加失败：{error}", summary.added);
        }
        return format!("添加歌曲失败：{error}");
    }
    if summary.added == 0 && summary.duplicates > 0 {
        return format!("所选 {} 首歌曲已在音乐库中", summary.duplicates);
    }
    let mut text = format!("已添加 {} 首歌曲到音乐库", summary.added);
    if summary.duplicates > 0 {
        text.push_str(&format!("，跳过 {} 首已存在歌曲", summary.duplicates));
    }
    text
}
