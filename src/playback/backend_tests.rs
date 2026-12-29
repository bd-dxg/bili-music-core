use super::*;
use crate::audio_core::source::ResolveFuture;
use crate::cache::CacheStore;
use crate::music::MusicService;
use std::sync::atomic::AtomicU64;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempStore(std::path::PathBuf);

impl TempStore {
    fn new() -> Self {
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("bilimusic-backend-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct EchoSource;

impl TrackSource for EchoSource {
    fn resolve(&self) -> ResolveFuture<'_> {
        Box::pin(async {
            Ok(ResolvedAudio::new(vec![
                "https://example.com/audio.m4s".to_string(),
            ]))
        })
    }
}

fn runtime(temp: &TempStore) -> Arc<CacheRuntime> {
    let db = MusicService::in_memory().unwrap().db_arc();
    let runtime = Arc::new(CacheRuntime::new(db, CacheStore::new(&temp.0)));
    runtime.set_enabled(true).unwrap();
    runtime
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn ready_cache_prefers_local_file_source() {
    let temp = TempStore::new();
    let runtime = runtime(&temp);
    let key = CacheKey::new("BVbackend001", 7);
    let session = runtime.acquire_write(&key, true).unwrap().unwrap();
    session.write(b"cached-bytes").unwrap();
    session.finish_success();
    let expected = runtime.ready_path(&key).unwrap();

    let provider = BilibiliProvider::with_cache(Arc::clone(&runtime));
    let item = PlaybackItem {
        song_id: 1,
        bvid: "BVbackend001".to_string(),
        cid: 7,
        title: "缓存歌曲".to_string(),
        artist: "测试".to_string(),
        duration: 100,
        favorite: false,
        accent: 0,
        cover: String::new(),
    };
    let source = provider.source_for(&item);
    let resolved = block_on(source.resolve()).unwrap();
    assert_eq!(resolved.local_file, Some(expected));
    assert!(resolved.sink.is_none());
    assert!(runtime.entry(&key).unwrap().last_played_at.is_some());
}

#[test]
fn uncached_track_attaches_sink_and_commits_on_complete() {
    let temp = TempStore::new();
    let runtime = runtime(&temp);
    let key = CacheKey::new("BVbackend002", 8);
    let track = CachingTrack {
        inner: Arc::new(EchoSource),
        runtime: Arc::clone(&runtime),
        key: key.clone(),
        sink: Arc::new(Mutex::new(None)),
    };
    let resolved = block_on(track.resolve()).unwrap();
    assert!(resolved.local_file.is_none());
    assert_eq!(resolved.urls.len(), 1);
    let sink = resolved.sink.clone().expect("未缓存应附带写缓存 sink");
    sink.write(b"streamed");
    sink.complete();
    let path = runtime.ready_path(&key).expect("完成后应可本地播放");
    assert_eq!(std::fs::read(path).unwrap(), b"streamed");
}

#[test]
fn disabled_cache_does_not_attach_sink() {
    let temp = TempStore::new();
    let runtime = runtime(&temp);
    runtime.set_enabled(false).unwrap();
    let key = CacheKey::new("BVbackend003", 9);
    let track = CachingTrack {
        inner: Arc::new(EchoSource),
        runtime: Arc::clone(&runtime),
        key,
        sink: Arc::new(Mutex::new(None)),
    };
    let resolved = block_on(track.resolve()).unwrap();
    assert!(resolved.sink.is_none());
    assert!(resolved.local_file.is_none());
}
