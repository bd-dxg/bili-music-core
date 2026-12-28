#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use bili_music_core::music::models::NewSong;
use bili_music_core::music::{LibraryService, MusicService};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bilimusic-phase2-{prefix}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn library() -> LibraryService {
    MusicService::in_memory().unwrap().library()
}

pub fn song(bvid: &str, cid: i64, title: &str, artist: &str) -> NewSong {
    let mut new = NewSong::new(bvid, cid, title);
    new.artist = artist.to_string();
    new.cover = "https://example.com/cover.jpg".to_string();
    new.duration = 120;
    new
}
