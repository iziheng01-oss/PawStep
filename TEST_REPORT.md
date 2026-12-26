# 验证记录

## codex/v0.5（第 2 轮桌宠体验与面板重构）
- **环境**：Windows x64，`rustc 1.100.1` / `cargo 1.100.1`，离线锁定依赖。
- **单元测试**：`cargo test --offline --locked --release` **60 项通过，0 失败**（零 Rust 编译警告）：
  - 基线与平台层（35 项）：含休眠过渡不提前降帧、6 分类侧边栏设置面板（跟随与桌宠双模式共 12 页）无钩子内存渲染、唯一「暂停/营业」全局快捷键格式校验、独立配置迁移与保留等。
  - AG-01 自主行为（8 项）：新增 `sleepy_zero_never_enters_natural_sleep`（30 分钟模拟验证贪睡 0% 绝不自然入睡）。
  - AG-02 抛掷动力学（5 项）与 AG-03 姿态覆盖（6 项）：全部保持通过。
  - 桌宠注意机制、轻拍与 4 通道音频（6 项）：
    - `tap_plays_non_repeating_random_animations`：单击轻拍不重复随机播放动作池。
    - `attention_mechanism_engages_nearby_cursor_and_cools_down`：260 px 附近鼠标吸引注意→凑近互动→冷却链路。
    - `sleepy_zero_stays_awake_with_cat_controller`：贪睡 0% 与 `CatController` 联调验证不触发底层自动催眠。
    - `hit_test_distinguishes_solid_body_from_transparent_background`：实体像素命中与透明穿透区分。
    - `per_category_volume_and_mute_isolate_channels`：4 组独立音轨缩放与静音隔离。
    - `pet_and_audio_channel_settings_round_trip`：默认当前屏、注意机制/点击穿透与 4 通道音频配置往返持久化。
- **灵敏模式回放**：`scripts/replay.ps1` **240 帧与 v0.4.1 逐位一致**（`240 frames identical to v0.4.1`）。
- **离线发布构建**：`cargo build --offline --locked --release` 通过（零 Rust 警告），输出未签名开发包 `releases/PawStep-0.5.0-dev2.exe` 供本地试测。

## 未覆盖项（待实机桌面验证）
- 真实多屏桌面下「移到当前屏幕」召回手感、光标在各类底层应用窗口上方的 `WM_SETCURSOR` 表现、PixPin 截图排除对照、签名更新回滚与长稳采样。
