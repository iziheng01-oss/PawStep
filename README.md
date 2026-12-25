# Cat Cursor v0.3.0 (Rust / Windows)

极轻量纯原生 Rust + 3D 投影骨骼驱动的 Windows 桌面黑猫光标伴侣：单文件 **877 KB** `.exe`、无外部 DLL / 运行时依赖、自动适配 60~120Hz 高刷屏与亚像素平滑渲染、透明置顶且完全鼠标穿透。

![Cat Cursor v0.3 黑猫真猫 Z 字腿、奔跑与连续前滚翻多帧预览](docs/preview_sheet.png)

## 直接下载体验（Windows 64 位）

- 👉 **推荐打包下载（最稳定，避免 503）：[下载源码+程序压缩包 `main.zip`](https://github.com/misakayyds/cat-cursor/archive/refs/heads/main.zip)**（解压后进入 `dist/` 双击 `cat-cursor.exe` 即可）
- 👉 **文件页面下载：[在 GitHub 查看并点击右侧 Download 按钮下载 `dist/cat-cursor.exe`](https://github.com/misakayyds/cat-cursor/blob/main/dist/cat-cursor.exe)**
- 👉 **直链下载：[`cat-cursor.exe` (raw.githubusercontent.com)](https://raw.githubusercontent.com/misakayyds/cat-cursor/main/dist/cat-cursor.exe)**
- 首次运行未签名 `.exe` 若弹出 Windows SmartScreen 提示，点击「更多信息 → 仍要运行」即可。

## v0.3.0 重点升级（1:1 逼近原版黑猫动态）

- **真猫科三段式 Z 字骨骼腿（解剖级复刻）**：
  - 彻底告别两段式棍子腿，升级为与原版骨骼视图一致的 **4 关节 / 3 段式趾行猫腿**（[`src/rig.rs`](src/rig.rs)）：
    - **前肢**：肩 → 后折肘 → 腕部 → 水平向前小圆爪（摆动抬脚时手腕自然弯曲，落地时爪子平贴地面）。
    - **后肢**：髋 → **前顶膝盖** → **后折飞节（经典猫科 Z 字折角）** → 向前小圆爪，并加入饱满的圆润大腿/臀肌填充（[`src/render.rs`](src/render.rs)）与清晰腹底拱形空间。
  - **13 节软骨弹簧长尾**：行走时高翘经典 J 形尾、疾跑时切为斜后方平衡尾、前滚翻时紧贴背部包裹。
  - 托盘开启 `显示 3D 骨架 (Show Bones)` 时采用与原版一致的配色（青色左腿、粉色右腿、黄色脊柱、绿色猫耳、紫色长尾）。
- **符合真实猫科生物力学的步频上限**：
  - 彻底修复快速甩动鼠标时猫腿“风火轮式”超常理加速问题：行走步频平滑限制在 **1.15 ~ 1.65 Hz**（单周期 ~0.72 s），全速奔跑严格上限 **2.05 ~ 2.55 Hz**（单周期 ~0.44 s），搭配自然冲刺速度上限与腾空舒展/收腹跃动奔跑循环，无论怎么甩鼠标都优雅灵动。
- **彻底修复滚轮滚动刷新抽搐**：
  - 重构滚轮触发与前滚翻动画状态机：连续滚动滚轮不再重置动画计时器与角度，而是平滑叠加角动量持续完成 **3D 矢状面连续前滚翻（低头收胸、四肢收拢、尾巴包背）**，停止滚动后自动顺滑转正回落到四爪着地。
- **三段式拍爪点击特效**：
  - 左键/右键/中键点击还原「高抬蓄力 → 压低胸口向前平拍地面 + 爪尖 3 条放射冲击线 → 顺滑收回」三阶段动作。

## v0.2.0 基础特性（全部保留）

- **零抖动高刷平滑引擎**：`timeBeginPeriod(1)` + `PeekMessageW` 匹配屏幕刷新率（60~120 FPS）+ 亚像素偏移渲染（`floor` 窗口坐标 + `tiny-skia` 小数平移）+ 临界阻尼弹簧追随。
- **与主鼠标指针无缝配合**：默认启用「极简小黑点协同模式」（替代普通箭头与手形指针，保留输入竖线和窗口缩放箭头），托盘菜单支持一键切换「纯小猫模式」与「保留系统原箭头」，并在菜单打开、暂停（`Ctrl+Alt+P`）、全屏游戏、退出或崩溃时强制还原系统指针。
- **零卡死托盘交互**：锁自由原子队列驱动的系统托盘菜单，彻底杜绝点击托盘卡住或闪退。

## 使用方法

1. 双击运行 `cat-cursor.exe`（无命令行黑框，自动常驻右下角系统托盘）。
2. 左键或右键点击托盘里的黑猫图标，可切换指针配合模式、调整大小、开关波纹/音效/`Show Bones` 3D 骨架、开机自启或测试动作。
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

# 渲染 Walk / Run / Roll 多帧动作预览图
cargo run -- --preview preview_sheet.png
```
