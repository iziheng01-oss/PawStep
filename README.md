# Cat Cursor (Rust / Windows)

极轻量纯原生 Rust 编写的 Windows 桌面小猫光标伴侣：单文件 **878 KB** `.exe`、无运行时/DLL 依赖、透明置顶且完全鼠标穿透，不遮挡点击图标或窗口。

![Cat Cursor 预览](docs/preview_sheet.png)

## 直接下载体验（Windows 64 位）

- 👉 **[一键下载 `cat-cursor.exe`（878 KB）](https://github.com/misakayyds/cat-cursor/raw/main/dist/cat-cursor.exe)**
- 首次运行未签名 `.exe` 若弹出 Windows SmartScreen 提示，点击「更多信息 → 仍要运行」即可。

## 功能特性

- **8 方向追随 & 流畅状态机**：慢走（Walk）、快跑（Run）、停下坐姿（Sit）、蜷缩睡觉冒 `Zzz`（Sleep）、醒来伸懒腰（WakeUp），眼神实时追踪光标并自然眨眼。
- **鼠标交互联动**：
  - 左键 / 右键 / 中键：小猫向点击位置拍爪（左爪 / 右爪 / 双爪），并附带点击波纹（可开关），真实点击直接穿透到下方的桌面图标与文件。
  - 左键按住拖动：进入拖拽姿态。
  - 鼠标滚轮：缩成毛球按滚动方向打滚（Roll）。
  - 轻轻左右晃鼠标：开心眯眼呼噜并冒爱心（Purr）。
  - 剧烈晃鼠标：四脚朝天晕倒并头顶转星星（Dizzy）。
- **Windows 系统联动**：
  - 调节系统音量 / 静音时自动张嘴喵叫并弹出 `MEOW!` 气泡 + 柔和合成喵声（基于 Windows Core Audio）。
  - 系统忙碌/加载指针时头顶出现旋转加载圈（基于 `GetCursorInfo`）。
  - 全屏游戏自动隐藏/暂停（基于 `SHQueryUserNotificationState`）。
  - 完整多显示器 + 混合 DPI 缩放适配（Per-Monitor DPI Awareness v2）。
  - 使用 Raw Input (`RIDEV_INPUTSINK`) 监听全局鼠标，无需安装全局低级钩子。
- **5 种猫咪皮肤**：黑猫、橘猫、三花猫、奶牛猫、白猫，系统托盘图标同步变色。
- **双指针模式**：
  - **贴身跟随模式（默认）**：保留 Windows 原生鼠标指针，小猫跟在旁边拍爪，点击精准零干扰。
  - **替身模式（可选）**：将普通箭头与手形指针替换为极简小圆点；退出、暂停或异常崩溃时均强制恢复系统默认指针。

## 使用方法

1. 双击运行 `cat-cursor.exe`（无命令行黑框，自动常驻系统托盘）。
2. 左键或右键点击右下角托盘里的猫头图标，即可切换皮肤、大小、指针模式、音效、开机自启或测试互动彩蛋。
3. 全局快捷键 **`Ctrl + Alt + P`** 一键暂停 / 恢复小猫。
4. 配置文件自动保存在 `%APPDATA%\cat-cursor\config.ini`。

## 自行编译

### Windows 原生编译（MSVC 或 GNU）
```bash
cargo build --release
# 产物：target/release/cat-cursor.exe
```

### Linux 交叉编译 Windows 版本
```bash
rustup target add x86_64-pc-windows-gnu
sudo apt-get install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
# 产物：target/x86_64-pc-windows-gnu/release/cat-cursor.exe
```

### 渲染静态预览图（跨平台）
```bash
cargo run -- --preview preview_sheet.png
```
