use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::worker_tests::{TestServer, enable, payload};
use crate::audio_core::StreamSink;
use crate::audio_core::net::stream_audio;
use crate::audio_core::shared::EngineShared;
use crate::audio_core::source::{ResolvedAudio, StaticSource, TrackSource};
use crate::cache::runtime::CacheRuntime;
use crate::cache::store::CacheStore;
use crate::cache::types::{CacheEntryStatus, CacheKey};
use crate::cache::{DEFAULT_LIMIT_BYTES, SETTING_ENABLED, metadata};
use crate::music::MusicService;
use crate::storage::{StorageError, now_unix_seconds};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) struct TempCacheDir {
    path: std::path::PathBuf,
}

impl TempCacheDir {
    pub(crate) fn new(prefix: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bilimusic-cache-{prefix}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp cache dir");
        Self { path }
    }

    pub(crate) fn store(&self) -> CacheStore {
        CacheStore::new(&self.path)
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempCacheDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub(crate) fn test_runtime(prefix: &str) -> (TempCacheDir, Arc<CacheRuntime>) {
    let dir = TempCacheDir::new(prefix);
    let db = MusicService::in_memory().unwrap().db_arc();
    let runtime = Arc::new(CacheRuntime::new(db, dir.store()));
    (dir, runtime)
}

pub(crate) fn key(suffix: &str) -> CacheKey {
    CacheKey::new(format!("BV{suffix}"), 1)
}

#[test]
fn write_session_commits_atomically_and_updates_metadata() {
    let (dir, runtime) = test_runtime("commit");
    let target = key("Commit0001");
    let session = runtime.acquire_write(&target, true).unwrap().unwrap();
    assert!(runtime.acquire_write(&target, false).unwrap().is_none());
    session.write(b"hello audio").unwrap();
    assert!(!runtime.store().final_path(&target).unwrap().exists());
    session.finish_success();

    let path = runtime.ready_path(&target).expect("应可播放本地缓存");
    assert_eq!(std::fs::read(&path).unwrap(), b"hello audio");
    assert_eq!(runtime.store().part_len(&target), 0);
    let entry = runtime.entry(&target).unwrap();
    assert_eq!(entry.status, CacheEntryStatus::Ready);
    assert_eq!(entry.size, 11);
    assert_eq!(entry.error, "");
    assert!(!dir.path.join("audio_cache").exists());
}

#[test]
fn abort_keeps_partial_for_resume_and_resumes_from_offset() {
    let (_dir, runtime) = test_runtime("resume");
    let target = key("Resume0001");
    let session = runtime.acquire_write(&target, true).unwrap().unwrap();
    session.write(b"first-").unwrap();
    session.abort(None);
    assert!(runtime.ready_path(&target).is_none());
    assert_eq!(runtime.store().part_len(&target), 6);
    let entry = runtime.entry(&target).unwrap();
    assert_eq!(entry.status, CacheEntryStatus::Caching);
    assert_eq!(entry.size, 6);

    let resumed = runtime.acquire_write(&target, false).unwrap().unwrap();
    assert_eq!(resumed.bytes_written(), 6);
    resumed.write(b"second").unwrap();
    resumed.finish_success();
    let path = runtime.ready_path(&target).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"first-second");
}

#[test]
fn lru_eviction_removes_least_recently_played() {
    let (_dir, runtime) = test_runtime("lru");
    runtime
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            metadata::set_setting(conn, "cache_limit_bytes", "8", now_unix_seconds())
                .map_err(StorageError::from)
        })
        .unwrap();
    assert_eq!(runtime.limit_bytes(), 8);

    let keys = [key("LruA000001"), key("LruB000001"), key("LruC000001")];
    for (index, target) in keys.iter().enumerate() {
        let session = runtime.acquire_write(target, true).unwrap().unwrap();
        session.write(b"1234").unwrap();
        session.finish_success();
        let played_at = (index as i64 + 1) * 10;
        runtime
            .db()
            .with_conn(|conn| -> Result<(), StorageError> {
                metadata::touch_played(conn, target, played_at).map_err(StorageError::from)
            })
            .unwrap();
    }
    assert!(runtime.ready_path(&keys[0]).is_none(), "最久未播放应被清理");
    assert!(runtime.ready_path(&keys[1]).is_some());
    assert!(runtime.ready_path(&keys[2]).is_some());
    assert_eq!(runtime.summary().used_bytes, 8);
}

#[test]
fn summary_defaults_to_disabled_with_5gb_limit_and_clear_removes_all() {
    let (_dir, runtime) = test_runtime("summary");
    let summary = runtime.summary();
    assert!(!summary.enabled);
    assert!(!summary.consent_seen);
    assert_eq!(summary.limit_bytes, DEFAULT_LIMIT_BYTES);
    assert_eq!(DEFAULT_LIMIT_BYTES, 5 * 1024 * 1024 * 1024);

    let target = key("Clear00001");
    let session = runtime.acquire_write(&target, true).unwrap().unwrap();
    session.write(b"abc").unwrap();
    session.finish_success();
    assert_eq!(runtime.summary().ready_count, 1);
    runtime.clear().unwrap();
    assert!(runtime.entry(&target).is_none());
    assert!(runtime.ready_path(&target).is_none());
    assert!(
        runtime.store().part_path(&target).is_err()
            || !runtime.store().part_path(&target).unwrap().exists()
    );
}

#[test]
fn playback_sink_commits_on_complete_and_keeps_partial_on_abort() {
    use crate::audio_core::StreamSink;
    let (_dir, runtime) = test_runtime("sink");
    runtime.set_enabled(true).unwrap();
    runtime
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            metadata::set_setting(conn, SETTING_ENABLED, "1", now_unix_seconds())
                .map_err(StorageError::from)
        })
        .unwrap();

    let first = key("Sink000001");
    let sink = runtime.playback_sink(&first).expect("应创建写缓存 sink");
    sink.write(b"abc");
    sink.abort();
    assert!(runtime.ready_path(&first).is_none());
    assert_eq!(runtime.store().part_len(&first), 3);
    assert_eq!(
        runtime.entry(&first).unwrap().status,
        CacheEntryStatus::Caching
    );

    let second = key("Sink000002");
    let sink = runtime.playback_sink(&second).expect("应创建写缓存 sink");
    sink.write(b"abcdef");
    sink.complete();
    let path = runtime.ready_path(&second).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"abcdef");

    runtime
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            metadata::set_setting(conn, SETTING_ENABLED, "0", now_unix_seconds())
                .map_err(StorageError::from)
        })
        .unwrap();
    assert!(runtime.playback_sink(&key("Sink000003")).is_none());
}

#[test]
fn streaming_playback_writes_cache_and_commits_on_complete() {
    let (_dir, runtime) = test_runtime("playback-cache");
    enable(&runtime);
    let body = payload();
    let server = TestServer::start(body.clone(), false);
    let target = key("PlayCache01");
    let sink = runtime.playback_sink(&target).expect("应创建写缓存 sink");
    let source: Arc<dyn TrackSource> = Arc::new(StaticSource::new(
        ResolvedAudio::new(vec![server.url.clone()]).with_sink(Some(sink as Arc<dyn StreamSink>)),
    ));
    let shared = Arc::new(EngineShared::new());
    let generation = shared.begin_session();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
    let client = reqwest::Client::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(stream_audio(
        client,
        source,
        tx,
        Arc::clone(&shared),
        generation,
    ));
    let mut received = Vec::new();
    while let Ok(chunk) = rx.try_recv() {
        received.extend_from_slice(&chunk);
    }
    assert_eq!(received, body);
    assert!(shared.last_error().is_none());
    let path = runtime.ready_path(&target).expect("边下边播应提交缓存");
    assert_eq!(std::fs::read(path).unwrap(), body);
}

#[test]
fn local_cache_file_plays_without_network() {
    let dir = TempCacheDir::new("local-source");
    let path = dir.path().join("cached.m4s");
    let body = payload();
    std::fs::write(&path, &body).unwrap();
    let source: Arc<dyn TrackSource> =
        Arc::new(StaticSource::new(ResolvedAudio::local(path.clone())));
    let shared = Arc::new(EngineShared::new());
    let generation = shared.begin_session();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
    let client = reqwest::Client::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(stream_audio(
        client,
        source,
        tx,
        Arc::clone(&shared),
        generation,
    ));
    let mut received = Vec::new();
    while let Ok(chunk) = rx.try_recv() {
        received.extend_from_slice(&chunk);
    }
    assert_eq!(received, body);
    assert!(shared.last_error().is_none());
    assert_eq!(
        shared.bytes_received.load(Ordering::Relaxed),
        body.len() as u64
    );
}
