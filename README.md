# SnapPaste

纯 Rust + [GPUI 0.3](https://www.gpui.rs/)（Direct3D 11 原生 GPU 渲染，**零 WebView**）构建的 Windows 极速轻量桌面剪贴板管理工具。

![SnapPaste UI Preview](./docs/preview.png)

## 项目由来与致谢

本项目在界面风格与交互设计上的灵感来自于优秀的开源剪贴板项目 **[EcoPaste](https://github.com/EcoPasteHub/EcoPaste)**，非常感谢 EcoPaste 原作者及开源社区的出色设计与分享！

之所以会从零构建 SnapPaste，主要有两个原因：
1. **怀念 0.5.0 经典界面**：EcoPaste 后续新版本改用 Go 重构后，整体 UI 发生了较大变化，但我个人依然非常喜欢 **EcoPaste 0.5.0** 版本清爽、克制、顺手的界面布局。
2. **告别 WebView 内存占用**：我不太喜欢依赖 WebView / 浏览器内核的桌面工具，常驻内存偏高、进程开销大。

因此我基于 **纯 Rust + GPUI（零 WebView）** 复刻并重做了我心目中理想的剪贴板工具：既保留了 EcoPaste 0.5.0 的经典交互体验，又实现了原生 GPU 渲染、极低后台内存占用，并内置了对本地 `EcoPaste.db` 的只读一键迁移功能，方便老用户平滑过渡。

## 特性

- **零 WebView，极速低占用**：原生 Direct3D 11 GPU 渲染 + 200px 轻量缩略图 + 有界 LRU 图片纹理缓存 + SQLite 摘要分页加载 + 隐藏窗口自动回收缓存与闲置内存，后台常驻轻量低占用，同时静默启动延时预热保证 `Alt + C` 毫秒级瞬开。
- **全格式剪贴板监听**：双引擎监听（`clipboard-rs` 事件驱动 + `GetClipboardSequenceNumber` 兜底），支持纯文本、链接、邮箱、颜色（带色块预览）、HTML、图片与文件/文件夹（含原生 Shell 图标）。
- **完整交互与流畅动效**：内置物理弹簧与缓动动画、置顶、分组筛选、实时搜索、备注编辑、收藏保护、右键菜单、自定义卡片操作按钮、自动排序、自动粘贴、全局热键实时热更新与冲突检测。
- **亮色 / 暗色 / 跟随系统主题**，支持中英文切换。
- **数据备份与 EcoPaste 一键迁移**：支持 ZIP 备份导入/导出，内置首次启动引导与「数据备份」页常驻的 **EcoPaste 只读迁移引擎**（无损迁移历史记录、图片、备注、收藏与偏好设置，幂等去重，不修改原数据）。

## 默认快捷键

- `Alt + C`：呼出 / 隐藏剪贴板主窗口
- `Alt + X`：打开偏好设置窗口
- 主窗口内：`Ctrl + F` 搜索 · `Ctrl + D` 收藏 · `↑ / ↓` 切换 · `Enter` 粘贴 · `Shift + Enter` 纯文本粘贴 · `Space` 预览图片 · `Delete` 删除 · `Esc` 隐藏

## 构建环境要求（Windows）

1. **Rust 工具链**：Rust 1.97+（Edition 2024，推荐最新 stable）
2. **MSVC 工具链**：Visual Studio 2022（勾选「使用 C++ 的桌面开发」/ MSVC v143）
3. **Windows 11 SDK**：用于提供 `fxc.exe` 着色器编译器与 `rc.exe`

## 本地编译与测试

在 PowerShell 中执行：

```powershell
# 指定 Windows SDK 中的 fxc.exe 路径（按本机 SDK 版本调整）
$env:GPUI_FXC_PATH = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe"

# 运行单元测试
cargo test

# 编译 Release 可执行文件（产物位于 target\release\SnapPaste.exe）
cargo build --release
```

> `build.rs` 会在编译期间自动生成应用图标（`assets/app.ico`、`assets/logo_256.png`）、复制提示音（`assets/copy_tick.wav`）与 Windows 资源清单（`resources/app.rc`），无需额外准备二进制资源文件。

## GitHub Actions 自动打包（Windows x64 + ARM64 双架构）

仓库内置 [.github/workflows/release.yml](./.github/workflows/release.yml) 与 Inno Setup 脚本 [installer/SnapPaste.iss](./installer/SnapPaste.iss)，基于 `windows-latest`（x64）与 `windows-11-arm`（ARM64，公开仓库免费）原生并行构建，支持两种触发方式：

1. **推送版本标签自动发布 Release**：
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   会自动运行双架构单测、编译并发布 GitHub Release，一次性附带全部 5 个产物：
   - `SnapPaste-v0.1.0-x64-Portable.exe`：Windows x64 单文件便携版
   - `SnapPaste-v0.1.0-x64-Setup.exe`：Windows x64 安装包版
   - `SnapPaste-v0.1.0-arm64-Portable.exe`：Windows ARM64 单文件便携版
   - `SnapPaste-v0.1.0-arm64-Setup.exe`：Windows ARM64 安装包版
   - `SHA256SUMS.txt`：全部文件 SHA-256 校验和
2. **手动触发构建**：在 GitHub 仓库的 **Actions → Build & Release Windows (x64 + ARM64) → Run workflow** 中点击运行，构建完成后直接在 Artifacts 下载各架构的单文件版与安装包版。

## 数据与日志目录

- 数据与配置：`%APPDATA%\SnapPaste\`（`SnapPaste.db`、`settings.json`、`images/`、`thumbs/`、`icons/`）
- 运行日志：`%LOCALAPPDATA%\SnapPaste\logs\SnapPaste.log`

## 致谢

- [EcoPaste](https://github.com/EcoPasteHub/EcoPaste) — 优秀的开源剪贴板工具，本项目 UI 与交互设计灵感来源（特别致敬 0.5.0 经典版本）。
- [GPUI](https://www.gpui.rs/) & [gpui-component](https://github.com/longbridge/gpui-component) — 高性能纯 Rust GPU 桌面 UI 框架。
