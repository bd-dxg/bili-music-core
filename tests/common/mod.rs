#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct MockConfig {
    pub body: Vec<u8>,
    /// 前 N 个请求直接返回该 HTTP 状态码。
    pub fail_first_status: Option<(usize, u16)>,
    /// 前 N 个请求只发送前 M 字节后断开连接，模拟网络中断。
    pub drop_after: Option<(usize, usize)>,
}

pub struct MockServer {
    pub url: String,
    pub requests: Arc<AtomicUsize>,
    pub ranges: Arc<Mutex<Vec<Option<String>>>>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockServer {
    pub fn start(config: MockConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let body = Arc::new(config.body);
        let fail = config.fail_first_status;
        let drop_after = config.drop_after;
        let requests_for_thread = requests.clone();
        let ranges_for_thread = ranges.clone();
        let shutdown_for_thread = shutdown.clone();
        let handle = thread::spawn(move || {
            while !shutdown_for_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let body = body.clone();
                        let requests = requests_for_thread.clone();
                        let ranges = ranges_for_thread.clone();
                        let requests_index = requests.fetch_add(1, Ordering::SeqCst);
                        thread::spawn(move || {
                            handle_connection(stream, &body, requests_index, fail, drop_after, &ranges);
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://{addr}/audio.m4s"),
            requests,
            ranges,
            shutdown,
            handle: Some(handle),
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    body: &[u8],
    request_index: usize,
    fail: Option<(usize, u16)>,
    drop_after: Option<(usize, usize)>,
    ranges: &Mutex<Vec<Option<String>>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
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
                if request.len() > 64 * 1024 {
                    return;
                }
            }
            Err(_) => return,
        }
    }
    let text = String::from_utf8_lossy(&request);
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            Some(value.trim().to_string())
        } else {
            None
        }
    });
    ranges.lock().unwrap().push(range.clone());

    if let Some((count, status)) = fail
        && request_index < count
    {
        let response =
            format!("HTTP/1.1 {status} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(response.as_bytes());
        return;
    }

    let total = body.len();
    let (start, status) = match range.as_deref().and_then(parse_range_start) {
        Some(start) if start < total => (start, 206u16),
        Some(_) => {
            let response = "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(response.as_bytes());
            return;
        }
        None => (0usize, 200u16),
    };
    let slice = &body[start..];
    let mut headers = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\n",
        if status == 206 { "Partial Content" } else { "OK" },
        slice.len()
    );
    if status == 206 {
        headers.push_str(&format!(
            "Content-Range: bytes {start}-{}/{total}\r\n",
            total - 1
        ));
    }
    headers.push_str("Connection: close\r\n\r\n");
    if stream.write_all(headers.as_bytes()).is_err() {
        return;
    }

    let drop_this = drop_after.is_some_and(|(count, _)| request_index < count);
    let payload = if drop_this {
        let limit = drop_after.unwrap().1.min(slice.len());
        &slice[..limit]
    } else {
        slice
    };
    for chunk in payload.chunks(16 * 1024) {
        if stream.write_all(chunk).is_err() {
            return;
        }
    }
    let _ = stream.flush();
    // drop_this 时直接关闭连接：客户端在 Content-Length 未收满时会收到连接中断错误。
}

fn parse_range_start(value: &str) -> Option<usize> {
    let rest = value.strip_prefix("bytes=")?;
    let start = rest.split('-').next()?;
    start.parse::<usize>().ok()
}

pub fn load_fixture() -> Vec<u8> {
    let path = std::path::Path::new("target/research/audio-30232.m4s");
    std::fs::read(path).unwrap_or_else(|_| {
        panic!(
            "缺少测试音源 fixture {}，请先运行 cargo test --test live_bilibili_probe -- --ignored --nocapture",
            path.display()
        )
    })
}
