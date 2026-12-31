use std::io;
use std::time::Duration;

use reqwest::redirect::Policy;

use crate::bilibili::constants::USER_AGENT;
use crate::cover::store::CoverStore;
use crate::cover::thumbnail::decode_thumbnail;
use crate::cover::{CoverError, CoverImage, MAX_COVER_RESPONSE_BYTES};

const REFERER: &str = "https://www.bilibili.com/";
const MAX_URL_LEN: usize = 2048;

/// 仅允许无凭据 HTTPS 的 B 站图床域名，防止下载任意地址或内网探测。
pub fn is_allowed_cover_url(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_URL_LEN {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "hdslb.com"
        || host.ends_with(".hdslb.com")
        || host == "biliimg.com"
        || host.ends_with(".biliimg.com")
}

/// 封面下载客户端：超时 + 重定向只允许留在白名单域名内。
pub fn build_client() -> Result<reqwest::Client, CoverError> {
    let redirect = Policy::custom(|attempt| {
        if attempt.previous().len() >= 4 {
            return attempt.error(io::Error::other("封面重定向次数过多"));
        }
        if is_allowed_cover_url(attempt.url().as_str()) {
            attempt.follow()
        } else {
            attempt.error(io::Error::other("封面重定向到非白名单地址"))
        }
    });
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .redirect(redirect)
        .build()
        .map_err(|err| CoverError::Http(err.to_string()))
}

/// 下载封面（或命中本地缩略图缓存）并返回本地缩略图路径与像素。
pub async fn fetch_cover(
    client: &reqwest::Client,
    store: &CoverStore,
    url: &str,
) -> Result<CoverImage, CoverError> {
    if !is_allowed_cover_url(url) {
        return Err(CoverError::InvalidUrl(url.to_string()));
    }
    if let Some(bytes) = store.read_cached(url) {
        match decode_thumbnail(&bytes) {
            Ok(decoded) => {
                return Ok(CoverImage {
                    path: store.path_for(url),
                    width: decoded.width,
                    height: decoded.height,
                    rgba: decoded.rgba,
                });
            }
            Err(_) => {
                let _ = std::fs::remove_file(store.path_for(url));
            }
        }
    }
    let bytes = download_image(client, url).await?;
    process_and_store(store, url, &bytes)
}

/// 将已下载的封面字节转成缩略图写入缓存并返回像素（便于离线单元测试）。
pub fn process_and_store(
    store: &CoverStore,
    url: &str,
    image_bytes: &[u8],
) -> Result<CoverImage, CoverError> {
    if !is_allowed_cover_url(url) {
        return Err(CoverError::InvalidUrl(url.to_string()));
    }
    if let Some(bytes) = store.read_cached(url)
        && let Ok(decoded) = decode_thumbnail(&bytes)
    {
        return Ok(CoverImage {
            path: store.path_for(url),
            width: decoded.width,
            height: decoded.height,
            rgba: decoded.rgba,
        });
    }
    let (jpeg, decoded) = crate::cover::thumbnail::encode_thumbnail(image_bytes)?;
    let path = store.write_cached(url, &jpeg)?;
    if let Err(err) = store.prune() {
        eprintln!("[bili-music] 清理封面缓存失败: {err}");
    }
    Ok(CoverImage {
        path,
        width: decoded.width,
        height: decoded.height,
        rgba: decoded.rgba,
    })
}

async fn download_image(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, CoverError> {
    let mut response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::REFERER, REFERER)
        .send()
        .await
        .map_err(|err| CoverError::Http(err.to_string()))?;
    if !response.status().is_success() {
        return Err(CoverError::Http(format!("HTTP {}", response.status())));
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_COVER_RESPONSE_BYTES as u64)
    {
        return Err(CoverError::TooLarge);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| CoverError::Http(err.to_string()))?
    {
        if data.len() + chunk.len() > MAX_COVER_RESPONSE_BYTES {
            return Err(CoverError::TooLarge);
        }
        data.extend_from_slice(&chunk);
    }
    if data.is_empty() {
        return Err(CoverError::Http("封面响应为空".to_string()));
    }
    Ok(data)
}
