//! DASH 音轨选择：只挑 Symphonia 能解的 AAC-LC（mp4a.40.2），按码率取最高。

use crate::audio_core::source::ResolvedAudio;
use crate::bilibili::constants::{USER_AGENT, WEB_ORIGIN, WEB_ORIGIN_BARE};
use crate::bilibili::error::BilibiliError;
use crate::bilibili::models::DashAudio;
use std::collections::HashSet;

fn valid_https_url(raw: &str) -> bool {
    reqwest::Url::parse(raw).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// 从 playurl 的 dash.audio 中选择 Symphonia 可解码的 AAC-LC（mp4a.40.2）音轨；
/// 跳过 HE-AAC（mp4a.40.5，Symphonia 0.6 不支持）。
pub fn select_aac_lc(audio: &[DashAudio]) -> Result<ResolvedAudio, BilibiliError> {
    let mut codecs_seen: Vec<String> = Vec::new();
    let mut candidates: Vec<&DashAudio> = Vec::new();
    for track in audio {
        if !codecs_seen.iter().any(|c| c == &track.codecs) {
            codecs_seen.push(track.codecs.clone());
        }
        if track.codecs.eq_ignore_ascii_case("mp4a.40.2")
            && !track.main_url().is_empty()
            && valid_https_url(track.main_url())
        {
            candidates.push(track);
        }
    }
    let Some(best) = candidates.into_iter().max_by_key(|track| track.bandwidth) else {
        let detail = if codecs_seen.is_empty() {
            "音轨列表为空".to_string()
        } else {
            format!("仅包含不受支持的编码: {}", codecs_seen.join(", "))
        };
        return Err(BilibiliError::NoSupportedAudio(detail));
    };

    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for raw in std::iter::once(best.main_url()).chain(best.backups().iter().map(String::as_str)) {
        if valid_https_url(raw) && seen.insert(raw.to_string()) {
            urls.push(raw.to_string());
        }
    }
    if urls.is_empty() {
        return Err(BilibiliError::NoSupportedAudio(
            "音轨地址无效或不是 HTTPS".to_string(),
        ));
    }
    Ok(ResolvedAudio {
        urls,
        headers: vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Referer".into(), WEB_ORIGIN.into()),
            ("Origin".into(), WEB_ORIGIN_BARE.into()),
        ],
        ..ResolvedAudio::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio_json(id: u32, codecs: &str, bw: u64, base: &str, backups: &[&str]) -> DashAudio {
        DashAudio {
            id,
            codecs: codecs.into(),
            mime_type: "audio/mp4".into(),
            mime_type_snake: String::new(),
            bandwidth: bw,
            base_url: base.into(),
            base_url_snake: String::new(),
            backup_url: backups.iter().map(|s| s.to_string()).collect(),
            backup_url_snake: Vec::new(),
        }
    }

    #[test]
    fn selects_highest_bandwidth_aac_lc_and_skips_he_aac() {
        let tracks = vec![
            audio_json(30216, "mp4a.40.5", 43_962, "https://a.example/64.m4s", &[]),
            audio_json(
                30232,
                "mp4a.40.2",
                102_931,
                "https://b.example/132.m4s",
                &[],
            ),
            audio_json(
                30280,
                "mp4a.40.2",
                203_786,
                "https://c.example/192.m4s?sig=1",
                &[
                    "https://d.example/192.m4s?sig=2",
                    "https://c.example/192.m4s?sig=1",
                ],
            ),
        ];
        let resolved = select_aac_lc(&tracks).unwrap();
        assert_eq!(
            resolved.urls,
            vec![
                "https://c.example/192.m4s?sig=1".to_string(),
                "https://d.example/192.m4s?sig=2".to_string()
            ]
        );
        assert!(
            resolved
                .headers
                .iter()
                .any(|(k, v)| k == "Referer" && v.contains("bilibili"))
        );
    }

    #[test]
    fn rejects_only_he_aac_or_unsafe_urls() {
        let he = vec![audio_json(
            30216,
            "mp4a.40.5",
            43_962,
            "https://a.example/64.m4s",
            &[],
        )];
        assert!(matches!(
            select_aac_lc(&he),
            Err(BilibiliError::NoSupportedAudio(_))
        ));
        let http = vec![audio_json(
            30280,
            "mp4a.40.2",
            203_786,
            "http://c.example/a.m4s",
            &[],
        )];
        assert!(matches!(
            select_aac_lc(&http),
            Err(BilibiliError::NoSupportedAudio(_))
        ));
        let cred = vec![audio_json(
            30280,
            "mp4a.40.2",
            203_786,
            "https://user:pass@c.example/a.m4s",
            &[],
        )];
        assert!(matches!(
            select_aac_lc(&cred),
            Err(BilibiliError::NoSupportedAudio(_))
        ));
    }
}
