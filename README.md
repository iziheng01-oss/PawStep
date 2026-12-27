# PawStep · 爪迹

Windows 原生 Rust 桌面猫伴侣，支持**自由桌宠模式**与**鼠标跟随模式（灵敏 / 慵懒）**，单文件免安装、零外部运行库依赖。

Native Rust desktop cat companion for Windows x64 featuring an autonomous **Desktop Pet mode**, **Sensitive / Lazy pointer following**, a 6-tab native settings panel, and 4-channel synthesized audio.

## 下载使用 / Download

前往右侧 **[Releases](https://github.com/iziheng01-oss/PawStep/releases/latest)** 下载最新版本的 `PawStep.exe`，双击即可运行（首次运行常驻系统托盘）：

- **左键托盘黑猫图标**：打开 / 隐藏原生设置面板
- **右键托盘黑猫图标**：弹出「退出程序」小窗
- **默认全局快捷键**（均可在设置面板独立开关或改键）：
  - `Ctrl+Alt+S`：暂停 / 恢复营业
  - `Ctrl+Alt+D`：切换鼠标跟随 / 自由桌宠模式
  - `Ctrl+Alt+L`：切换慵懒 / 灵敏跟随策略

## 核心功能 / Features

- **自由桌宠模式**：默认在当前屏自主散步、小跑与随机动作演示，可开关自然打盹与点击穿透；左键点击猫身随机播放喵叫 / 加载 / 转圈，左键按住可直接拖放到任意位置。
- **鼠标跟随模式**：支持「灵敏」与「慵懒」两套策略，支持点击挥爪、拖拽伸懒腰、滚轮翻滚与休息区停留。
- **6 分类原生设置面板**：总览与跟随、自由桌宠、外观与调试（支持黑白猫毛色、体型、休息边距、点击波纹、3D 骨架调试线）、13 种动作演示、4 通道独立音量与试听、系统与快捷键（开机自启、全屏隐藏、截图排除）。

## 从源码构建 / Build from Source

需要稳定版 Rust（MSVC x64）与 Windows SDK（`build.rs` 会自动查找 `rc.exe` 嵌入黑猫图标与 DPI Manifest）：

```powershell
cargo test --locked --release
./scripts/replay.ps1
cargo build --locked --release
```

更多说明见 [变更记录](CHANGELOG.md) 与 [测试报告](TEST_REPORT.md)。

## 来源 / Provenance

Based on [misakayyds/cat-cursor](https://github.com/misakayyds/cat-cursor) at `13b5f20` (MIT). Original history and [upstream notes](docs/UPSTREAM.md) are retained. Independent project, unaffiliated with Bitan Paul.
