# PawStep · 爪迹

Windows 原生桌面猫。当前基础版支持灵敏与慵懒跟随、原生设置面板、动作演示、暂停营业和截图排除。自由桌宠和抛掷功能正在开发，进度见 [交接记录](HANDOFF.md)。

Native Rust companion for Windows x64. The baseline supports pointer following, rest mode and a native control panel. Autonomous play and throwing are planned. This private development tree does not include a signed release. See [roadmap](ROADMAP.md) and [testing](TEST_REPORT.md).

## 开发 / Build

使用稳定版 Rust、MSVC x64 和 Windows SDK。将 rc.exe 加入 PATH 后运行以下命令。独立测试时避免与已安装版本争用系统鼠标或全局快捷键。

```powershell
cargo test --locked --release
cargo build --locked --release
```

[产品规范](docs/PRODUCT_SPEC.md) · [架构](docs/ARCHITECTURE.md) · [接口](docs/API_CONTRACTS.md) · [Antigravity 任务](docs/ANTIGRAVITY_TASKS.md) · [验收](docs/ACCEPTANCE.md)

## 来源 / Provenance

Based on [misakayyds/cat-cursor](https://github.com/misakayyds/cat-cursor) at 13b5f20. Original history and [upstream notes](docs/UPSTREAM.md) retained. Independent project, unaffiliated with Bitan Paul. 上游 Cargo.toml 声明 MIT，图标、网页衍生测试数据与动画的授权范围仍待核查。保持私有，公开发布前核对许可证、归属和素材来源。
