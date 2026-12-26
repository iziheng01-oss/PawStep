# 验证记录

## codex/v0.5（第 3 轮精简重构 + 原始黑猫图标嵌入）
- **环境**：Windows x64，`rustc 1.100.1` / `cargo 1.100.1`，离线锁定依赖，`build.rs` 自动定位 Windows Kits `10.0.26100.0\x64\rc.exe` 零警告嵌入黑猫 `.ico` 与应用清单。
- **单元测试**：`cargo test --offline --locked --release` **43 项通过，0 失败**（零警告）：
  - 基线与平台层（35 项）：含休眠不提前降帧、双模式 12 页 6 分类侧边栏无钩子渲染、3 组全局快捷键格式、5% 滑块吸附断言、4 通道独立音量静音隔离、独立配置迁移与往返持久化。
  - 精简自由桌宠核心与交互（6 项）：
    - `lively_roaming_and_natural_napping_within_two_minutes`：高活跃度（>65% 走/跑/随机演示，极短发呆）且 2 分钟内自然触发打盹。
    - `nap_disabled_never_sleeps`：关闭「自然打盹」后严格不睡。
    - `disconnected_monitor_gap_and_negative_coords_stay_safe`：负坐标与断屏空洞安全。
    - `tap_only_plays_meow_loading_or_purr360_non_repeating`：左键单击仅不重复随机播放 喵叫/加载/转圈。
    - `left_drag_is_pure_direct_move_without_extra_animation`：左键按住纯位移移动小猫，松手即停不回弹、零多余动画。
    - `hit_test_distinguishes_solid_body_from_transparent_background`：实体命中与透明穿透区分。
  - 冗余清理确认：已彻底移除 `src/physics`、`src/animation`、`src/contracts.rs`、注意机制、避让/情绪与后台 `VolumeWatcher`。
- **灵敏模式回放**：`scripts/replay.ps1` **240 帧与 v0.4.1 逐位一致**（`240 frames identical to v0.4.1`）。
- **离线发布构建**：`cargo build --offline --locked --release` 通过（零警告，已内嵌多分辨率原始黑猫图标），输出无签名开发包 `releases/PawStep-0.5.0-dev3.exe`。
