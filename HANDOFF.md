# 交接入口

1. 阅读 DECISIONS.md、docs/PRODUCT_SPEC.md 与 AGENTS.md。六轮决策已确认，进入编码阶段。
2. 主线保留上游历史和 v0.4.1 标签。基线仍在用旧程序名和旧配置，勿启动第二只猫。工作树与发布文件分离。
3. Codex 在 codex/v0.5 做平台和 UI。Antigravity 在 ag/pet-lab，启动文本见 docs/ANTIGRAVITY_TASKS.md。三个 Rust 模块已经接入编译，入口实现待交付。检查 git worktree list、git status 和 git log main..ag/pet-lab。
4. 逐包审查 git diff main...ag/pet-lab，仅合入已通过测试的提交。不得把未签名产物当成更新。见 docs/PROGRESS.md、TEST_REPORT.md、KNOWN_ISSUES.md。
