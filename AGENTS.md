# PawStep 开发约定

先读 HANDOFF.md、DECISIONS.md、docs/API_CONTRACTS.md 和分配给自己的任务。产品决策以 docs/PRODUCT_SPEC.md 及专项规格为准，完成状态以代码和测试报告为准。

- Codex 管 Windows、跟随、主循环、输入捕获、配置、UI、音频、更新、合并与发布。灵敏路径的原始快速折返停顿必须保留。
- Antigravity 在独立工作树 ag/pet-lab 开发。仅编辑 src/pet、src/physics、src/animation 下的新增实现、对应测试和 docs/ag/ 下的交付记录。三个任务分别提交。遇到接口缺口在交付记录提出，不能自行改共享接口、控制器或平台层。
- 不改已安装程序、注册表、系统光标、开机项或全局快捷键。不得推送、发布、操作主分支、访问密钥或个人配置。禁止引入网页运行时、遥测和未经评估的新依赖。不要将其他项目的素材或代码直接复制进来。
- 只格式化自己更改的文件。测试运行 cargo test --locked --release，Windows 离线依赖齐全可加 --offline。禁止把测试过程的未验证结果写成通过。
- 对外发布只用审核后的草稿。每阶段更新交接和测试结果，个人路径和本地日志留在仓库外。
