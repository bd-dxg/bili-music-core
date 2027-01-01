//! 自动更新核心：清单、版本比较、镜像候选与签名校验。
//!
//! 协议对齐 arsnip 的自动更新方案，独立实现；不包含下载与替换逻辑（后续阶段）。

mod check;
mod download;
mod endpoints;
mod install;
mod manifest;
mod mode;
mod restart;
mod staged;
mod version;

pub use check::{UpdateCheck, check_for_update};
pub use download::download_update;
pub use endpoints::{LATEST_MANIFEST, MIRRORS, candidates};
pub use manifest::{
    Manifest, PAYLOAD_TAG, UPDATE_PUBKEY_HEX, UpdateError, decode_hex, encode_hex,
    is_sha256_hex, payload_text,
};
pub use mode::UpdateMode;
pub use restart::{request_restart, take_restart_requested};
pub use staged::{
    FAILED_FILE, LaunchPlan, PENDING_FILE, Staged, cleanup_replacer_scripts, clear_failed,
    clear_staged, failed_for, file_sha256, launch_if_ready, mark_failed, read_staged, stage_update,
    staged_exe_path, take_verified_staged, update_dir, verify_staged, write_staged,
};
pub use version::{Version, current};

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod staged_tests;
#[cfg(test)]
mod update_tests;
