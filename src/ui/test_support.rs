use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use bili_music_core::bilibili::VideoCard;
use bili_music_core::music::MusicService;
use bili_music_core::music::models::NewSong;
use bili_music_core::playback::{PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot};
use bili_music_core::queue::PlayMode as AudioPlayMode;

use crate::ui::model::{SearchCommand, WorkerCommand};
use crate::ui::render::{self, UiSnapshot};
use crate::ui::service::{execute, initial_event};
use crate::ui::state::AppState;

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bilimusic-phase3b-{prefix}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub(crate) fn add_song(
    service: &MusicService,
    bvid: &str,
    title: &str,
    artist: &str,
    duration: i64,
) -> i64 {
    let mut new = NewSong::new(bvid, 1, title);
    new.artist = artist.to_string();
    new.duration = duration;
    service.library().add_song(new).unwrap().id
}

pub(crate) struct Harness {
    pub(crate) state: AppState,
    pub(crate) service: MusicService,
}

impl Harness {
    pub(crate) fn in_memory() -> Self {
        Self::from_service(MusicService::in_memory().unwrap())
    }

    pub(crate) fn open(path: &Path) -> Self {
        Self::from_service(MusicService::open(path).unwrap())
    }

    pub(crate) fn from_service(service: MusicService) -> Self {
        let mut harness = Self {
            state: AppState::new(),
            service,
        };
        harness.bootstrap();
        harness
    }

    pub(crate) fn bootstrap(&mut self) {
        let event = initial_event(&self.service);
        let follow_ups = self.state.handle_event(event);
        self.drive(follow_ups);
    }

    pub(crate) fn drive(&mut self, commands: Vec<WorkerCommand>) {
        let mut queue: VecDeque<WorkerCommand> = commands.into();
        let mut steps = 0;
        while let Some(command) = queue.pop_front() {
            assert!(steps < 500, "UI 命令循环未收敛");
            steps += 1;
            let event = execute(&self.service, command);
            let follow_ups = self.state.handle_event(event);
            queue.extend(follow_ups);
        }
    }

    pub(crate) fn snapshot(&self) -> UiSnapshot {
        render::snapshot(&self.state)
    }

    pub(crate) fn refresh_library(&mut self) {
        let commands = self.state.navigate_library();
        self.drive(commands);
    }

    pub(crate) fn refresh_favorites(&mut self) {
        let id = self
            .state
            .playlists
            .iter()
            .find(|playlist| playlist.is_favorites)
            .expect("系统「我喜欢的」歌单应存在")
            .id;
        let commands = self.state.select_playlist(id);
        self.drive(commands);
    }

    pub(crate) fn open_playlist(&mut self, playlist_id: i64) {
        let commands = self.state.select_playlist(playlist_id);
        self.drive(commands);
    }
}

pub(crate) fn platform_harness_with_songs() -> Harness {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVplat00001", "晴天", "周杰伦", 200);
    add_song(&service, "BVplat00002", "Lemon", "米津玄師", 100);
    add_song(&service, "BVplat00003", "夜航星", "不才", 150);
    Harness::from_service(service)
}

pub(crate) fn set_platform_playing(harness: &mut Harness, current_index: usize) {
    let items = harness
        .state
        .songs
        .iter()
        .map(|song| PlaybackItem {
            song_id: song.id,
            bvid: song.bvid.clone(),
            cid: song.cid,
            title: song.title.clone(),
            artist: song.artist.clone(),
            duration: song.duration,
            favorite: song.favorite,
            accent: song.accent,
            cover: song.cover.clone(),
        })
        .collect();
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
            items,
            current_index: Some(current_index),
            preview: None,
            status: PlaybackStatus::Playing,
            mode: AudioPlayMode::RepeatAll,
            volume: 0.7,
        }));
}

pub(crate) fn search_card(bvid: &str, cid: i64, title: &str) -> VideoCard {
    VideoCard {
        bvid: bvid.to_string(),
        cid,
        title: title.to_string(),
        artist: "测试UP主".to_string(),
        cover: "https://i0.hdslb.com/example.jpg".to_string(),
        duration: 200,
        views: 12_345,
        page_count: 1,
        page_number: None,
    }
}

/// 构造多 P 合集的某个分 P 卡片，用于验证搜索页的合集展开。
pub(crate) fn collection_card(
    bvid: &str,
    cid: i64,
    title: &str,
    page_count: u32,
    page_number: u32,
) -> VideoCard {
    VideoCard {
        page_count,
        page_number: Some(page_number),
        duration: 300,
        ..search_card(bvid, cid, title)
    }
}

pub(crate) fn start_search(harness: &mut Harness, query: &str) -> (u64, String) {
    harness.state.reset_search_dialog();
    let commands = harness.state.submit_search(query);
    let command = commands.into_iter().next().expect("应发出搜索命令");
    match command {
        SearchCommand::Search { token, input } => (token, input),
        SearchCommand::Shutdown => panic!("不应发出 Shutdown"),
    }
}
