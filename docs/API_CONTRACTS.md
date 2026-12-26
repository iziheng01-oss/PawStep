# 模块接口 v1

src/contracts.rs 是可编译的接口源。新增实现分别使用 crate::pet::Brain、crate::physics::Body、crate::animation::Overlay。模块内部用 #[cfg(test)] 写测试。三者独立，禁止依赖其他未合并的实现。主程序由 Codex 接线。

World.now 是单调秒，dt 是秒。物理屏幕像素 X 右 Y 下，允许负坐标，height 为离地像素，显示位置为 ground.y − height。速度像素/秒，角度弧度。scale 表示逻辑长度到物理像素比例，footprint 是半宽半高。areas 是工作区矩形，右下开区间；空列表保持当前安全点。具体骨架局部坐标见 pose.rs。

AG-01 每秒约 5 次或事件到达时 decide。使用 seed，0–100 偏好，ClipId 使用已有枚举，hold_s 为剩余秒数。Interrupted 清临时目标。AG-02 每条输入或帧调用 step，输入位置取 pointer。Grab 初始化，Move 采样，Release 进入飞行，Cancel 安全清空，Tick 推进。Landed 只出现一次，impact 归一化 0–1。AG-03 apply 是无副作用纯函数，elapsed 秒，progress 和 weight 在 0–1，weight=0 原样返回。由平台管理声音、窗口和指针。
