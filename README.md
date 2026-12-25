# Cat Cursor v0.2.0 (Rust / Windows)

极轻量纯原生 Rust + 3D 投影骨骼驱动的 Windows 桌面黑猫光标伴侣：单文件 **~875 KB** `.exe`、无外部 DLL / 运行时依赖、自动适配 60~120Hz 高刷屏与亚像素平滑渲染、透明置顶且完全鼠标穿透。

![Cat Cursor v0.2 黑猫 8 方向与全动作预览](docs/preview_sheet.png)

## 直接下载体验（Windows 64 位）

- 👉 **[一键下载 `cat-cursor.exe`（v0.2.0, ~875 KB）](https://github.com/misakayyds/cat-cursor/raw/main/dist/cat-cursor.exe)**
- 首次运行未签名 `.exe` 若弹出 Windows SmartScreen 提示，点击「更多信息 → 仍要运行」即可。

## v0.2.0 重点升级

- **3D 投影猫科骨骼 + 动作混合（先专注把黑猫做到极致）**：
  - 5 节柔顺脊柱 + 4 条带猫科肘/膝/踝折角的解析两段式 IK 腿 + 10 节带转向惯性甩动的弹簧物理尾巴。
  - 所有动作切换均采用连续骨架姿态插值混合（Pose Blending），彻底消除生硬跳帧。
  - 真 3D 表面投影的镂空琥珀金圆环眼：侧脸自然呈贴边椭圆单眼、转正无缝渐变为对称圆环双眼、背身自动遮挡。
  - 托盘菜单内置 `显示 3D 骨架 (Show Bones)` 彩蛋开关。
- **零抖动高刷平滑引擎**：
  - 移除低精度抖动的 `WM_TIMER`，改用 `timeBeginPeriod(1)` + `PeekMessageW` 高精度帧控（自动匹配显示器刷新率 60~120 FPS）。
  - **亚像素渲染偏移**（窗口整数坐标 `floor` + 画布内小数位移 `sub_x/sub_y`），慢速移动彻底消除 1px 阶梯抖动。
  - 临界阻尼弹簧追随 + 迟滞状态切换，沿着靠近方向自然停在指针热点旁，无水平翻转抽搐。
- **与主鼠标指针无缝配合**：
  - **极简小黑点协同模式（默认）**：将普通箭头与手形指针替换为极小的带白边精准黑点，小猫紧贴黑点行走并在点击时将爪子拍到热点上（保留输入文本竖线和窗口缩放箭头）。
  - **纯小猫模式（隐藏主箭头）** / **保留系统原箭头**：托盘菜单一键切换。
  - 打开托盘菜单、按 `Ctrl+Alt+P` 暂停、全屏游戏、正常退出、关机注销或异常崩溃时，均强制调用 `SPI_SETCURSORS` 还原系统默认指针。
- **修复托盘点击卡死闪退**：重构为无 `RefCell` 重入的锁自由事件队列 + 主循环弹窗，左/右键点击系统托盘图标稳定流畅。

## 使用方法

1. 双击运行 `cat-cursor.exe`（无命令行黑框，自动常驻右下角系统托盘）。
2. 左键或右键点击托盘里的黑猫图标，可切换指针配合模式、调整大小、开关波纹/音效/3D骨架、开机自启或测试动作。
3. 全局快捷键 **`Ctrl + Alt + P`** 一键暂停 / 恢复（暂停时立即还原系统默认指针）。
4. 配置文件自动保存在 `%APPDATA%\cat-cursor\config.ini`。

## 自行编译

```bash
# Windows 原生编译
cargo build --release

# Linux 交叉编译 Windows 64 位版本
rustup target add x86_64-pc-windows-gnu
sudo apt-get install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu

# 渲染 8 方向与全动作预览图
cargo run -- --preview preview_sheet.png
```
