use std::sync::Arc;

use crate::audio_core::source::{ResolveFuture, TrackSource};
use crate::bilibili::client::BilibiliClient;

/// B 站音源解析器，实现 TrackSource 供音频引擎在 URL 过期/重试时重新获取播放地址。
pub struct BilibiliTrack {
    client: Arc<BilibiliClient>,
    bvid: String,
    cid: Option<i64>,
}

impl BilibiliTrack {
    pub fn new(client: Arc<BilibiliClient>, bvid: impl Into<String>, cid: Option<i64>) -> Self {
        Self {
            client,
            bvid: bvid.into(),
            cid,
        }
    }
}

impl TrackSource for BilibiliTrack {
    fn resolve(&self) -> ResolveFuture<'_> {
        let client = self.client.clone();
        let bvid = self.bvid.clone();
        let cid = self.cid;
        Box::pin(async move {
            client
                .resolve_audio(&bvid, cid)
                .await
                .map_err(|e| e.to_string())
        })
    }
}
