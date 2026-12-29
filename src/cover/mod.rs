pub mod fetch;
pub mod store;
pub mod thumbnail;

use std::fmt;
use std::path::PathBuf;

/// 缓存封面缩略图边长（正方形，中心裁切）。
pub const COVER_THUMB_SIZE: u32 = 160;
/// 封面缓存磁盘上限默认值：200MB。
pub const DEFAULT_COVER_LIMIT_BYTES: u64 = 200 * 1024 * 1024;
/// 单张封面下载体积上限：6MB。
pub const MAX_COVER_RESPONSE_BYTES: usize = 6 * 1024 * 1024;

/// 解码后的封面缩略图：可直接用于 UI 或 SMTC。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverImage {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
pub enum CoverError {
    InvalidUrl(String),
    Io(String),
    Http(String),
    TooLarge,
    Decode(String),
}

impl fmt::Display for CoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(msg) => write!(f, "无效的封面地址: {msg}"),
            Self::Io(msg) => write!(f, "封面缓存文件操作失败: {msg}"),
            Self::Http(msg) => write!(f, "下载封面失败: {msg}"),
            Self::TooLarge => write!(f, "封面文件超过大小上限"),
            Self::Decode(msg) => write!(f, "处理封面图片失败: {msg}"),
        }
    }
}

impl std::error::Error for CoverError {}

impl From<std::io::Error> for CoverError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

#[cfg(test)]
mod tests;
