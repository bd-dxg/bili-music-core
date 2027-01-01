use crate::ui::model::{UiSong, WorkerCommand};
use crate::ui::state::{AppState, PlayMode};
use bili_music_core::playback::{PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot};

impl AppState {
    pub(crate) fn handle_playback_event(&mut self, event: PlaybackEvent) {
        match event {
            PlaybackEvent::Queue(snapshot) => self.apply_queue_snapshot(snapshot),
            PlaybackEvent::State(status) => {
                self.set_playback_status(status);
                match status {
                    PlaybackStatus::Paused => {
                        let position = self.current_position_secs();
                        self.push_session_save(position);
                    }
                    PlaybackStatus::Stopped => {
                        self.progress = 0.0;
                        self.last_history_song_id = None;
                        self.push_session_save(0.0);
                    }
                    PlaybackStatus::Playing => {
                        self.last_saved_position_secs = self.current_position_secs();
                    }
                    PlaybackStatus::Error => {}
                }
            }
            PlaybackEvent::Progress {
                position_secs,
                duration_secs,
            } => {
                self.progress = if duration_secs > 0.0 {
                    (position_secs / duration_secs).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let position = self.current_position_secs();
                if (position - self.last_saved_position_secs).abs() >= 5.0 {
                    self.push_session_save(position);
                }
            }
            PlaybackEvent::Error { message } => {
                self.set_error(message);
            }
        }
    }

    /// 发送保存会话命令：记录队列歌曲 id、当前索引与位置。
    pub(super) fn push_session_save(&mut self, position_secs: f64) {
        if self.playback_queue.is_empty() {
            return;
        }
        let Some(current_index) = self.playback_current_index else {
            return;
        };
        let queue_song_ids = self
            .playback_queue
            .iter()
            .map(|item| item.song_id)
            .collect();
        let position_secs = if position_secs.is_finite() {
            position_secs.max(0.0)
        } else {
            0.0
        };
        self.pending_worker.push(WorkerCommand::SavePlaybackSession {
            queue_song_ids,
            current_index,
            position_secs,
        });
        self.last_saved_position_secs = position_secs;
    }

    fn set_playback_status(&mut self, status: PlaybackStatus) {
        self.playback_status = status;
        self.playing = status == PlaybackStatus::Playing;
    }

    fn apply_queue_snapshot(&mut self, snapshot: QueueSnapshot) {
        let QueueSnapshot {
            items,
            current_index,
            status,
            mode,
            volume,
        } = snapshot;
        self.playback_queue = items;
        self.playback_current_index = current_index;
        self.mode = PlayMode::from_audio(mode);
        self.volume = volume;
        self.set_playback_status(status);
        let Some(item) = self.playback_current_item().cloned() else {
            if self.playback_queue.is_empty() {
                // 队列已清空：写入空队列会话，避免下次启动恢复旧队列。
                self.pending_worker.push(WorkerCommand::SavePlaybackSession {
                    queue_song_ids: Vec::new(),
                    current_index: 0,
                    position_secs: 0.0,
                });
            }
            return;
        };
        let favorite = self.known_favorite(&item);
        let same_song = self
            .current_song
            .as_ref()
            .is_some_and(|song| song.id == item.song_id);
        if same_song {
            if let Some(song) = self.current_song.as_mut() {
                song.bvid = item.bvid;
                song.cid = item.cid;
                song.title = item.title;
                song.artist = item.artist;
                song.duration = item.duration;
                song.favorite = favorite;
                song.accent = item.accent;
                song.cover = item.cover;
            }
        } else {
            self.current_song = Some(UiSong {
                id: item.song_id,
                bvid: item.bvid,
                cid: item.cid,
                title: item.title,
                artist: item.artist,
                duration: item.duration,
                favorite,
                accent: item.accent,
                cover: item.cover,
                cache_status: None,
                page: None,
            });
            self.progress = 0.0;
        }
        if status == PlaybackStatus::Playing && self.last_history_song_id != Some(item.song_id) {
            self.last_history_song_id = Some(item.song_id);
            self.pending_worker
                .push(WorkerCommand::RecordPlayed { song_id: item.song_id });
        }
        let position = if status == PlaybackStatus::Stopped {
            0.0
        } else {
            self.current_position_secs()
        };
        self.push_session_save(position);
    }

    pub(super) fn known_favorite(&self, item: &PlaybackItem) -> bool {
        if let Some(song) = self.songs.iter().find(|song| song.id == item.song_id) {
            return song.favorite;
        }
        if let Some(song) = self
            .current_song
            .as_ref()
            .filter(|song| song.id == item.song_id)
        {
            return song.favorite;
        }
        item.favorite
    }
}
