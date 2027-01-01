pub mod client;
mod audio;
pub(crate) mod constants;
pub mod error;
pub mod input;
pub mod models;
mod pages;
pub(crate) mod search;
pub mod track;

#[cfg(test)]
#[path = "page_tests.rs"]
mod page_tests;

pub use client::BilibiliClient;
pub use constants::USER_AGENT;
pub use error::BilibiliError;
pub use input::{VideoInput, clean_page_title, page_from_url, parse_video_input, watch_url};
pub use models::{VideoCard, VideoOwner};
pub use search::SearchDataItem;
pub use track::BilibiliTrack;
