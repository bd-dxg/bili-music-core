use crate::audio_core::local::stream_local_file;
use crate::audio_core::shared::{EngineShared, PlaybackError};
use crate::audio_core::source::{ResolvedAudio, StreamSink, TrackSource};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::mpsc;

pub(super) const NET_CHUNK_LIMIT: usize = 32 * 1024;
const MAX_ATTEMPTS: u32 = 10;
const MAX_REFRESH: u32 = 1;

enum FailureKind {
    Expired,
    Retryable,
}

enum FetchOutcome {
    Complete,
    Cancelled,
    Failed {
        error: PlaybackError,
        kind: FailureKind,
    },
}

fn sanitized_network_error(err: reqwest::Error) -> String {
    // 去掉 URL，避免把带签名的播放地址写进错误信息或日志。
    err.without_url().to_string()
}

fn valid_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}

/// 每次请求都带 Range 头（首帧为 `bytes=0-`）：B 站境外 CDN 节点会拦截不带 Range 的整段 GET（回 403/567），
/// 带上后境内境外节点都按标准 Range 语义返回整段或 206。
fn range_header(offset: u64) -> String {
    format!("bytes={offset}-")
}

#[allow(clippy::too_many_arguments)]
async fn fetch_once(
    client: &reqwest::Client,
    audio: &ResolvedAudio,
    url: &str,
    offset: &mut u64,
    tx: &mpsc::Sender<Vec<u8>>,
    shared: &Arc<EngineShared>,
    generation: u64,
    sink: Option<&Arc<dyn StreamSink>>,
) -> FetchOutcome {
    let mut request = client.get(url);
    for (name, value) in &audio.headers {
        request = request.header(name, value);
    }
    request = request.header(reqwest::header::RANGE, range_header(*offset));
    let response = match request.send().await {
        Ok(resp) => resp,
        Err(err) => {
            if shared.is_cancelled() {
                return FetchOutcome::Cancelled;
            }
            return FetchOutcome::Failed {
                error: PlaybackError::Network(sanitized_network_error(err)),
                kind: FailureKind::Retryable,
            };
        }
    };
    let status = response.status();
    if !status.is_success() {
        let code = status.as_u16();
        let kind = if matches!(code, 401 | 403 | 404 | 410) {
            FailureKind::Expired
        } else {
            FailureKind::Retryable
        };
        return FetchOutcome::Failed {
            error: PlaybackError::Http(code),
            kind,
        };
    }
    if *offset > 0 && status.as_u16() == 200 {
        return FetchOutcome::Failed {
            error: PlaybackError::Network("音频服务器不支持 Range 续传".to_string()),
            kind: FailureKind::Retryable,
        };
    }

    let mut response = response;
    loop {
        if shared.is_cancelled() || shared.generation() != generation {
            return FetchOutcome::Cancelled;
        }
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                shared
                    .bytes_received
                    .fetch_add(chunk.len() as u64, Ordering::Relaxed);
                shared.chunks_received.fetch_add(1, Ordering::Relaxed);
                if let Some(sink) = sink {
                    sink.write(&chunk);
                }
                for piece in chunk.chunks(NET_CHUNK_LIMIT) {
                    let piece = piece.to_vec();
                    if tx.send(piece).await.is_err() {
                        // 解码线程已退出（取消切歌或停止），静默结束。
                        return FetchOutcome::Cancelled;
                    }
                }
                *offset += chunk.len() as u64;
            }
            Ok(None) => return FetchOutcome::Complete,
            Err(err) => {
                if shared.is_cancelled() {
                    return FetchOutcome::Cancelled;
                }
                return FetchOutcome::Failed {
                    error: PlaybackError::Network(sanitized_network_error(err)),
                    kind: FailureKind::Retryable,
                };
            }
        }
    }
}

async fn resolve(
    source: &Arc<dyn TrackSource>,
    shared: &Arc<EngineShared>,
    generation: u64,
) -> Result<ResolvedAudio, PlaybackError> {
    let mut audio = match source.resolve().await {
        Ok(audio) => audio,
        Err(msg) => return Err(PlaybackError::Source(msg)),
    };
    audio.urls.retain(|url| valid_url(url));
    if audio.urls.is_empty() && audio.local_file.is_none() {
        return Err(PlaybackError::Source("没有可用的音频地址".to_string()));
    }
    if shared.generation() != generation {
        return Err(PlaybackError::Source("会话已取消".to_string()));
    }
    Ok(audio)
}

/// 网络下载任务：顺序拉取音频字节流，写入有界 channel 形成背压。
/// 支持备用 URL、URL 过期重解析和断线 Range 续传；失败时写入 shared 错误状态。
pub async fn stream_audio(
    client: reqwest::Client,
    source: Arc<dyn TrackSource>,
    tx: mpsc::Sender<Vec<u8>>,
    shared: Arc<EngineShared>,
    generation: u64,
) {
    let mut audio = match resolve(&source, &shared, generation).await {
        Ok(audio) => audio,
        Err(err) => {
            shared.fail(generation, err);
            return;
        }
    };
    if let Some(path) = audio.local_file.clone() {
        match stream_local_file(&path, tx.clone(), &shared, generation).await {
            Ok(()) => return,
            Err(err) => {
                if audio.urls.is_empty() {
                    shared.fail(generation, err);
                    return;
                }
                // 本地文件不可用时回退到在线播放（若提供器仍附带地址）。
            }
        }
    }
    let mut offset: u64 = 0;
    let mut url_index: usize = 0;
    let mut same_url_retries: u32 = 0;
    let mut refresh_left: u32 = MAX_REFRESH;
    let mut attempts: u32 = 0;
    let mut last_error = PlaybackError::Source("未知网络错误".to_string());
    let sink = audio.sink.clone();

    while attempts < MAX_ATTEMPTS {
        if shared.is_cancelled() || shared.generation() != generation {
            abort_sink(sink.as_ref());
            return;
        }
        attempts += 1;
        let url_count = audio.urls.len().max(1);
        let url = audio.urls[url_index % url_count].clone();
        let outcome = fetch_once(
            &client,
            &audio,
            &url,
            &mut offset,
            &tx,
            &shared,
            generation,
            sink.as_ref(),
        )
        .await;
        match outcome {
            FetchOutcome::Complete => {
                if let Some(sink) = &sink {
                    sink.complete();
                }
                return;
            }
            FetchOutcome::Cancelled => {
                abort_sink(sink.as_ref());
                return;
            }
            FetchOutcome::Failed { error, kind } => {
                last_error = error;
                let expired = matches!(kind, FailureKind::Expired);
                match kind {
                    FailureKind::Retryable if same_url_retries < 2 => {
                        same_url_retries += 1;
                        shared.network_retries.fetch_add(1, Ordering::Relaxed);
                        tokio::time::sleep(Duration::from_millis(120)).await;
                        continue;
                    }
                    _ => {
                        same_url_retries = 0;
                        url_index += 1;
                        if url_index >= url_count {
                            url_index = 0;
                            if refresh_left > 0 {
                                refresh_left -= 1;
                                shared.url_refreshes.fetch_add(1, Ordering::Relaxed);
                                match resolve(&source, &shared, generation).await {
                                    Ok(fresh) => {
                                        if let Some(path) = fresh.local_file.clone() {
                                            abort_sink(sink.as_ref());
                                            match stream_local_file(
                                                &path,
                                                tx.clone(),
                                                &shared,
                                                generation,
                                            )
                                            .await
                                            {
                                                Ok(()) => return,
                                                Err(err) => {
                                                    shared.fail(generation, err);
                                                    return;
                                                }
                                            }
                                        }
                                        audio = fresh;
                                        shared.network_retries.fetch_add(1, Ordering::Relaxed);
                                        continue;
                                    }
                                    Err(err) => {
                                        abort_sink(sink.as_ref());
                                        shared.fail(generation, err);
                                        return;
                                    }
                                }
                            }
                            if expired {
                                // 所有地址都不可用且无法再刷新（典型为签名 URL 过期）。
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    abort_sink(sink.as_ref());
    shared.fail(generation, last_error);
}

fn abort_sink(sink: Option<&Arc<dyn StreamSink>>) {
    if let Some(sink) = sink {
        sink.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_urls_with_credentials_or_unsupported_schemes() {
        assert!(valid_url("https://cdn.example.com/a.m4s?deadline=1"));
        assert!(!valid_url("file:///C:/music.m4s"));
        assert!(!valid_url("https://user:pass@cdn.example.com/a.m4s"));
        assert!(!valid_url("not a url"));
    }

    #[test]
    fn range_header_always_starts_at_offset() {
        assert_eq!(range_header(0), "bytes=0-");
        assert_eq!(range_header(4096), "bytes=4096-");
    }
}
