# Phase 0 技术验证报告

日期：2026-12-28
分支：`feat/phase0-tech-verification`（未提交，等待用户运行确认）

## 1. 验证结论

Rust + Slint + CPAL + tray-icon 在 Windows 11 x64 上技术组合可行：

- 无需 WebView2 / Chromium / Node.js，`cargo tree` 中无 tauri、webview2、cef、electron 等依赖。
- Slint 原生窗口可正常创建、隐藏、恢复，UI 状态在隐藏/恢复后保持。
- tray-icon 托盘图标与菜单工作正常，菜单项可触发显示主窗口和退出。
- CPAL 通过 WASAPI 输出本地 WAV 测试音频；点击关闭按钮（X）隐藏窗口后音频继续输出。
- 使用 Slint `renderer-software` 后，应用私有内存约 7MB，Working Set 约 28~29MB；空闲与播放 CPU 接近 0%。

## 2. 开发环境

| 项 | 值 |
| --- | --- |
| 操作系统 | Windows 11 专业版 10.0.26200 x64 |
| Rust | rustc 1.101.0 / cargo 1.101.0 |
| 工具链 | stable-x86_64-pc-windows-msvc（默认） |
| Shell | pwsh 7.6.11 |
| 音频设备 | WASAPI 默认输出，48000 Hz / 2 声道 / F32 |

说明：本机只有 Windows 11，Windows 10 未做实机验证；Slint 官方 Windows 平台文档列出的测试范围为 Windows 10 x64、Windows 11 x64/aarch64。

## 3. 依赖与技术选型

直接依赖（Cargo.toml）：

| 依赖 | 版本 | 用途 | MSRV |
| --- | --- | --- | --- |
| slint | 1.19.1 | 原生 GUI | 1.95 |
| cpal | 0.18.2 | 音频输出 | 1.85 |
| tray-icon | 0.29.0 | 系统托盘与菜单 | 1.92 |
| hound | 3.5.1 | Phase 0 解码 WAV 测试音频 | - |
| slint-build | 1.19.1（build） | 编译 `.slint` | - |

Slint 特性配置（最终）：

```toml
slint = { version = "1.19.1", default-features = false, features = [
  "compat-1-2", "std", "backend-winit", "renderer-software", "accessibility"
] }
```

说明：

- 默认特性会包含 `renderer-femtovg`（OpenGL）与 `system-tray`，不适合本项目：前者内存开销大，后者是 Slint 自带托盘元素，本项目按 PRD 使用 `tray-icon` crate。
- 保留 `accessibility` 以便 Windows UI Automation（cua-driver 等 GUI 验证）能读取控件；关闭它可再省约 0.7MB 私有内存，但会失去可访问性树。
- 主要传递依赖：winit 0.30.13、softbuffer 0.4.8、accesskit_winit 0.34.3、muda 0.22.3、windows-sys 0.61.2。

## 4. 项目结构（Phase 0 最小实现）

```
bili-music-core/
├── Cargo.toml / Cargo.lock
├── build.rs                 # slint_build 编译 ui/main.slint
├── ui/main.slint            # 最小 Slint 窗口
├── src/
│   ├── main.rs              # 应用装配、窗口回调、事件循环
│   ├── audio.rs             # CPAL 音频引擎（不依赖 UI）
│   └── tray.rs              # tray-icon 托盘与菜单事件
├── assets/test-tone.wav     # 6 秒 440Hz 测试音频（44.1kHz/16-bit/立体声）
└── scripts/
    ├── gen-test-wav.ps1     # 生成测试音频
    ├── audio-peak.ps1 / AudioPeak.cs  # 查询进程音频会话峰值
    └── measure.ps1          # 内存/CPU 快照
```

关键设计：

- `AudioEngine` 独立于 UI，持有 CPAL Stream、播放状态与游标；窗口隐藏只调用 `ui.window().hide()`，不重建引擎。
- 事件循环使用 `slint::run_event_loop_until_quit()`，避免窗口隐藏后事件循环自动退出。
- 托盘事件通过 `slint::invoke_from_event_loop` 唤醒主线程，事件驱动，无轮询。
- 测试音频在加载时离线重采样到设备默认采样率（线性插值），音频回调内只做无锁原子操作。

## 5. 编译结果

- `cargo check`：通过，无警告。
- `cargo build --release`：通过（首次全量约 2m18s，修改 Slint 特性后 49s）。
- 最终可执行文件：`target/release/bili-music-core.exe`，11,634,176 字节（11.10 MB）。
- 运行时依赖 DLL：Windows 系统 DLL（KERNEL32/USER32/GDI32/dwrite/combase/mmdevapi/shell32 等）以及 `VCRUNTIME140.dll`；无 WebView2、Chromium、Node 相关组件。
  - 未做静态 CRT 链接；若目标机器缺少 VC++ 运行库，后续可评估 `+crt-static`。

## 6. 功能测试结果

测试方法：cua-driver + UIA 操作真实窗口，PowerShell 脚本读取进程指标和 Windows 音频会话峰值（IAudioMeterInformation）。

| 测试项 | 结果 | 证据 |
| --- | --- | --- |
| 启动原生窗口 | 通过 | 窗口 462×372，标题 `BiliMusic Native - Phase 0`，按钮可见可操作 |
| 系统托盘图标 | 通过 | 托盘出现 `BiliMusic Native - Phase 0` 图标 |
| 托盘菜单 | 通过 | 菜单项：显示主窗口 / 播放\暂停 / 分隔符 / 退出 |
| 播放本地测试音频 | 通过 | 音频会话峰值 0.075（对应测试音频幅度 0.25×0.3），UI 状态变为“正在播放” |
| 点击窗口关闭按钮（X） | 通过 | 窗口隐藏，进程存活，音频峰值持续 0.075 |
| 窗口“隐藏到托盘”按钮 | 通过 | 窗口隐藏，进程存活，音频峰值持续 0.075 |
| 隐藏后继续播放 | 通过 | 隐藏状态下连续采样峰值均为 0.075 |
| 托盘恢复窗口 | 通过 | 托盘左键点击/菜单“显示主窗口”均恢复窗口，UI 仍显示正在播放 |
| 托盘“退出” | 通过 | 进程正常退出，日志输出“已退出，音频设备已释放” |
| 无错误日志 | 通过 | stdout/stderr 无音频流错误 |

## 7. 内存与 CPU 测量

测量所有进程均为单个 `bili-music-core.exe` 主进程。Private Bytes / Commit Size 来自 `GetProcessMemoryInfo`，Working Set 包含系统共享 DLL 页面。CPU 为 `Get-Counter '\Process(bili-music-core)\% Processor Time'` 多秒采样均值（单进程占单核百分比为 Counter 值，不除以核数）。

最终配置（Slint software renderer）：

| 场景 | Working Set | Private Bytes | Commit Size | 线程数 | CPU 平均 |
| --- | --- | --- | --- | --- | --- |
| 启动后空闲（窗口打开） | 27.63 MB | 6.83 MB | 6.83 MB | 13 | 0.00% |
| 播放本地音频（窗口打开） | 29.16 MB | 6.92 MB | 6.92 MB | 14 | 0.00% |
| 播放本地音频（窗口隐藏） | 29.07 MB | 6.76 MB | 6.76 MB | 9~10 | 约 0.27% |

对比默认 Slint 特性（winit + femtovg OpenGL 渲染器）：

| 场景 | Working Set | Private Bytes | Commit Size | 线程数 | CPU 平均 |
| --- | --- | --- | --- | --- | --- |
| 空闲（窗口打开） | 87.83 MB | 44.65 MB | 44.65 MB | 16 | 接近 0% |
| 播放（窗口打开） | 86.92 MB | 43.57 MB | 43.57 MB | 16 | 0.00% |
| 播放（窗口隐藏） | 86.70 MB | 43.27 MB | 43.27 MB | 11 | 约 0.48% |

观察：隐藏窗口后渲染线程退出（16→9~10 线程），内存稳中有降；隐藏播放持续观测约 2 分钟内 Private Bytes 7.05→6.92MB、Working Set 29.75→29.71MB，无增长趋势。

与 PRD 目标对照：

- 私有内存 7MB 左右，低于 20MB 目标；含共享页的 Working Set 约 28MB，未达到“Working Set 20MB”的直观指标（主要来自系统共享 DLL/字体渲染页）。
- 空闲 CPU 0%；后台播放 CPU 约 0.3%~1.2%（不同采样窗口有波动），远低于 1 核占满，但默认 CPAL 缓冲下仍有唤醒开销，Phase 1 可在不牺牲稳定性的前提下评估更大缓冲。
- 未验证 8 小时长时间播放（Phase 1 验收项）。

## 8. 遇到的问题与处理

1. **窗口隐藏后进程退出**：`slint::run_event_loop()` 在最后一个窗口隐藏后返回。改用 `slint::run_event_loop_until_quit()` 后解决。
2. **默认 Slint 渲染器内存偏高**：默认特性包含 femtovg（OpenGL），私有内存 44MB、Working Set 88MB。改用 `default-features = false` + `backend-winit` + `renderer-software` 后私有内存降到 7MB，Working Set 降到 28MB 左右，且运行稳定。
3. **UI 布局裁剪按钮**：初版字体过大导致软件渲染下按钮被窗口底部裁剪。调整窗口高度和字号后按钮完整可见。
4. **tray-icon 0.29 API 差异**：`MenuEvent::set_event_handler` 接收 `Option<Arc<F>>`，`TrayIconEvent::set_event_handler` 接收 `Option<F>`；`MenuId` 不能直接移入闭包，需先在闭包外映射为枚举再异步派发。
5. **测试设备与测试音频采样率不同**：WASAPI 默认 48kHz F32，测试 WAV 为 44.1kHz 16-bit；Phase 0 用离线线性重采样验证，Phase 1 正式解码需接入 symphonia 与流式重采样。
6. **任务栏托盘自动化**：任务栏竖排时，对常驻托盘图标发送模拟右键在部分情况下不弹菜单；改用键盘（Shift+F10）与 UIA Invoke 验证了菜单结构与菜单项回调。这是测试自动化限制，不是应用问题。

## 9. 后续建议（Phase 1 前）

1. 保持 `renderer-software` 作为默认渲染器，保留 `accessibility` 便于验证；如后续确认不需要 UIA，可关闭以节省约 0.7MB 私有内存。
2. Phase 1 引入 symphonia 时应使用流式解码 + 有界 PCM 缓冲，不要把整首歌读入内存（Phase 0 仅验证设备输出链路，测试音频整文件加载）。
3. 评估 CPAL 缓冲大小与线程唤醒策略，目标是在保持播放不中断的前提下进一步降低后台 CPU。
4. 在 Windows 10 实机补充一次兼容性验证。
5. 如需脱离 VC++ 运行库分发，后续评估 MSVC 静态 CRT 与 release 体积优化。
6. 进入 Phase 1 前先固定 Phase 0 基线提交。
