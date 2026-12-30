use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;

use crate::ui::model::{
    AddSongsSummary, SearchCandidate, SearchCommand, SearchDialogState, SearchEvent, UiError,
    WorkerCommand,
};
use crate::ui::state::{AppState, Notice};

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
            dialog.add_target = target;
            dialog.error.clear();
        }
        vec![WorkerCommand::AddLibrarySongs {
            token,
            songs,
            target,
        }]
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
        let add_target = self.search_dialog.as_ref().and_then(|dialog| {
            (dialog.submitting && dialog.add_token == token).then_some(dialog.add_target)
        });
        if add_target.is_some() {
            self.reset_search_dialog();
        }
        let target_label = match add_target.flatten() {
            Some(playlist_id) => self
                .playlists
                .iter()
                .find(|playlist| playlist.id == playlist_id)
                .map(|playlist| format!("「{}」", playlist.name))
                .unwrap_or_else(|| "歌单".to_string()),
            None => "「我喜欢的」".to_string(),
        };
        let mut text = format_add_summary(&summary);
        if !summary.added_song_ids.is_empty() && add_target.is_some() {
            text.push_str(&format!("，已加入{target_label}"));
        }
        if !summary.added_song_ids.is_empty() {
            self.pending_cache
                .push(bili_music_core::cache::CacheCommand::EnqueueSongIds(
                    summary.added_song_ids.clone(),
                ));
        }
        let is_error = summary.error.is_some();
        self.notice = Some(Notice { text, is_error });
        let mut commands = Vec::new();
        if add_target.is_some()
            && !summary.added_song_ids.is_empty()
            && let Some(command) = self.playlists_command()
        {
            commands.push(command);
        }
        if let Some(command) = self.view_loading_command() {
            commands.push(command);
        }
        commands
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
