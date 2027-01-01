use std::sync::mpsc;
use std::time::Duration;

use bili_music_core::bilibili::VideoCard;

use crate::ui::model::{SearchCommand, SearchEvent, UiError};
use crate::ui::search_worker::{SearchSource, SearchWorker};

struct FakeSource;

impl SearchSource for FakeSource {
    fn search(&self, input: &str) -> Result<Vec<VideoCard>, UiError> {
        if input == "失败" {
            return Err(UiError {
                message: "网络连接失败，请检查网络后重试".to_string(),
            });
        }
        Ok(vec![VideoCard {
            bvid: "BV1GJ411x7h7".to_string(),
            cid: 137649199,
            title: input.to_string(),
            artist: "UP主".to_string(),
            cover: String::new(),
            duration: 213,
            views: 0,
            page_count: 1,
            page_number: None,
        }])
    }
}

#[test]
fn worker_returns_results_and_errors_with_token() {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let worker = SearchWorker::spawn_with(
        Box::new(FakeSource),
        command_tx.clone(),
        command_rx,
        move |event| {
            let _ = event_tx.send(event);
        },
    );
    assert!(worker.is_alive());

    command_tx
        .send(SearchCommand::Search {
            token: 7,
            input: "夜航星".to_string(),
        })
        .unwrap();
    let event = event_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    match event {
        SearchEvent::Results { token, result } => {
            assert_eq!(token, 7);
            let cards = result.unwrap();
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].title, "夜航星");
        }
    }

    command_tx
        .send(SearchCommand::Search {
            token: 8,
            input: "失败".to_string(),
        })
        .unwrap();
    let event = event_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    match event {
        SearchEvent::Results { token, result } => {
            assert_eq!(token, 8);
            assert_eq!(
                result.unwrap_err().message,
                "网络连接失败，请检查网络后重试"
            );
        }
    }

    drop(command_tx);
    drop(worker);
    assert!(event_rx.recv_timeout(Duration::from_secs(1)).is_err());
}
