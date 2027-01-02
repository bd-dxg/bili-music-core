//! 限时测试包：打包时设置环境变量 `BILI_TEST_BUILD_DAYS=<天数>`，构建脚本把到期时间写进程序；
//! 正式版不设该变量，`info()` 返回 `None`，所有检查都不生效。

/// 测试包到期后「前往下载」打开的官网地址。
pub const DOWNLOAD_URL: &str = "https://music.bddxg.top/#bmc-download-title";

const SECS_PER_DAY: u64 = 86_400;
/// 按中国时区（UTC+8）计算打包日期与到期日。
const TZ_OFFSET_SECS: u64 = 8 * 3600;

/// 编译期写入的测试包信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestBuildInfo {
    /// 打包日期（UTC+8），如 `2026-12-21`。
    pub built_date: String,
    /// 有效期天数。
    pub days: u32,
    /// 到期时刻（Unix 秒，到期日 00:00 UTC+8）。
    pub expires_at: u64,
}

/// 当前程序的测试包信息；正式版为 `None`。
pub fn info() -> Option<TestBuildInfo> {
    let days = option_env!("BILI_TEST_BUILD_DAYS")?.parse::<u32>().ok()?;
    let built_day = option_env!("BILI_TEST_BUILD_DAY")?.parse::<u64>().ok()?;
    let expires_at = option_env!("BILI_TEST_BUILD_EXPIRES_AT")?.parse::<u64>().ok()?;
    if days == 0 {
        return None;
    }
    Some(TestBuildInfo {
        built_date: format_day(built_day),
        days,
        expires_at,
    })
}

/// 是否已到期：`now` 达到或超过到期时刻即视为到期。
pub fn is_expired(info: &TestBuildInfo, now_unix: u64) -> bool {
    now_unix >= info.expires_at
}

/// 当前时间（Unix 秒）。
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 到期日期（UTC+8），如 `2027-01-12`。
pub fn expires_date(info: &TestBuildInfo) -> String {
    format_day((info.expires_at + TZ_OFFSET_SECS) / SECS_PER_DAY)
}

/// 窗口标题：测试包追加「测试包」字样与到期日期，正式版保持原名。
pub fn window_title() -> String {
    window_title_for(info().as_ref())
}

fn window_title_for(info: Option<&TestBuildInfo>) -> String {
    match info {
        Some(info) => format!("bili-music-core 测试包（有效期至 {}）", expires_date(info)),
        None => "bili-music-core".to_string(),
    }
}

/// 由「UTC+8 天数」算出打包当天零点的时间戳与到期时刻，供构建脚本与测试复用。
pub fn day_bounds(now_unix: u64, days: u32) -> (u64, u64) {
    let day = (now_unix + TZ_OFFSET_SECS) / SECS_PER_DAY;
    let built_start = day * SECS_PER_DAY - TZ_OFFSET_SECS;
    let expires_at = (day + u64::from(days)) * SECS_PER_DAY - TZ_OFFSET_SECS;
    (built_start, expires_at)
}

/// 把「UTC+8 天数」格式化为 `YYYY-MM-DD`。
pub fn format_day(day: u64) -> String {
    let (year, month, day_of_month) = civil_from_days(day as i64);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// Howard Hinnant 的 civil_from_days 算法：天数（1970-01-01 起）→ (年, 月, 日)。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_bounds_uses_utc_plus_8_midnight() {
        // 2026-12-21 10:00 UTC = 18:00 UTC+8 → 打包日 2026-12-21，10 天后到期
        let now = 1_797_847_200; // 2026-12-21 10:00:00 UTC = 18:00 UTC+8
        let (built_start, expires_at) = day_bounds(now, 10);
        assert_eq!(
            format_day((built_start + TZ_OFFSET_SECS) / SECS_PER_DAY),
            "2026-12-21"
        );
        assert_eq!(
            format_day((expires_at + TZ_OFFSET_SECS) / SECS_PER_DAY),
            "2026-12-31"
        );
        // 到期日是打包日后第 10 天的零点（UTC+8），此刻距现在 9 天 6 小时。
        assert_eq!(expires_at - now, 799_200);
    }

    #[test]
    fn expiry_triggers_at_boundary() {
        let info = TestBuildInfo {
            built_date: "2026-12-21".to_string(),
            days: 10,
            expires_at: 1_000,
        };
        assert!(!is_expired(&info, 999));
        assert!(is_expired(&info, 1_000));
        assert!(is_expired(&info, 1_001));
    }

    #[test]
    fn expires_date_formats_utc_plus_8_day() {
        let info = TestBuildInfo {
            built_date: "2026-12-21".to_string(),
            days: 10,
            // 2026-12-31 00:00 UTC+8
            expires_at: 1_798_646_400,
        };
        assert_eq!(expires_date(&info), "2026-12-31");
    }

    #[test]
    fn window_title_marks_test_build_with_expiry() {
        let info = TestBuildInfo {
            built_date: "2026-12-21".to_string(),
            days: 10,
            expires_at: 1_798_646_400,
        };
        assert_eq!(
            window_title_for(Some(&info)),
            "bili-music-core 测试包（有效期至 2026-12-31）"
        );
        assert_eq!(window_title_for(None), "bili-music-core");
    }

    #[test]
    fn format_day_matches_calendar() {
        assert_eq!(format_day(0), "1970-01-01");
        assert_eq!(format_day(20_454), "2026-01-01");
        assert_eq!(format_day(20_720), "2026-09-24");
    }
}
