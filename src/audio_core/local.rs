use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::sync::mpsc;

use crate::audio_core::shared::{EngineShared, PlaybackError};

use super::net::NET_CHUNK_LIMIT;

/// 本地缓存文件流：按与网络流相同的字节 channel 输出，支持取消/代数检查。
pub(super) async fn stream_local_file(
    path: &Path,
    tx: mpsc::Sender<Vec<u8>>,
    shared: &Arc<EngineShared>,
    generation: u64,
) -> Result<(), PlaybackError> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|e| PlaybackError::Decode(format!("无法打开本地缓存文件: {e}")))?;
    let mut buf = vec![0u8; NET_CHUNK_LIMIT];
    loop {
        if shared.is_cancelled() || shared.generation() != generation {
            return Ok(());
        }
        let n = file
            .read(&mut buf)
            .map_err(|e| PlaybackError::Decode(format!("读取本地缓存文件失败: {e}")))?;
        if n == 0 {
            return Ok(());
        }
        shared.bytes_received.fetch_add(n as u64, Ordering::Relaxed);
        shared.chunks_received.fetch_add(1, Ordering::Relaxed);
        if tx.send(buf[..n].to_vec()).await.is_err() {
            return Ok(());
        }
    }
}
