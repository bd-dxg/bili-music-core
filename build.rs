fn main() {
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
