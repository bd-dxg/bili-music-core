# Phase 5C 全局快捷键验证记录

## 范围（用户确认）

- 仅做全局快捷键，不做软件内快捷键，不做歌词。
- 支持操作：播放/暂停、上一首、下一首、显示/隐藏主窗口；不含退出热键。
- 默认固定组合：`Ctrl+Alt+P` 播放/暂停、`Ctrl+Alt+←` 上一首、`Ctrl+Alt+→` 下一首、`Ctrl+Alt+H` 显示/隐藏主窗口。
- 用户反馈 `Ctrl+Alt+空格` 与其他软件冲突后，默认播放/暂停改为 `Ctrl+Alt+P`。
- 暂不支持用户自定义热键；用户已明确后续准备在 UI 上提供自定义支持。
- 热键被占用或注册失败仅记录日志并降级运行，不影响其他热键与程序功能。

## 实现摘要

| 文件 | 改动 |
| --- | --- |
| `Cargo.toml` | `windows` crate 新增 `Win32_UI_Input_KeyboardAndMouse` feature |
| `src/platform/types.rs` | 新增 `GlobalHotKey`（PlayPause/Previous/Next/ToggleWindow）与 `PlatformEvent::GlobalHotKey` |
| `src/platform/mod.rs` | 导出 `GlobalHotKey` |
| `src/platform/window.rs` | 默认热键表、`RegisterHotKey` 注册、`UnregisterHotKey` 注销（仅注销实际注册成功项）、`WM_HOTKEY` 处理与 id→事件映射；测试覆盖默认组合、id 映射与唯一性 |
| `src/platform/win.rs` | 平台线程创建隐藏窗口后注册热键，退出销毁窗口前注销 |
| `src/ui/platform.rs` | `AppState::handle_platform_event` 将热键映射到既有 `toggle_play_command` / `play_prev_command` / `play_next_command`；UI 线程分发 `ToggleWindow` |
| `src/tray.rs` | 新增 `toggle_main_window`：可见且未最小化时隐藏，否则恢复并显示（复用托盘 `show_main_window`） |
| `src/ui/platform_media_tests.rs` | 新增热键播放命令映射与空状态边界 2 项测试 |

## 自动化验证

- `cargo test`：172 passed / 9 ignored（本次新增 5 项测试）。
- `cargo clippy --all-targets -- -D warnings`：通过。
- `cargo build --release`：通过，产物 `target/release/bili-music-core.exe` 为 22,064,128 字节。
- 改动文件已用 `rustfmt --edition 2024` 格式化。

## 运行验证

使用临时 `LOCALAPPDATA`/`APPDATA` 与 release 构建（不触碰真实用户数据库），通过 cua-driver 操作真实窗口：

- 第一实例启动后 stderr 无热键注册失败日志。
- 桌面范围发送 `Ctrl+Alt+H`：主窗口隐藏（不在窗口列表 on-screen 中）；再次发送恢复显示，验证全局热键注册、`WM_HOTKEY` 分发与窗口显隐链路。
- 同时启动第二实例：4 个热键均返回 `热键已注册 (0x80070581)`，逐个记录日志并跳过，第二实例正常显示与运行，验证冲突降级。
- 改为 `Ctrl+Alt+P` 后重新构建 release，临时实例启动无热键注册失败日志。
- 用户实机确认：全局快捷键可用（`Ctrl+Alt+P` 播放/暂停、`Ctrl+Alt+←/→` 切歌、`Ctrl+Alt+H` 窗口显隐）。
- 验证结束后仅停止自建 PID，临时目录已清理。

## 代码审查（code-review-expert）

- 修复：注销热键只处理实际注册成功的 id，避免冲突降级时退出阶段出现无意义失败日志。
- 修复：更新 `create_window` 注释覆盖全局热键/电源/主题消息。
- 补充：新增默认热键组合断言测试，锁定 Ctrl+Alt+NOREPEAT 修饰键与四个默认键位。

## 已知限制

- 默认热键固定，暂不支持自定义；后续准备在 UI 提供自定义支持。
- 热键被占用时只写 stderr 日志，UI 暂无冲突提示。
- 非 Windows 平台使用 `src/platform/mod.rs` 空实现，不注册全局热键。
