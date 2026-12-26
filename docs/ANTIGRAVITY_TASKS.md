# Antigravity 本地启动任务

把下段作为首条任务。打开已经检出的 antigravity 文件夹，使用 Local。先确认 git branch --show-current 为 ag/pet-lab。只在此工作树执行，不新建嵌套工作树。

> 阅读 AGENTS.md、HANDOFF.md、docs/API_CONTRACTS.md、src/contracts.rs 及下列三个任务。依次完成 AG-01、AG-02 和 AG-03，每包分别进行离线测试、检查 diff 和本地提交，报告提交哈希。不得改 Windows 输入、核心、旧骨骼、依赖、共享接口或运行中的程序。不要联网、推送或发布。若接口确实不足，在 docs/ag/对应任务.md 说明阻塞，继续独立任务。不得将仅有接口视为任务完成。

## AG-01 自主行为
只写 src/pet 及 docs/ag/AG-01.md。按 BEHAVIOR_SPEC.md 实现 Brain。测试固定种子可复现、两种性格长时差异、拍爪冷却、避让、空屏/负坐标/屏间空洞、休眠唤醒和情绪衰减。提交 feat(pet) 。

## AG-02 抛掷动力学
只写 src/physics 及 docs/ag/AG-02.md。按 PHYSICS_SPEC.md 实现 Body。模拟 30/60/120/144 Hz、同时间戳、停稳松手、异常 dt、断屏、边界、取消。检查倾斜上限、非负高度、两次反弹上限和落地单次事件。提交 feat(physics) 。

## AG-03 姿态覆盖
只写 src/animation 及 docs/ag/AG-03.md。按 ANIMATION_SPEC.md 实现 Overlay，在现有姿态上混合。测试权重零、边界相位、各方向与极端速度，确认有限值。禁止改现有 ClipId。提交 feat(animation) 。

每包执行 cargo test --offline --release --locked 和 git diff --check，报告写明测试数、未测项和集成要求。仅暂存分配路径。Git 工作树共享仓库与 refs，目录分离不构成权限沙箱。
