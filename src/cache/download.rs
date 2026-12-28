use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::RANGE;

use crate::audio_core::source::ResolvedAudio;
use crate::cache::runtime::CacheRuntime;
use crate::cache::session::CacheWriteSession;
use crate::cache::types::CacheKey;
use crate::cache::worker::AudioUrlProvider;

const MAX_ATTEMPTS: u32 = 8;
const MAX_REFRESH: u32 = 2;
const RETRY_DELAY: Duration = Duration::from_millis(120);

pub(super) fn run_job(
    runtime: Arc<CacheRuntime>,
    resolver: Arc<dyn AudioUrlProvider>,
    client: reqwest::Client,
    key: CacheKey,
    cancel: Arc<AtomicBool>,
) {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(rt) = result else {
        runtime.mark_failed(&key, 0, "无法创建缓存下载运行时");
        return;
    };
    rt.block_on(run_job_async(runtime, resolver, client, key, cancel));
}

fn valid_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}

fn sanitize_error(message: &str) -> String {
    let single_line: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(160)
        .collect();
    single_line.trim().to_string()
}

async fn resolve_urls(
    resolver: &Arc<dyn AudioUrlProvider>,
    key: &CacheKey,
) -> Result<ResolvedAudio, String> {
    let mut audio = resolver
        .resolve(key.bvid.clone(), key.cid)
        .await
        .map_err(|msg| sanitize_error(&msg))?;
    audio.urls.retain(|url| valid_url(url));
    if audio.urls.is_empty() {
        return Err("没有可用的音频地址".to_string());
    }
    Ok(audio)
}

enum StreamEnd {
    Complete,
    Cancelled,
    Retry(String, bool),
}

/// 轮询取消标记，让下载与网络等待在切歌/关闭/退出时及时中止（避免最长等待读超时）。
async fn wait_cancel(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn fetch_into_session(
    client: &reqwest::Client,
    session: &Arc<CacheWriteSession>,
    audio: &ResolvedAudio,
    url: &str,
    cancel: &AtomicBool,
) -> StreamEnd {
    let offset = session.bytes_written();
    let mut request = client.get(url);
    for (name, value) in &audio.headers {
        request = request.header(name, value);
    }
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
    }
    let response = tokio::select! {
        result = request.send() => match result {
            Ok(resp) => resp,
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    return StreamEnd::Cancelled;
                }
                return StreamEnd::Retry(
                    format!(
                        "网络连接失败: {}",
                        sanitize_error(&err.without_url().to_string())
                    ),
                    false,
                );
            }
        },
        _ = wait_cancel(cancel) => return StreamEnd::Cancelled,
    };
    let status = response.status();
    if matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE
    ) {
        return StreamEnd::Retry(format!("音频地址已失效（HTTP {}）", status.as_u16()), true);
    }
    if !status.is_success() {
        return StreamEnd::Retry(format!("下载失败（HTTP {}）", status.as_u16()), false);
    }
    if offset > 0
        && status == StatusCode::OK
        && let Err(err) = session.reset()
    {
        return StreamEnd::Retry(format!("写入缓存失败: {err}"), false);
    }
    let mut response = response;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return StreamEnd::Cancelled;
        }
        let chunk = tokio::select! {
            result = response.chunk() => result,
            _ = wait_cancel(cancel) => return StreamEnd::Cancelled,
        };
        match chunk {
            Ok(Some(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                if let Err(err) = session.write(&chunk) {
                    return StreamEnd::Retry(format!("写入缓存失败: {err}"), false);
                }
            }
            Ok(None) => return StreamEnd::Complete,
            Err(_) => {
                if cancel.load(Ordering::Relaxed) {
                    return StreamEnd::Cancelled;
                }
                return StreamEnd::Retry("网络连接中断".to_string(), false);
            }
        }
    }
}

async fn run_job_async(
    runtime: Arc<CacheRuntime>,
    resolver: Arc<dyn AudioUrlProvider>,
    client: reqwest::Client,
    key: CacheKey,
    cancel: Arc<AtomicBool>,
) {
    if cancel.load(Ordering::Relaxed) || !runtime.is_enabled() {
        return;
    }
    if runtime.ready_path(&key).is_some() {
        return;
    }
    let resolve_result = tokio::select! {
        result = resolve_urls(&resolver, &key) => result,
        _ = wait_cancel(&cancel) => return,
    };
    let mut audio = match resolve_result {
        Ok(audio) => audio,
        Err(err) => {
            if cancel.load(Ordering::Relaxed) || runtime.is_active(&key) {
                return;
            }
            let size = runtime.store().part_len(&key) as i64;
            runtime.mark_failed(&key, size, &err);
            return;
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let session = match runtime.acquire_write(&key, false) {
        Ok(Some(session)) => Arc::new(session),
        Ok(None) => return,
        Err(err) => {
            if !runtime.is_active(&key) {
                runtime.mark_failed(&key, 0, &format!("无法写入缓存文件: {err}"));
            }
            return;
        }
    };
    let mut refresh_left = MAX_REFRESH;
    let mut attempts: u32 = 0;
    let mut last_error = "缓存下载失败".to_string();
    while attempts < MAX_ATTEMPTS {
        if cancel.load(Ordering::Relaxed) || !runtime.is_enabled() {
            session.abort(None);
            return;
        }
        attempts += 1;
        let url_index = (attempts as usize - 1) % audio.urls.len().max(1);
        let url = audio.urls[url_index].clone();
        match fetch_into_session(&client, &session, &audio, &url, &cancel).await {
            StreamEnd::Complete => {
                session.finish_success();
                return;
            }
            StreamEnd::Cancelled => {
                session.abort(None);
                return;
            }
            StreamEnd::Retry(message, expired) => {
                last_error = message;
                if expired && refresh_left > 0 {
                    refresh_left -= 1;
                    let refresh_result = tokio::select! {
                        result = resolve_urls(&resolver, &key) => result,
                        _ = wait_cancel(&cancel) => {
                            session.abort(None);
                            return;
                        }
                    };
                    if let Ok(fresh) = refresh_result {
                        audio = fresh;
                    }
                }
                if attempts < MAX_ATTEMPTS {
                    tokio::time::sleep(RETRY_DELAY).await;
                }
            }
        }
    }
    session.abort(Some(last_error));
}
