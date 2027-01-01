//! 搜索对话框的事件回调：结果回填、入库校验与添加完成后的收尾。
//!
//! 与 `search_dialog.rs` 中的交互流程（提交搜索、勾选、展开、确认添加）分离，
//! 避免单文件职责过多。

use std::collections::HashSet;

use crate::ui::model::{AddSongsSummary, SearchCandidate, SearchEvent, UiError, WorkerCommand};
use crate::ui::state::{AppState, Notice};

impl AppState {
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
                    // 合集首行不是一首歌，不能用分 P 的 cid 判定已入库，
                    // 否则合集里第一首歌已入库时首行会被锁死，点不开。
                    if candidate.is_collection_header() {
                        candidate.in_library = false;
                        continue;
                    }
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
        return format!("所选 {} 首歌曲已添加过", summary.duplicates);
    }
    let mut text = format!("已添加 {} 首歌曲", summary.added);
    if summary.duplicates > 0 {
        text.push_str(&format!("，跳过 {} 首已添加过的歌曲", summary.duplicates));
    }
    text
}
