//! 边下边播写缓存与本地缓存播放的集成测试（Playback sink 与流式播放入口）。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::tests::{TempCacheDir, key, test_runtime};
use super::worker_tests::{TestServer, enable, payload};
use crate::audio_core::StreamSink;
use crate::audio_core::net::stream_audio;
use crate::audio_core::shared::EngineShared;
use crate::audio_core::source::{ResolvedAudio, StaticSource, TrackSource};
use crate::cache::types::CacheEntryStatus;
use crate::cache::{SETTING_ENABLED, metadata};
use crate::storage::{StorageError, now_unix_seconds};

#[test]
fn playback_sink_commits_on_complete_and_keeps_partial_on_abort() {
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
