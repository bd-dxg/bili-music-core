use std::time::{SystemTime, UNIX_EPOCH};

/// 限时测试包：环境变量 `BILI_TEST_BUILD_DAYS=<天数>` 在打包时写入到期时间；
/// 未设置时什么都不写，正式版不受影响。
fn embed_test_build() {
    println!("cargo:rerun-if-env-changed=BILI_TEST_BUILD_DAYS");
    let Ok(raw) = std::env::var("BILI_TEST_BUILD_DAYS") else {
        return;
    };
    let Ok(days) = raw.trim().parse::<u32>() else {
        return;
    };
    if days == 0 {
        return;
    }
    // 与 src/test_build.rs 保持一致：按 UTC+8 计算打包日与到期日零点。
    const SECS_PER_DAY: u64 = 86_400;
    const TZ_OFFSET_SECS: u64 = 8 * 3600;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let day = (now + TZ_OFFSET_SECS) / SECS_PER_DAY;
    let expires_at = (day + u64::from(days)) * SECS_PER_DAY - TZ_OFFSET_SECS;
    println!("cargo:rustc-env=BILI_TEST_BUILD_DAYS={days}");
    println!("cargo:rustc-env=BILI_TEST_BUILD_DAY={day}");
    println!("cargo:rustc-env=BILI_TEST_BUILD_EXPIRES_AT={expires_at}");
}

fn main() {
    embed_test_build();
    slint_build::compile("ui/main.slint").expect("Slint UI 编译失败");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Windows 资源（应用图标）：非 Windows 平台由 embed-resource 自动跳过，
    // 编译器可用但嵌入失败时直接报错，避免静默产出无图标的 exe。
    if let Err(err) = embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional()
    {
        panic!("嵌入 Windows 应用图标失败: {err}");
    }
}
