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

/// 13 articulated joints along the cat's supple whip tail (matches the 13-14 bone reference rig).
pub const TAIL_JOINTS: usize = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EyeStyle {
    Normal,
    Purr,
    Sleepy,
    Spiral,
    Wide,
}

/// 4-joint (3-segment) anatomical feline limb:
/// - Forelimb:  `j0 = shoulder`, `j1 = elbow`, `j2 = wrist/carpus`, `j3 = paw_tip`
/// - Hindlimb:  `j0 = hip`,      `j1 = knee (forward)`, `j2 = hock/ankle (back)`, `j3 = paw_tip`
#[derive(Debug, Clone, Copy, Default)]
pub struct Limb3 {
    pub j0: Vec3,
    pub j1: Vec3,
    pub j2: Vec3,
    pub j3: Vec3,
}

/// Target specification for one anatomical feline leg.
#[derive(Debug, Clone, Copy, Default)]
pub struct FootTarget {
    /// Paw tip position in cat-local 3D space.
    pub paw: Vec3,
    /// Wrist/hock offset relative to paw tip (controls flat planted paw vs tucked swing paw vs Z-hock).
    pub ankle_offset: Vec3,
}

impl FootTarget {
    pub const fn new(paw: Vec3, ankle_offset: Vec3) -> Self {
        Self { paw, ankle_offset }
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            paw: self.paw.lerp(o.paw, t),
            ankle_offset: self.ankle_offset.lerp(o.ankle_offset, t),
        }
    }
}

/// Blendable 3D feline skeletal pose in cat-local coordinates.
#[derive(Debug, Clone, Copy)]
pub struct RigPose {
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
    /// Center height around which body_pitch / body_roll rotates.
    pub pivot_z: f32,

    pub ear_fold: f32,

    /// 4 anatomical leg targets: [FL, FR, BL, BR].
    pub feet: [FootTarget; 4],
    /// Front paw swat impact intensity (0..1) for impact lines & toe beans.
    pub paw_swat: [f32; 2],

    /// Target rest positions for the 13-joint whip tail.
    pub tail_targets: [Vec3; TAIL_JOINTS],

    pub eye_style: EyeStyle,
    pub eye_open: f32,
    pub mouth_open: f32,
    pub shadow_scale: f32,
}

impl RigPose {
    pub fn blend(a: &Self, b: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mut feet = [FootTarget::default(); 4];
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
            body_pitch: lerp_angle(a.body_pitch, b.body_pitch, t),
            pivot_z: lerp(a.pivot_z, b.pivot_z, t),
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
            shadow_scale: lerp(a.shadow_scale, b.shadow_scale, t),
        }
    }
}

/// Real-time second-order spring physics state for the 13-joint tail.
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

    pub fn step(
        &mut self,
        targets: &[Vec3; TAIL_JOINTS],
        dt: f32,
        local_accel_x: f32,
        angular_vel: f32,
        stiff_override: bool,
    ) {
        if !self.initialized {
            self.snap_to(targets);
            return;
        }
        self.pos[0] = targets[0];
        self.vel[0] = Vec3::ZERO;

        let seg_len = 2.75f32;
        for i in 1..TAIL_JOINTS {
            let u = i as f32 / (TAIL_JOINTS - 1) as f32;
            let stiffness = if stiff_override {
                260.0
            } else {
                145.0 - u * 58.0
            };
            let damping = if stiff_override {
                26.0
            } else {
                17.5 - u * 5.0
            };

            let inertia = if stiff_override {
                Vec3::ZERO
            } else {
                Vec3::new(-local_accel_x * 0.006 * u, -angular_vel * 4.5 * u, 0.0)
            };

            let disp = targets[i].sub(self.pos[i]);
            let acc = disp.scale(stiffness).add(inertia).sub(self.vel[i].scale(damping));
            self.vel[i] = self.vel[i].add(acc.scale(dt));
            self.pos[i] = self.pos[i].add(self.vel[i].scale(dt));

            let from_prev = self.pos[i].sub(self.pos[i - 1]);
            let d = from_prev.len();
            if d > 1e-4 {
                let desired_d = lerp(d, seg_len, 0.74);
                self.pos[i] = self.pos[i - 1].add(from_prev.scale(desired_d / d));
            }
        }
    }
}

/// Exact analytical 2-bone Inverse Kinematics solver in 3D space.
pub fn solve_two_bone_ik(root: Vec3, target: Vec3, l1: f32, l2: f32, bend_dir: Vec3) -> (Vec3, Vec3) {
    let to_t = target.sub(root);
    let raw_dist = to_t.len().max(1e-4);
    let max_reach = (l1 + l2) * 0.992;
    let min_reach = (l1 - l2).abs() + 0.35;
    let dist = raw_dist.clamp(min_reach, max_reach);

    let dir = to_t.scale(1.0 / raw_dist);
    let clamped_end = root.add(dir.scale(dist));

    let cos_a = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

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

/// Solves a 3-segment anatomical feline forelimb: Shoulder -> Elbow (back) -> Wrist -> PawTip.
fn solve_forelimb(shoulder: Vec3, target: FootTarget, side: f32) -> Limb3 {
    let wrist_want = target.paw.add(target.ankle_offset);
    let (elbow, wrist) = solve_two_bone_ik(
        shoulder,
        wrist_want,
        7.4,
        7.5,
        Vec3::new(-1.0, side * 0.16, -0.1),
    );
    // Keep paw rigidly attached to resolved wrist so paw length never stretches
    let paw_vec = target.paw.sub(wrist_want);
    let paw = wrist.add(paw_vec);
    Limb3 {
        j0: shoulder,
        j1: elbow,
        j2: wrist,
        j3: paw,
    }
}

/// Solves a 3-segment digitigrade feline hindlimb: Hip -> Knee (forward!) -> Hock (back!) -> PawTip.
fn solve_hindlimb(hip: Vec3, target: FootTarget, side: f32) -> Limb3 {
    let hock_want = target.paw.add(target.ankle_offset);
    // Pole vector points FORWARD (+X) so the knee bends forward and the hock angles backward —
    // creating the unmistakable feline Z-shaped hind leg!
    let (knee, hock) = solve_two_bone_ik(
        hip,
        hock_want,
        7.6,
        7.4,
        Vec3::new(1.0, side * 0.18, -0.15),
    );
    let paw_vec = target.paw.sub(hock_want);
    let paw = hock.add(paw_vec);
    Limb3 {
        j0: hip,
        j1: knee,
        j2: hock,
        j3: paw,
    }
}

/// Resolved 3D skeleton ready for projection & rendering.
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
    pub pivot_z: f32,
    pub ear_fold: f32,
    /// 4 anatomical 3-segment legs: [FL, FR, BL, BR].
    pub legs: [Limb3; 4],
    pub paw_swat: [f32; 2],
    pub tail: [Vec3; TAIL_JOINTS],
    pub eye_style: EyeStyle,
    pub eye_open: f32,
    pub mouth_open: f32,
    pub shadow_scale: f32,
}

impl ResolvedSkeleton {
    pub fn from_pose(pose: &RigPose, tail: &[Vec3; TAIL_JOINTS]) -> Self {
        // Attach shoulders high in chest and hips in rounded pelvis (short compact cat proportions!)
        let fl_root = pose.chest.add(Vec3::new(1.8, -4.4, -1.5));
        let fr_root = pose.chest.add(Vec3::new(1.8, 4.4, -1.5));
        let bl_root = pose.pelvis.add(Vec3::new(-0.5, -4.6, -1.0));
        let br_root = pose.pelvis.add(Vec3::new(-0.5, 4.6, -1.0));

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
            pivot_z: pose.pivot_z,
            ear_fold: pose.ear_fold,
            legs: [
                solve_forelimb(fl_root, pose.feet[0], -1.0),
                solve_forelimb(fr_root, pose.feet[1], 1.0),
                solve_hindlimb(bl_root, pose.feet[2], -1.0),
                solve_hindlimb(br_root, pose.feet[3], 1.0),
            ],
            paw_swat: pose.paw_swat,
            tail: *tail,
            eye_style: pose.eye_style,
            eye_open: pose.eye_open,
            mouth_open: pose.mouth_open,
            shadow_scale: pose.shadow_scale,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TailShape {
    UprightJ,
    SprintDiagonal,
    SitCurl,
    SleepWrap,
    RollWrap,
    HappyWag,
}

/// Build an organic 13-joint cat tail curve in cat-local 3D space.
pub fn build_tail_targets(root: Vec3, mode: TailShape, time: f32, run_phase: f32) -> [Vec3; TAIL_JOINTS] {
    let mut pts = [root; TAIL_JOINTS];
    let sway = (time * 3.0).sin();
    let sway2 = (time * 1.9 + 1.1).cos();

    for i in 1..TAIL_JOINTS {
        let u = i as f32 / (TAIL_JOINTS - 1) as f32;
        let offset = match mode {
            // Iconic upright graceful J/S-curve reaching near ear-tip height (matches reference Idle/Walk!)
            TailShape::UprightJ => {
                let x = -12.5 * u - 4.2 * (u * PI).sin() + 6.5 * u * u;
                let y = sway * 4.4 * u * u + sway2 * 1.4 * u;
                let z = 29.5 * u.powf(1.18) - 2.0 * (u * PI).sin();
                Vec3::new(x, y, z)
            }
            // Stiff diagonal counterbalance extending back-and-up during bounding gallop (matches Run!)
            TailShape::SprintDiagonal => {
                // Angle modulates gently ~15 deg (compressed tuck) to ~34 deg (extended flight)
                let elev = 0.36 + 0.18 * run_phase.sin();
                let dist = 31.0 * u;
                let curve = 4.0 * u * u;
                let x = -dist * elev.cos();
                let y = (time * 9.0 - u * 1.6).sin() * 2.2 * u;
                let z = dist * elev.sin() + curve;
                Vec3::new(x, y, z)
            }
            // Curled neatly around the side when sitting
            TailShape::SitCurl => {
                let x = -9.5 * u + 14.5 * u * u;
                let y = 13.0 * (u * PI * 0.85).sin() + sway * 2.2 * u;
                let z = -4.5 * (1.0 - u) * u * 4.0 + 14.0 * u * u;
                Vec3::new(x, y, z)
            }
            // Snugly wrapped around curled loaf body while sleeping
            TailShape::SleepWrap => {
                let x = -6.5 * u + 22.0 * u * u;
                let y = 13.5 * (u * PI * 0.92).sin();
                let z = -5.5 * u + 2.5 * u * u;
                Vec3::new(x, y, z)
            }
            // Smooth circular perimeter wrap hugging back/rump during forward somersault Roll!
            TailShape::RollWrap => {
                let a = u * PI * 0.92;
                let r = 10.2;
                let x = -r * a.sin() * 0.72 + (1.0 - a.cos()) * 5.0;
                let y = 0.0;
                let z = r * (1.0 - a.cos()) * 0.62 + a.sin() * 3.4;
                Vec3::new(x, y, z)
            }
            // Excited high wag during Meow / Purr
            TailShape::HappyWag => {
                let wag = (time * 9.0 - u * 1.4).sin();
                let x = -11.0 * u + 4.5 * u * u;
                let y = wag * 7.5 * u;
                let z = 30.0 * u;
                Vec3::new(x, y, z)
            }
        };
        pts[i] = root.add(offset);
    }
    pts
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
