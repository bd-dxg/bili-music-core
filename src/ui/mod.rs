mod actions;
mod bindings;
mod bulk;
mod bulk_bindings;
mod cache;
mod controller;
mod cover;
mod cover_worker;
mod dialog_bindings;
mod dialogs;
mod dispatch;
mod error;
mod events;
mod model;
mod platform;
mod play_mode;
mod playback_state;
mod playlist_events;
mod playlist_order;
mod queue_actions;
mod render;
mod render_apply;
mod render_models;
mod render_text;
mod search_dialog;
mod search_dialog_events;
mod search_worker;
mod service;
mod test_build_dialogs;
mod service_add;
mod service_backup;
mod service_history;
mod service_order;
mod service_playlist;
mod service_query;
mod song_events;
mod state;
mod update;
mod update_worker;
mod video_link;
mod worker;

pub use controller::UiController;

#[cfg(test)]
mod backup_tests;
#[cfg(test)]
mod bulk_tests;
#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod cover_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod favorite_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod persistence_tests;
#[cfg(test)]
mod platform_media_tests;
#[cfg(test)]
mod platform_tests;
#[cfg(test)]
mod playback_tests;
#[cfg(test)]
mod playlist_order_tests;
#[cfg(test)]
mod playlist_song_tests;
#[cfg(test)]
mod playlist_tests;
#[cfg(test)]
mod queue_edit_tests;
#[cfg(test)]
mod search_add_tests;
#[cfg(test)]
mod search_preview_tests;
#[cfg(test)]
mod search_collection_tests;
#[cfg(test)]
mod search_request_tests;
#[cfg(test)]
mod search_worker_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod settings_tests;
mod settings;
mod settings_bindings;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod test_build_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod update_ui_tests;
#[cfg(test)]
mod video_link_tests;
