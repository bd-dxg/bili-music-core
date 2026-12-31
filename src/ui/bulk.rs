use bili_music_core::playback::PlaybackCommand;

use crate::ui::model::{ActiveView, ConfirmAction, ConfirmDialogState};
use crate::ui::queue_actions::item_from_song;
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn toggle_bulk_mode(&mut self) {
        if self.bulk_mode {
            self.exit_bulk_mode();
        } else {
            if self.blocked_by_fatal() {
                return;
            }
            self.bulk_mode = true;
            self.bulk_selected.clear();
        }
    }

    pub(crate) fn exit_bulk_mode(&mut self) {
        self.bulk_mode = false;
        self.bulk_selected.clear();
    }

    pub(crate) fn toggle_bulk_song(&mut self, song_id: i64) {
        if !self.bulk_mode || !self.songs.iter().any(|song| song.id == song_id) {
            return;
        }
        if !self.bulk_selected.remove(&song_id) {
            self.bulk_selected.insert(song_id);
        }
    }

    pub(crate) fn clear_bulk_selection(&mut self) {
        self.bulk_selected.clear();
    }

    pub(crate) fn bulk_selected_count(&self) -> usize {
        self.songs
            .iter()
            .filter(|song| self.bulk_selected.contains(&song.id))
            .count()
    }

    fn bulk_items(&self) -> Vec<bili_music_core::playback::PlaybackItem> {
        self.songs
            .iter()
            .filter(|song| self.bulk_selected.contains(&song.id))
            .map(item_from_song)
            .collect()
    }

    pub(crate) fn bulk_enqueue_command(&mut self) -> Option<PlaybackCommand> {
        let items = self.bulk_items();
        if items.is_empty() {
            None
        } else {
            Some(PlaybackCommand::QueueEnqueue { items })
        }
    }

    pub(crate) fn bulk_play_next_command(&mut self) -> Option<PlaybackCommand> {
        let items = self.bulk_items();
        if items.is_empty() {
            None
        } else {
            Some(PlaybackCommand::QueueInsertNext { items })
        }
    }

    pub(crate) fn request_bulk_remove_from_playlist(&mut self) {
        if self.blocked_by_fatal() {
            return;
        }
        let ActiveView::Playlist(playlist_id) = self.active_view else {
            return;
        };
        let song_ids: Vec<i64> = self
            .songs
            .iter()
            .filter(|song| self.bulk_selected.contains(&song.id))
            .map(|song| song.id)
            .collect();
        if song_ids.is_empty() {
            return;
        }
        let favorites = self.is_favorites_playlist(playlist_id);
        self.confirm_dialog = Some(ConfirmDialogState {
            action: ConfirmAction::RemoveBulkFromPlaylist {
                playlist_id,
                song_ids: song_ids.clone(),
            },
            title: if favorites {
                "取消收藏".to_string()
            } else {
                "从歌单移除".to_string()
            },
            message: if favorites {
                format!(
                    "确定要取消收藏选中的 {} 首歌曲吗？不在其他歌单中的歌曲会一并从本地移除。",
                    song_ids.len()
                )
            } else {
                format!(
                    "确定要从当前歌单移除选中的 {} 首歌曲吗？只属于当前歌单的歌曲会一并从本地移除。",
                    song_ids.len()
                )
            },
            confirm_label: if favorites {
                "取消收藏".to_string()
            } else {
                "移除歌曲".to_string()
            },
        });
    }
}
