use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::{self, JoinHandle};

use bili_music_core::bilibili::{BilibiliClient, VideoCard, VideoInput, parse_video_input};

use crate::ui::error::bilibili_error;
use crate::ui::model::{SearchCommand, SearchEvent, UiError};

/// 搜索数据源抽象：真实实现走 B 站客户端，测试可注入假数据源。
pub(crate) trait SearchSource: Send {
    fn search(&self, input: &str) -> Result<Vec<VideoCard>, UiError>;
}

/// 独立搜索线程：持有 Tokio 运行时与 B 站客户端，避免网络搜索阻塞 UI 或数据库 worker。
pub(crate) struct SearchWorker {
    sender: Option<Sender<SearchCommand>>,
    join: Option<JoinHandle<()>>,
}

impl SearchWorker {
    pub(crate) fn spawn_default(
        sender: Sender<SearchCommand>,
        receiver: Receiver<SearchCommand>,
        on_event: impl Fn(SearchEvent) + Send + 'static,
    ) -> Self {
        Self::spawn_source(
            Box::new(BilibiliSearchSource::create),
            sender,
            receiver,
            Box::new(on_event),
        )
    }

    #[cfg(test)]
    pub(crate) fn spawn_with(
        source: Box<dyn SearchSource>,
        sender: Sender<SearchCommand>,
        receiver: Receiver<SearchCommand>,
        on_event: impl Fn(SearchEvent) + Send + 'static,
    ) -> Self {
        Self::spawn_source(
            Box::new(move || Ok(source)),
            sender,
            receiver,
            Box::new(on_event),
        )
    }

    fn spawn_source(
        factory: Box<dyn FnOnce() -> Result<Box<dyn SearchSource>, UiError> + Send>,
        sender: Sender<SearchCommand>,
        receiver: Receiver<SearchCommand>,
        on_event: Box<dyn Fn(SearchEvent) + Send + 'static>,
    ) -> Self {
        let worker_sender = sender.clone();
        let join = thread::Builder::new()
            .name("bili-music-search".to_string())
            .spawn(move || {
                // 懒初始化：首次搜索时才创建 Tokio runtime 与 B 站 HTTP 客户端。
                let mut factory = Some(factory);
                let mut source: Option<Result<Box<dyn SearchSource>, UiError>> = None;
                while let Ok(command) = receiver.recv() {
                    match command {
                        SearchCommand::Search { token, input } => {
                            let source = source.get_or_insert_with(|| {
                                factory.take().map(|create| create()).unwrap_or_else(|| {
                                    Err(UiError {
                                        message: "搜索服务不可用，请重启应用".to_string(),
                                    })
                                })
                            });
                            let result = match source {
                                Ok(source) => source.search(&input),
                                Err(err) => Err(err.clone()),
                            };
                            on_event(SearchEvent::Results { token, result });
                        }
                        SearchCommand::Shutdown => break,
                    }
                }
            })
            .ok();
        Self {
            sender: Some(worker_sender),
            join,
        }
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.join.is_some()
    }
}

impl Drop for SearchWorker {
    fn drop(&mut self) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(SearchCommand::Shutdown);
        }
        self.sender = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

struct BilibiliSearchSource {
    runtime: tokio::runtime::Runtime,
    client: Arc<BilibiliClient>,
}

impl BilibiliSearchSource {
    fn create() -> Result<Box<dyn SearchSource>, UiError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| UiError {
                message: "无法启动搜索服务，请重启应用".to_string(),
            })?;
        let client =
            BilibiliClient::new(None).map_err(|err| bilibili_error(err, "初始化 B 站搜索"))?;
        Ok(Box::new(Self {
            runtime,
            client: Arc::new(client),
        }))
    }
}

impl SearchSource for BilibiliSearchSource {
    fn search(&self, input: &str) -> Result<Vec<VideoCard>, UiError> {
        let result = match parse_video_input(input) {
            VideoInput::Keyword(keyword) => self
                .runtime
                .block_on(self.client.search_video_cards(&keyword)),
            // 裸 BV 号：多 P 视频展开成多首供用户勾选。
            VideoInput::Bvid(bvid) => self.runtime.block_on(self.client.video_cards(&bvid)),
            // 带 p= 的链接：直接定位到该分 P，只返回这一首。
            VideoInput::BvidPage { bvid, page } => self
                .runtime
                .block_on(self.client.video_card_at(&bvid, Some(page)))
                .map(|card| vec![card]),
            VideoInput::ShortLink(link) => self.runtime.block_on(async {
                let bvid = self.client.resolve_short_bvid(&link).await?;
                self.client.video_cards(&bvid).await
            }),
            VideoInput::Invalid(message) => return Err(UiError { message }),
        };
        result.map_err(|err| bilibili_error(err, "搜索歌曲"))
    }
}
