use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::audio_core::source::{ResolveFuture, ResolvedAudio};
use crate::cache::CacheWorker;
use crate::cache::types::{CacheCommand, CacheEntryStatus};
use crate::cache::worker::AudioUrlProvider;
use crate::storage::StorageError;

use super::tests::{TempCacheDir, key, test_runtime};

pub(super) fn payload() -> Vec<u8> {
    (0..200u32).map(|i| (i % 251) as u8).collect()
}

pub(super) struct TestServer {
    pub(super) url: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl TestServer {
    pub(super) fn start(body: Vec<u8>, cut_first: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let request_log = Arc::clone(&requests);
        let stop_flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut cut_pending = cut_first;
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = Vec::new();
                        let mut buf = [0u8; 1024];
                        loop {
                            match stream.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => {
                                    request.extend_from_slice(&buf[..n]);
                                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                        let text = String::from_utf8_lossy(&request).to_string();
                        request_log.lock().unwrap().push(text.clone());
                        let start = parse_range_start(&text).unwrap_or(0) as usize;
                        let start = start.min(body.len());
                        let rest = &body[start..];
                        let mut headers = if start > 0 {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                                rest.len(),
                                start,
                                body.len() - 1,
                                body.len()
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                rest.len()
                            )
                        };
                        headers.push_str("");
                        let _ = stream.write_all(headers.as_bytes());
                        if cut_pending && start == 0 {
                            cut_pending = false;
                            let partial = rest.len() / 2;
                            let _ = stream.write_all(&rest[..partial]);
                            let _ = stream.flush();
                        } else {
                            let _ = stream.write_all(rest);
                            let _ = stream.flush();
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://{addr}/audio.m4s"),
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn parse_range_start(request: &str) -> Option<u64> {
    for line in request.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("range: bytes=") {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(value) = digits.parse::<u64>() {
                return Some(value);
            }
        }
    }
    None
}

struct StaticProvider {
    url: String,
    fail: Arc<AtomicBool>,
}

impl AudioUrlProvider for StaticProvider {
    fn resolve(&self, _bvid: String, _cid: i64) -> ResolveFuture<'static> {
        let url = self.url.clone();
        let fail = self.fail.clone();
        Box::pin(async move {
            if fail.load(Ordering::Relaxed) {
                return Err("模拟解析失败".to_string());
            }
            Ok(ResolvedAudio {
                urls: vec![url],
                ..ResolvedAudio::default()
            })
        })
    }
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    condition()
}

pub(super) fn enable(runtime: &Arc<crate::cache::CacheRuntime>) {
    runtime.set_enabled(true).unwrap();
    runtime
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            crate::cache::metadata::set_setting(
                conn,
                crate::cache::SETTING_CONSENT_SEEN,
                "1",
                crate::storage::now_unix_seconds(),
            )
            .map_err(StorageError::from)
        })
        .unwrap();
}

fn insert_library_song(runtime: &Arc<crate::cache::CacheRuntime>, key: &crate::cache::CacheKey) {
    runtime
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute(
                "INSERT INTO songs (bvid, cid, title, created_at, updated_at) VALUES (?1, ?2, '缓存测试', 0, 0)",
                rusqlite::params![key.bvid, key.cid],
            )?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn worker_retries_interrupted_stream_with_range_and_commits() {
    let _dir = TempCacheDir::new("worker-retry");
    let (_dir2, runtime) = test_runtime("worker-retry-rt");
    enable(&runtime);
    let body = payload();
    let server = TestServer::start(body.clone(), true);
    let provider: Arc<dyn AudioUrlProvider> = Arc::new(StaticProvider {
        url: server.url.clone(),
        fail: Arc::new(AtomicBool::new(false)),
    });
    let worker = CacheWorker::spawn_with(runtime.clone(), provider);
    let target = key("WorkerRetry1");
    worker.send(CacheCommand::EnqueueKeys(vec![target.clone()]));
    assert!(wait_until(|| runtime.ready_path(&target).is_some()));
    let path = runtime.ready_path(&target).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), body);
    let requests = server.requests();
    assert!(requests.len() >= 2, "应发生断线重试: {}", requests.len());
    assert!(
        requests
            .iter()
            .any(|request| parse_range_start(request).is_some_and(|start| start > 0)),
        "重试应携带 Range 续传头"
    );
}

#[test]
fn worker_resumes_existing_part_file_from_offset() {
    let (_dir, runtime) = test_runtime("worker-part");
    enable(&runtime);
    let body = payload();
    let target = key("WorkerPart01");
    insert_library_song(&runtime, &target);
    let session = runtime.acquire_write(&target, true).unwrap().unwrap();
    session.write(&body[..50]).unwrap();
    session.abort(None);
    assert_eq!(runtime.store().part_len(&target), 50);

    let server = TestServer::start(body.clone(), false);
    let provider: Arc<dyn AudioUrlProvider> = Arc::new(StaticProvider {
        url: server.url.clone(),
        fail: Arc::new(AtomicBool::new(false)),
    });
    let worker = CacheWorker::spawn_with(runtime.clone(), provider);
    worker.send(CacheCommand::EnqueueKeys(vec![target.clone()]));
    assert!(wait_until(|| runtime.ready_path(&target).is_some()));
    assert_eq!(
        std::fs::read(runtime.ready_path(&target).unwrap()).unwrap(),
        body
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|request| parse_range_start(request) == Some(50))
    );
}

#[test]
fn worker_records_failure_reason_and_retries_failed_entries() {
    let (_dir, runtime) = test_runtime("worker-fail");
    enable(&runtime);
    let body = payload();
    let server = TestServer::start(body.clone(), false);
    let fail = Arc::new(AtomicBool::new(true));
    let provider: Arc<dyn AudioUrlProvider> = Arc::new(StaticProvider {
        url: server.url.clone(),
        fail: Arc::clone(&fail),
    });
    let worker = CacheWorker::spawn_with(runtime.clone(), provider);
    let target = key("WorkerFail01");
    insert_library_song(&runtime, &target);
    worker.send(CacheCommand::EnqueueKeys(vec![target.clone()]));
    assert!(wait_until(|| {
        runtime
            .entry(&target)
            .is_some_and(|entry| entry.status == CacheEntryStatus::Failed)
    }));
    let entry = runtime.entry(&target).unwrap();
    assert!(entry.error.contains("模拟解析失败"));
    assert_eq!(runtime.summary().failed_count, 1);

    fail.store(false, Ordering::Relaxed);
    worker.send(CacheCommand::RetryFailed);
    assert!(wait_until(|| runtime.ready_path(&target).is_some()));
    assert_eq!(
        std::fs::read(runtime.ready_path(&target).unwrap()).unwrap(),
        body
    );
}
