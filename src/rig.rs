use std::f32::consts::{PI, TAU};

/// Lightweight 3D vector in cat-local space:
/// +X = forward (nose), +Y = cat's right side, +Z = up.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn normalized(self) -> Self {
        let l = self.len();
        if l > 1e-5 {
            self.scale(1.0 / l)
        } else {
            Self::new(1.0, 0.0, 0.0)
        }
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

/// Number of articulated joints along the cat's supple whip tail (matches the 10-bone tail rig).
pub const TAIL_JOINTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EyeStyle {
    Normal,
    Purr,
    Sleepy,
    Spiral,
    Wide,
}

/// Blendable high-level 3D skeletal pose in cat-local coordinates.
/// Smooth exponential interpolation between `RigPose` values eliminates ALL hard animation cuts!
#[derive(Debug, Clone, Copy)]
pub struct RigPose {
    /// Spine positions: pelvis, mid-back, chest, neck, head center.
    pub pelvis: Vec3,
    pub waist: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    pub head: Vec3,

    /// Torso thickness radii at pelvis, waist, chest.
    pub r_pelvis: f32,
    pub r_waist: f32,
    pub r_chest: f32,

    /// Head orientation (radians) relative to body yaw.
    pub head_pitch: f32, // + tilts chin up
    pub head_yaw: f32,   // + turns head right
    pub head_roll: f32,  // + tilts right ear down

    /// Whole-body roll/pitch (used for Dizzy flip, Roll tumble, Run lean).
    pub body_roll: f32,  // radians; PI = upside-down on back
    pub body_pitch: f32, // radians; forward/back pitch

    /// Ear expression (0 = alert tall ears, negative = folded sleek back, positive = perked wide).
    pub ear_fold: f32,

    /// 4 foot targets in cat-local 3D space: [FL, FR, BL, BR].
    pub feet: [Vec3; 4],
    /// How much each front paw is actively swatting (0..1) -> triggers toe beans & motion arcs.
    pub paw_swat: [f32; 2],

    /// Target rest positions for the 10-joint tail (relative to pelvis tail root).
    pub tail_targets: [Vec3; TAIL_JOINTS],

    /// Facial expression parameters.
    pub eye_style: EyeStyle,
    pub eye_open: f32,
    pub mouth_open: f32,
    /// Curl into compact ball (0 = normal, 1 = curled rolling ball).
    pub ball_curl: f32,
    /// Spin angle (radians) when rolling.
    pub roll_spin: f32,
    /// Ground shadow horizontal stretch multiplier.
    pub shadow_scale: f32,
}

impl RigPose {
    pub fn blend(a: &Self, b: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mut feet = [Vec3::ZERO; 4];
        for i in 0..4 {
            feet[i] = a.feet[i].lerp(b.feet[i], t);
        }
        let mut tail_targets = [Vec3::ZERO; TAIL_JOINTS];
        for i in 0..TAIL_JOINTS {
            tail_targets[i] = a.tail_targets[i].lerp(b.tail_targets[i], t);
        }
        Self {
            pelvis: a.pelvis.lerp(b.pelvis, t),
            waist: a.waist.lerp(b.waist, t),
            chest: a.chest.lerp(b.chest, t),
            neck: a.neck.lerp(b.neck, t),
            head: a.head.lerp(b.head, t),
            r_pelvis: lerp(a.r_pelvis, b.r_pelvis, t),
            r_waist: lerp(a.r_waist, b.r_waist, t),
            r_chest: lerp(a.r_chest, b.r_chest, t),
            head_pitch: lerp(a.head_pitch, b.head_pitch, t),
            head_yaw: lerp(a.head_yaw, b.head_yaw, t),
            head_roll: lerp(a.head_roll, b.head_roll, t),
            body_roll: lerp_angle(a.body_roll, b.body_roll, t),
            body_pitch: lerp(a.body_pitch, b.body_pitch, t),
            ear_fold: lerp(a.ear_fold, b.ear_fold, t),
            feet,
            paw_swat: [
                lerp(a.paw_swat[0], b.paw_swat[0], t),
                lerp(a.paw_swat[1], b.paw_swat[1], t),
            ],
            tail_targets,
            eye_style: if t > 0.35 { b.eye_style } else { a.eye_style },
            eye_open: lerp(a.eye_open, b.eye_open, t),
            mouth_open: lerp(a.mouth_open, b.mouth_open, t),
            ball_curl: lerp(a.ball_curl, b.ball_curl, t),
            roll_spin: b.roll_spin,
            shadow_scale: lerp(a.shadow_scale, b.shadow_scale, t),
        }
    }
}

/// Real-time second-order spring physics state for the 10-joint whip tail!
#[derive(Debug, Clone)]
pub struct TailPhysics {
    pub pos: [Vec3; TAIL_JOINTS],
    pub vel: [Vec3; TAIL_JOINTS],
    pub initialized: bool,
}

impl TailPhysics {
    pub fn new() -> Self {
        Self {
            pos: [Vec3::ZERO; TAIL_JOINTS],
            vel: [Vec3::ZERO; TAIL_JOINTS],
            initialized: false,
        }
    }

    pub fn snap_to(&mut self, targets: &[Vec3; TAIL_JOINTS]) {
        self.pos = *targets;
        self.vel = [Vec3::ZERO; TAIL_JOINTS];
        self.initialized = true;
    }

    /// Update each tail joint with damped spring follow-through + length constraints
    /// so the tail whips organically when turning, sprinting, stopping, or swatting!
    pub fn step(
        &mut self,
        targets: &[Vec3; TAIL_JOINTS],
        dt: f32,
        local_accel_x: f32,
        angular_vel: f32,
    ) {
        if !self.initialized {
            self.snap_to(targets);
            return;
        }
        // Root joint stays anchored firmly to pelvis
        self.pos[0] = targets[0];
        self.vel[0] = Vec3::ZERO;

        let seg_len = 3.55f32;
        for i in 1..TAIL_JOINTS {
            let u = i as f32 / (TAIL_JOINTS - 1) as f32;
            // Base is stiffer, tip is softer and more whip-like!
            let stiffness = 135.0 - u * 55.0;
            let damping = 16.0 - u * 5.0;

            // External inertial drag from turning and forward acceleration
            let inertia = Vec3::new(
                -local_accel_x * 0.008 * u,
                -angular_vel * 5.2 * u,
                0.0,
            );

            let disp = targets[i].sub(self.pos[i]);
            let acc = disp.scale(stiffness).add(inertia).sub(self.vel[i].scale(damping));
            self.vel[i] = self.vel[i].add(acc.scale(dt));
            self.pos[i] = self.pos[i].add(self.vel[i].scale(dt));

            // Soft segment-length constraint to preserve smooth cat-tail proportions
            let from_prev = self.pos[i].sub(self.pos[i - 1]);
            let d = from_prev.len();
            if d > 1e-4 {
                let desired_d = lerp(d, seg_len, 0.72);
                self.pos[i] = self.pos[i - 1].add(from_prev.scale(desired_d / d));
            }
        }
    }
}

/// Exact analytical 2-bone Inverse Kinematics solver in 3D space!
/// Computes the intermediate joint (`elbow` for front legs, `knee/hock` for hind legs)
/// using a pole vector (`bend_dir`) so feline legs ALWAYS bend anatomically!
pub fn solve_two_bone_ik(root: Vec3, target: Vec3, l1: f32, l2: f32, bend_dir: Vec3) -> (Vec3, Vec3) {
    let to_t = target.sub(root);
    let raw_dist = to_t.len().max(1e-4);
    let max_reach = (l1 + l2) * 0.992;
    let min_reach = (l1 - l2).abs() + 0.5;
    let dist = raw_dist.clamp(min_reach, max_reach);

    let dir = to_t.scale(1.0 / raw_dist);
    let clamped_end = root.add(dir.scale(dist));

    // Law of cosines for angle at root
    let cos_a = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    // Orthogonalize bend_dir against `dir`
    let proj = dir.scale(bend_dir.dot(dir));
    let mut perp = bend_dir.sub(proj);
    if perp.len() < 1e-4 {
        perp = Vec3::new(-dir.z, 0.0, dir.x);
    }
    let perp = perp.normalized();

    let mid = root
        .add(dir.scale(l1 * cos_a))
        .add(perp.scale(l1 * sin_a));
    (mid, clamped_end)
}

/// Resolved 3D skeleton for one frame ready for 3D->2D projection & rendering.
#[derive(Debug, Clone)]
pub struct ResolvedSkeleton {
    pub pelvis: Vec3,
    pub waist: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    pub head: Vec3,
    pub r_pelvis: f32,
    pub r_waist: f32,
    pub r_chest: f32,
    pub head_pitch: f32,
    pub head_yaw: f32,
    pub head_roll: f32,
    pub body_roll: f32,
    pub body_pitch: f32,
    pub ear_fold: f32,
    /// 4 legs: each is (root_hip/shoulder, mid_joint, foot_end).
    pub legs: [(Vec3, Vec3, Vec3); 4],
    pub paw_swat: [f32; 2],
    pub tail: [Vec3; TAIL_JOINTS],
    pub eye_style: EyeStyle,
    pub eye_open: f32,
    pub mouth_open: f32,
    pub ball_curl: f32,
    pub roll_spin: f32,
    pub shadow_scale: f32,
}

impl ResolvedSkeleton {
    pub fn from_pose(pose: &RigPose, tail: &[Vec3; TAIL_JOINTS]) -> Self {
        // Leg attachment sockets relative to chest / pelvis
        let fl_root = pose.chest.add(Vec3::new(2.2, -5.0, -3.5));
        let fr_root = pose.chest.add(Vec3::new(2.2, 5.0, -3.5));
        let bl_root = pose.pelvis.add(Vec3::new(-1.0, -5.2, -2.5));
        let br_root = pose.pelvis.add(Vec3::new(-1.0, 5.2, -2.5));

        // Front legs bend elbows slightly backward (-X); hind legs bend feline knee/hock cleanly!
        let (fl_mid, fl_end) = solve_two_bone_ik(fl_root, pose.feet[0], 8.2, 8.2, Vec3::new(-1.0, -0.15, 0.1));
        let (fr_mid, fr_end) = solve_two_bone_ik(fr_root, pose.feet[1], 8.2, 8.2, Vec3::new(-1.0, 0.15, 0.1));
        let (bl_mid, bl_end) = solve_two_bone_ik(bl_root, pose.feet[2], 8.4, 8.6, Vec3::new(-0.85, -0.2, -0.25));
        let (br_mid, br_end) = solve_two_bone_ik(br_root, pose.feet[3], 8.4, 8.6, Vec3::new(-0.85, 0.2, -0.25));

        Self {
            pelvis: pose.pelvis,
            waist: pose.waist,
            chest: pose.chest,
            neck: pose.neck,
            head: pose.head,
            r_pelvis: pose.r_pelvis,
            r_waist: pose.r_waist,
            r_chest: pose.r_chest,
            head_pitch: pose.head_pitch,
            head_yaw: pose.head_yaw,
            head_roll: pose.head_roll,
            body_roll: pose.body_roll,
            body_pitch: pose.body_pitch,
            ear_fold: pose.ear_fold,
            legs: [
                (fl_root, fl_mid, fl_end),
                (fr_root, fr_mid, fr_end),
                (bl_root, bl_mid, bl_end),
                (br_root, br_mid, br_end),
            ],
            paw_swat: pose.paw_swat,
            tail: *tail,
            eye_style: pose.eye_style,
            eye_open: pose.eye_open,
            mouth_open: pose.mouth_open,
            ball_curl: pose.ball_curl,
            roll_spin: pose.roll_spin,
            shadow_scale: pose.shadow_scale,
        }
    }
}

/// Build an organic 10-joint cat tail curve in cat-local 3D space.
pub fn build_tail_targets(
    root: Vec3,
    mode: TailShape,
    time: f32,
) -> [Vec3; TAIL_JOINTS] {
    let mut pts = [root; TAIL_JOINTS];
    let sway = (time * 3.2).sin();
    let sway2 = (time * 2.1 + 1.1).cos();

    for i in 1..TAIL_JOINTS {
        let u = i as f32 / (TAIL_JOINTS - 1) as f32;
        let offset = match mode {
            // Iconic tall graceful upright S-curve cat tail (just like @bitan_builds!)
            TailShape::UprightS => {
                let x = -11.5 * u - 5.2 * (u * PI).sin() + 4.8 * u * u;
                let y = sway * 5.2 * u * u + sway2 * 1.6 * u;
                let z = 30.5 * u.powf(1.08) - 2.5 * (u * PI).sin();
                Vec3::new(x, y, z)
            }
            // Flowing sleek horizontal wave when sprinting
            TailShape::SprintStream => {
                let x = -28.0 * u;
                let y = (time * 13.0 - u * 2.4).sin() * 4.2 * u;
                let z = 12.0 * u + (time * 13.0 - u * 2.0).cos() * 3.0 * u;
                Vec3::new(x, y, z)
            }
            // Curled neatly around the side when sitting
            TailShape::SitCurl => {
                let x = -10.5 * u + 14.0 * u * u;
                let y = 14.0 * (u * PI * 0.85).sin() + sway * 2.6 * u;
                let z = -6.0 * (1.0 - u) * u * 4.0 + 13.5 * u * u;
                Vec3::new(x, y, z)
            }
            // Snugly wrapped around loaf body while sleeping
            TailShape::SleepWrap => {
                let x = -7.0 * u + 23.0 * u * u;
                let y = 14.5 * (u * PI * 0.92).sin();
                let z = -6.5 * u + 3.0 * u * u;
                Vec3::new(x, y, z)
            }
            // Excited rapid high wag during Meow / Purr
            TailShape::HappyWag => {
                let wag = (time * 9.5 - u * 1.5).sin();
                let x = -10.0 * u + 3.5 * u * u;
                let y = wag * 8.5 * u;
                let z = 31.5 * u;
                Vec3::new(x, y, z)
            }
        };
        pts[i] = root.add(offset);
    }
    pts
}

#[derive(Debug, Clone, Copy)]
pub enum TailShape {
    UprightS,
    SprintStream,
    SitCurl,
    SleepWrap,
    HappyWag,
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % TAU;
    if diff > PI {
        diff -= TAU;
    } else if diff < -PI {
        diff += TAU;
    }
    a + diff * t
}
