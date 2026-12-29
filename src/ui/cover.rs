use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer, Weak};

use crate::MainWindow;
use crate::ui::dispatch::lock_state;
use crate::ui::model::{CoverCommand, CoverEvent};
use crate::ui::platform::{PlatformSlot, sync_platform};
use crate::ui::render;
use crate::ui::state::AppState;

/// 内存中保留的解码封面图像上限（单张 160×160 RGBA 约 100KB，单一缓存约 30MB），
/// 超出按插入顺序淘汰最旧项。像素缓存与 UI 图像缓存共用同一上限，避免 UI 缓存双倍常驻。
pub(crate) const MAX_COVER_IMAGES: usize = 300;

/// 解码后的封面像素（可跨线程，slint::Image 不可跨线程）。
pub(crate) struct CoverPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 封面像素缓存与请求状态：pending 防重复请求，failed 避免失败后反复重试。
#[derive(Default)]
pub(crate) struct CoverState {
    pixels: HashMap<String, Arc<CoverPixels>>,
    order: VecDeque<String>,
    paths: HashMap<String, PathBuf>,
    pending: HashSet<String>,
    failed: HashSet<String>,
}

impl CoverState {
    pub(crate) fn pixels(&self, url: &str) -> Option<Arc<CoverPixels>> {
        if url.is_empty() {
            return None;
        }
        self.pixels.get(url).cloned()
    }

    pub(crate) fn path(&self, url: &str) -> Option<&Path> {
        self.paths.get(url).map(PathBuf::as_path)
    }

    fn mark_pending(&mut self, url: &str) -> bool {
        if url.is_empty()
            || self.pixels.contains_key(url)
            || self.pending.contains(url)
            || self.failed.contains(url)
        {
            return false;
        }
        self.pending.insert(url.to_string());
        true
    }

    fn cancel_pending(&mut self, url: &str) {
        self.pending.remove(url);
    }

    fn insert_pixels(&mut self, url: String, pixels: Arc<CoverPixels>) {
        if self.pixels.insert(url.clone(), pixels).is_none() {
            self.order.push_back(url);
        }
        while self.order.len() > MAX_COVER_IMAGES {
            if let Some(old) = self.order.pop_front() {
                self.pixels.remove(&old);
            }
        }
    }

    pub(crate) fn handle_event(&mut self, event: CoverEvent) {
        match event {
            CoverEvent::Ready {
                url,
                path,
                width,
                height,
                pixels,
            } => {
                self.pending.remove(&url);
                let expected = (width as usize) * (height as usize) * 4;
                if width > 0 && height > 0 && pixels.len() == expected {
                    self.insert_pixels(
                        url.clone(),
                        Arc::new(CoverPixels {
                            width,
                            height,
                            rgba: pixels,
                        }),
                    );
                    self.paths.insert(url, path);
                } else {
                    self.failed.insert(url);
                }
            }
            CoverEvent::Failed { url } => {
                self.pending.remove(&url);
                self.failed.insert(url);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn is_pending(&self, url: &str) -> bool {
        self.pending.contains(url)
    }

    #[cfg(test)]
    pub(crate) fn is_failed(&self, url: &str) -> bool {
        self.failed.contains(url)
    }

    #[cfg(test)]
    pub(crate) fn image_count(&self) -> usize {
        self.pixels.len()
    }
}

struct CachedImage {
    pixels_id: usize,
    image: Image,
}

#[derive(Default)]
struct ImageCache {
    entries: HashMap<String, CachedImage>,
    order: VecDeque<String>,
}

thread_local! {
    // slint::Image 不是 Send/Sync，仅由 UI 线程（或测试线程）按需从像素缓存构建。
    static IMAGE_CACHE: RefCell<ImageCache> = RefCell::new(ImageCache::default());
}

fn cached_image(url: &str, pixels: Arc<CoverPixels>) -> Image {
    let pixels_id = Arc::as_ptr(&pixels) as usize;
    IMAGE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(entry) = cache.entries.get(url)
            && entry.pixels_id == pixels_id
        {
            return entry.image.clone();
        }
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            &pixels.rgba,
            pixels.width,
            pixels.height,
        );
        let image = Image::from_rgba8(buffer);
        if cache
            .entries
            .insert(
                url.to_string(),
                CachedImage {
                    pixels_id,
                    image: image.clone(),
                },
            )
            .is_none()
        {
            cache.order.push_back(url.to_string());
        }
        while cache.order.len() > MAX_COVER_IMAGES {
            if let Some(old) = cache.order.pop_front() {
                cache.entries.remove(&old);
            }
        }
        image
    })
}

impl AppState {
    pub(crate) fn handle_cover_event(&mut self, event: CoverEvent) {
        self.covers.handle_event(event);
    }

    pub(crate) fn cover_image(&self, url: &str) -> Image {
        match self.covers.pixels(url) {
            Some(pixels) => cached_image(url, pixels),
            None => Image::default(),
        }
    }

    pub(crate) fn cover_path(&self, url: &str) -> Option<PathBuf> {
        self.covers.path(url).map(Path::to_path_buf)
    }

    /// 为当前歌曲、列表可见歌曲与搜索结果按需去重请求封面。
    pub(crate) fn request_missing_covers(&mut self, sender: &Sender<CoverCommand>) {
        let mut urls = Vec::new();
        if let Some(song) = &self.current_song {
            urls.push(song.cover.clone());
        }
        urls.extend(self.songs.iter().map(|song| song.cover.clone()));
        if let Some(dialog) = &self.search_dialog {
            urls.extend(
                dialog
                    .results
                    .iter()
                    .map(|result| result.card.cover.clone()),
            );
        }
        for url in urls {
            if self.covers.mark_pending(&url)
                && sender
                    .send(CoverCommand::Request { url: url.clone() })
                    .is_err()
            {
                self.covers.cancel_pending(&url);
                break;
            }
        }
    }
}

/// 封面加载完成/失败后回到 UI 线程：更新缓存并刷新界面与 SMTC 封面。
pub(crate) fn dispatch_cover_event(
    event: CoverEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    platform: PlatformSlot,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        {
            let mut state = lock_state(&state);
            state.handle_cover_event(event);
        }
        sync_platform(&platform, &state, None);
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递封面事件: {err}");
    }
}
