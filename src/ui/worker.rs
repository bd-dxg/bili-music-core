#[cfg(test)]
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::{self, JoinHandle};

use bili_music_core::music::MusicService;

use crate::ui::error::open_error;
use crate::ui::model::{WorkerCommand, WorkerEvent};
use crate::ui::service::{execute, initial_event};

/// 单线程后台 Service：独占 MusicService，串行执行数据库读写。
pub(crate) struct LibraryWorker {
    sender: Option<Sender<WorkerCommand>>,
    join: Option<JoinHandle<()>>,
}

impl LibraryWorker {
    pub(crate) fn spawn_default(
        sender: Sender<WorkerCommand>,
        receiver: Receiver<WorkerCommand>,
        on_event: impl Fn(WorkerEvent) + Send + 'static,
    ) -> Self {
        Self::spawn_source(
            BackendSource::Default,
            sender,
            receiver,
            Box::new(on_event),
            true,
        )
    }

    #[cfg(test)]
    pub(crate) fn spawn_path(
        path: PathBuf,
        sender: Sender<WorkerCommand>,
        receiver: Receiver<WorkerCommand>,
        on_event: impl Fn(WorkerEvent) + Send + 'static,
    ) -> Self {
        Self::spawn_source(
            BackendSource::Path(path),
            sender,
            receiver,
            Box::new(on_event),
            true,
        )
    }

    #[cfg(test)]
    pub(crate) fn spawn_service(
        service: MusicService,
        sender: Sender<WorkerCommand>,
        receiver: Receiver<WorkerCommand>,
        on_event: impl Fn(WorkerEvent) + Send + 'static,
    ) -> Self {
        Self::spawn_source(
            BackendSource::Service(service),
            sender,
            receiver,
            Box::new(on_event),
            false,
        )
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.join.is_some()
    }

    fn spawn_source(
        source: BackendSource,
        sender: Sender<WorkerCommand>,
        receiver: Receiver<WorkerCommand>,
        on_event: Box<dyn Fn(WorkerEvent) + Send + 'static>,
        bootstrap: bool,
    ) -> Self {
        let worker_sender = sender.clone();
        let join = thread::Builder::new()
            .name("bili-music-library".to_string())
            .spawn(move || run_worker(source, receiver, on_event, bootstrap))
            .ok();
        Self {
            sender: Some(worker_sender),
            join,
        }
    }
}

impl Drop for LibraryWorker {
    fn drop(&mut self) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(WorkerCommand::Shutdown);
        }
        self.sender = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

enum BackendSource {
    Default,
    #[cfg(test)]
    Path(PathBuf),
    #[cfg(test)]
    Service(MusicService),
}

fn run_worker(
    source: BackendSource,
    receiver: Receiver<WorkerCommand>,
    on_event: Box<dyn Fn(WorkerEvent) + Send + 'static>,
    bootstrap: bool,
) {
    let service = match open_service(source) {
        Ok(service) => service,
        Err(err) => {
            on_event(WorkerEvent::Fatal(err));
            return;
        }
    };

    if bootstrap {
        let event = initial_event(&service);
        if let WorkerEvent::Initialized(Err(err)) = &event {
            on_event(WorkerEvent::Fatal(err.clone()));
            return;
        }
        on_event(event);
    }

    while let Ok(command) = receiver.recv() {
        if matches!(command, WorkerCommand::Shutdown) {
            break;
        }
        let event = execute(&service, command);
        on_event(event);
    }
}

fn open_service(source: BackendSource) -> Result<MusicService, crate::ui::model::UiError> {
    let result = match source {
        BackendSource::Default => MusicService::open_default(),
        #[cfg(test)]
        BackendSource::Path(path) => MusicService::open(path),
        #[cfg(test)]
        BackendSource::Service(service) => return Ok(service),
    };
    result.map_err(open_error)
}
