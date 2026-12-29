use std::sync::mpsc::{Receiver, Sender};
use std::thread::{self, JoinHandle};

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use slint::Weak;

use bili_music_core::cover::CoverError;
use bili_music_core::cover::CoverImage;
use bili_music_core::cover::fetch::{build_client, fetch_cover};
use bili_music_core::cover::store::CoverStore;

use crate::MainWindow;
use crate::ui::cover::dispatch_cover_event;
use crate::ui::model::{CoverCommand, CoverEvent};
use crate::ui::platform::PlatformSlot;
use crate::ui::state::AppState;

/// 封面加载线程：顺序按需下载/读取缩略图缓存，完成后回调 UI。
pub(crate) struct CoverWorker {
    sender: Option<Sender<CoverCommand>>,
    join: Option<JoinHandle<()>>,
}

impl CoverWorker {
    pub(crate) fn spawn_default(
        sender: Sender<CoverCommand>,
        receiver: Receiver<CoverCommand>,
        on_event: impl Fn(CoverEvent) + Send + 'static,
    ) -> Self {
        // 懒初始化：首次请求封面时才创建 Tokio runtime、HTTP 客户端与缓存目录。
        let mut loader: Option<Result<CoverLoader, String>> = None;
        Self::spawn_loader(sender, receiver, on_event, move |url| {
            let loader =
                loader.get_or_insert_with(|| CoverLoader::new().map_err(|e| e.to_string()));
            match loader {
                Ok(loader) => loader.load(url),
                Err(message) => Err(CoverError::Io(message.clone())),
            }
        })
    }

    #[cfg(test)]
    pub(crate) fn spawn_with(
        sender: Sender<CoverCommand>,
        receiver: Receiver<CoverCommand>,
        on_event: impl Fn(CoverEvent) + Send + 'static,
        loader: impl Fn(&str) -> Result<CoverImage, CoverError> + Send + 'static,
    ) -> Self {
        Self::spawn_loader(sender, receiver, on_event, loader)
    }

    fn spawn_loader(
        sender: Sender<CoverCommand>,
        receiver: Receiver<CoverCommand>,
        on_event: impl Fn(CoverEvent) + Send + 'static,
        mut loader: impl FnMut(&str) -> Result<CoverImage, CoverError> + Send + 'static,
    ) -> Self {
        let worker_sender = sender.clone();
        let join = thread::Builder::new()
            .name("bili-music-cover".to_string())
            .spawn(move || {
                while let Ok(command) = receiver.recv() {
                    match command {
                        CoverCommand::Request { url } => {
                            let event = match loader(&url) {
                                Ok(image) => CoverEvent::Ready {
                                    url,
                                    path: image.path,
                                    width: image.width,
                                    height: image.height,
                                    pixels: image.rgba,
                                },
                                Err(err) => {
                                    eprintln!("[bili-music] 加载封面失败: {err}");
                                    CoverEvent::Failed { url }
                                }
                            };
                            on_event(event);
                        }
                        CoverCommand::Shutdown => break,
                    }
                }
            })
            .ok();
        Self {
            sender: Some(worker_sender),
            join,
        }
    }
}

impl Drop for CoverWorker {
    fn drop(&mut self) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(CoverCommand::Shutdown);
        }
        self.sender = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// 创建封面线程并存入控制器槽位，返回请求发送端。
pub(crate) fn start_cover_worker(
    slot: &RefCell<Option<CoverWorker>>,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    platform: PlatformSlot,
) -> Option<Sender<CoverCommand>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = CoverWorker::spawn_default(sender.clone(), receiver, move |event| {
        dispatch_cover_event(event, Arc::clone(&state), ui.clone(), Arc::clone(&platform));
    });
    *slot.borrow_mut() = Some(worker);
    Some(sender)
}

struct CoverLoader {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    store: CoverStore,
}

impl CoverLoader {
    fn new() -> Result<Self, CoverError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| CoverError::Io(err.to_string()))?;
        let client = build_client()?;
        let store = CoverStore::open_default()?;
        Ok(Self {
            runtime,
            client,
            store,
        })
    }

    fn load(&self, url: &str) -> Result<CoverImage, CoverError> {
        self.runtime
            .block_on(fetch_cover(&self.client, &self.store, url))
    }
}
