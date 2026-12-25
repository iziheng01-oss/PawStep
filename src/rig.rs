use crate::pose::{clamp, mix, smoothstep, EarPose, LegPose, Pose, RootPose};

/// Exact camera elevation (22 degrees) from `cat-cursor-xi.vercel.app`.
#[allow(dead_code)]
pub const ELEVATION_DEG: f32 = 22.0;
#[allow(dead_code)]
pub const ELEVATION_RAD: f32 = ELEVATION_DEG * std::f32::consts::PI / 180.0;
pub const SE: f32 = 0.374_606_6; // sin(22 deg)
pub const CE: f32 = 0.927_183_87; // cos(22 deg)

/// Exact cat rig dimensions (`Iq` / `mq` in reference).
pub const SKULL: [f32; 3] = [26.0, 20.0, 21.5];
pub const HEAD_SCALE: f32 = 0.8;
pub const HEAD_PULL: f32 = 0.85;
pub const THIGH_LEN: f32 = 11.5;
pub const SHIN_LEN: f32 = 11.0;
pub const UPPER_LEN: f32 = 10.5;
pub const FORE_LEN: f32 = 10.5;
pub const TAIL_N: usize = 12;
pub const TAIL_LEN: f32 = 52.0;
pub const TAIL_R0: f32 = 4.5;
pub const TAIL_R1: f32 = 1.7;
pub const OUTLINE_ISO: f32 = 3.1;
pub const EYE_AZ: f32 = 0.485;
pub const EYE_EL: f32 = 0.12;
pub const EYE_R: f32 = 5.6;
pub const EYE_W: f32 = 1.5;
pub const SPIN_EL: f32 = 0.99;
pub const SPIN_R: f32 = 7.4;
pub const SPOKE_L: f32 = 5.4;
pub const SPOKE_W: f32 = 3.5;

pub const BODY_PELVIS: [f32; 2] = [14.8, 19.0];
pub const BODY_MID: [f32; 2] = [14.4, 19.0];
pub const BODY_CHEST: [f32; 2] = [14.6, 16.4];
pub const BODY_NECK: [f32; 2] = [10.6, 12.6];
pub const BODY_FRONT: [f32; 2] = [7.4, 6.4];
pub const BODY_BACK_0: [f32; 2] = [8.6, 12.0];
pub const BODY_BACK_1: [f32; 2] = [7.2, 9.5];
pub const BODY_PAW: f32 = 5.1;
pub const BODY_FOOT: [f32; 3] = [4.5, 7.0, 5.2];
pub const EAR_MELT: f32 = 2.0;

pub const EAR_TIP_X: f32 = 15.5;
pub const EAR_TIP_Y: f32 = 41.0;
pub const EAR_TIP_Z: f32 = -2.5;
pub const EAR_H: f32 = 25.0;

/// Reference palette constants (`Uq`).
pub const COL_INK: [u8; 3] = [0x05, 0x05, 0x05];
pub const COL_STICKER: [u8; 3] = [0xF6, 0xF6, 0xF3];
pub const COL_AMBER: [u8; 3] = [0xEA, 0xB7, 0x3C];
pub const COL_GREY: [u8; 3] = [0x8D, 0x8D, 0x8D];
pub const COL_TONGUE: [u8; 3] = [0xF2, 0x87, 0x8C];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoatKind {
    Black,
    Orange,
}

impl CoatKind {
    pub fn id(self) -> &'static str {
        match self {
            CoatKind::Black => "black",
            CoatKind::Orange => "orange",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "orange" | "tabby" | "ginger" => CoatKind::Orange,
            _ => CoatKind::Black,
        }
    }

    pub fn palette(self) -> CoatPalette {
        match self {
            CoatKind::Black => CoatPalette {
                fur: [0x05, 0x05, 0x05],
                rim: [0x41, 0x41, 0x41],
                eye: [0xEA, 0xB7, 0x3C],
                lid: [0xEA, 0xB7, 0x3C],
                pupil: None,
                spin: [[255, 255, 255], [62, 62, 62]],
                stripe: None,
                mouth: [0xA3, 0x2A, 0x38],
                voice_rate: 1.06,
            },
            CoatKind::Orange => CoatPalette {
                fur: [0xEE, 0x8E, 0x35],
                rim: [0xB4, 0x52, 0x0F],
                eye: [0xFF, 0xF3, 0xD6],
                lid: [0x4A, 0x1F, 0x06],
                pupil: Some([0x1D, 0x0D, 0x04]),
                spin: [[255, 255, 255], [190, 92, 20]],
                stripe: Some([0xC5, 0x5F, 0x14]),
                mouth: [0x6B, 0x14, 0x20],
                voice_rate: 0.88,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CoatPalette {
    pub fur: [u8; 3],
    pub rim: [u8; 3],
    pub eye: [u8; 3],
    pub lid: [u8; 3],
    pub pupil: Option<[u8; 3]>,
    pub spin: [[u8; 3]; 2],
    pub stripe: Option<[u8; 3]>,
    pub mouth: [u8; 3],
    pub voice_rate: f32,
}

/// 3D vector in rig space (+X left, +Y up, +Z forward).
#[derive(Debug, Clone, Copy, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    #[allow(dead_code)]
    pub fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }

    #[inline]
    pub fn add_scaled(self, b: Self, s: f32) -> Self {
        Self::new(self.x + b.x * s, self.y + b.y * s, self.z + b.z * s)
    }

    #[inline]
    pub fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    pub fn dot(self, b: Self) -> f32 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    #[inline]
    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    #[inline]
    pub fn nrm(self, fallback: Self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            fallback
        }
    }

    #[inline]
    pub fn lerp(self, b: Self, t: f32) -> Self {
        Self::new(
            mix(self.x, b.x, t),
            mix(self.y, b.y, t),
            mix(self.z, b.z, t),
        )
    }

    #[inline]
    pub fn cross(self, b: Self) -> Self {
        Self::new(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    #[inline]
    pub fn bezier(a: Self, b: Self, c: Self, t: f32) -> Self {
        let k = 1.0 - t;
        let a2 = k * k;
        let b2 = 2.0 * k * t;
        let c2 = t * t;
        Self::new(
            a.x * a2 + b.x * b2 + c.x * c2,
            a.y * a2 + b.y * b2 + c.y * c2,
            a.z * a2 + b.z * b2 + c.z * c2,
        )
    }

    /// Rodrigues rotation of `self` around unit axis `axis` by `angle`.
    #[inline]
    pub fn rot_axis(self, axis: Self, angle: f32) -> Self {
        let c = angle.cos();
        let s = angle.sin();
        let d = self.dot(axis) * (1.0 - c);
        let cr = axis.cross(self);
        Self::new(
            self.x * c + cr.x * s + axis.x * d,
            self.y * c + cr.y * s + axis.y * d,
            self.z * c + cr.z * s + axis.z * d,
        )
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProjPt {
    pub x: f32,
    pub y: f32,
    pub depth: f32,
}

/// Exact orthographic 22-degree elevation projection (`dq`).
#[inline]
pub fn project(v: Vec3) -> ProjPt {
    ProjPt {
        x: v.x,
        y: v.z * SE - v.y * CE,
        depth: v.z * CE + v.y * SE,
    }
}

/// Root frame transform with squash-and-stretch and floor lift (`aq`).
#[derive(Debug, Clone, Copy)]
pub struct RootFrame {
    pub root_x: f32,
    pub root_y: f32,
    pub root_z: f32,
    pub pivot_y: f32,
    pub sq: f32,
    pub kx: f32,
    pub lift: f32,
    cy: f32,
    sy: f32,
    cp: f32,
    sp: f32,
    cr: f32,
    sr: f32,
}

impl RootFrame {
    pub fn new(root: &RootPose) -> Self {
        let sq = clamp(root.squash, 0.4, 2.0);
        let kx = 1.0 / sq.sqrt();
        Self {
            root_x: root.x,
            root_y: root.y,
            root_z: root.z,
            pivot_y: root.pivot_y,
            sq,
            kx,
            lift: 0.0,
            cy: root.yaw.cos(),
            sy: root.yaw.sin(),
            cp: root.pitch.cos(),
            sp: root.pitch.sin(),
            cr: root.roll.cos(),
            sr: root.roll.sin(),
        }
    }

    #[inline]
    fn rotate_xyz(&self, m: f32, w: f32, t: f32) -> Vec3 {
        let ma = m * self.cr - w * self.sr;
        let x = m * self.sr + w * self.cr;
        let b = x * self.cp - t * self.sp;
        let z = x * self.sp + t * self.cp;
        Vec3::new(ma * self.cy + z * self.sy, b, -ma * self.sy + z * self.cy)
    }

    #[inline]
    pub fn dir(&self, v: Vec3) -> Vec3 {
        self.rotate_xyz(v.x, v.y, v.z)
    }

    #[inline]
    pub fn vec(&self, v: Vec3) -> Vec3 {
        self.rotate_xyz(v.x * self.kx, v.y * self.sq, v.z * self.kx)
    }

    #[inline]
    pub fn pt(&self, v: Vec3) -> Vec3 {
        let w = self.rotate_xyz(v.x * self.kx, v.y * self.sq - self.pivot_y, v.z * self.kx);
        Vec3::new(
            w.x + self.root_x,
            w.y + self.pivot_y + self.root_y + self.lift,
            w.z + self.root_z,
        )
    }
}

/// Exact analytical 2-bone IK with soft reach stretch up to 1.7x (`YV`).
pub fn solve_ik(root: Vec3, target: Vec3, mut l1: f32, mut l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let mut a = target.sub(root);
    let mut dist = a.len();
    let max_no_stretch = (l1 + l2) * 0.985;
    let mut paw = target;
    if dist > max_no_stretch {
        let scale = (dist / max_no_stretch).min(1.7);
        l1 *= scale;
        l2 *= scale;
        if dist > max_no_stretch * 1.7 {
            paw = root.add_scaled(a, max_no_stretch * 1.7 / dist);
            a = paw.sub(root);
            dist = max_no_stretch * 1.7;
        }
    }
    let dir = a.nrm(Vec3::new(0.0, -1.0, 0.0));
    let s = dist.max((l1 - l2).abs() + 0.5);
    let mut g = pole.add_scaled(dir, -pole.dot(dir));
    if g.len() < 0.05 {
        g = Vec3::new(0.0, 1.0, 0.0).add_scaled(dir, -dir.y);
    }
    g = g.nrm(Vec3::new(0.0, 1.0, 0.0));
    let m = clamp((l1 * l1 - l2 * l2 + s * s) / (2.0 * s), -l1, l1);
    let w = (l1 * l1 - m * m).max(0.0).sqrt();
    let knee = root.add_scaled(dir, m).add_scaled(g, w);
    (knee, paw)
}

#[derive(Debug, Clone, Copy)]
pub struct EarSlice {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub hw: f32,
    pub th: f32,
    pub a: f32,
    pub b: f32,
}

#[inline]
fn ear_profile(y: f32, r: f32, p: f32) -> f32 {
    let u = (y / 34.0).min(1.0);
    r * (1.0 - (1.0 - u).powf(p)).powf(0.86)
}

/// Exact sculpted 3D cat ear slice at distance `y` down from tip (`LA`).
pub fn ear_slice(side: f32, ear: EarPose, y: f32) -> EarSlice {
    let o = 1.0 + ear_profile(y, 10.4, 1.9);
    let i = 1.0 + ear_profile(y, 12.5, 1.6);
    let th = 1.0 + ear_profile(y, 9.5, 1.5);
    let k = smoothstep(-34.0, -10.0, -y);
    let ax = EAR_TIP_X + (o - i) * 0.5;
    let ay = EAR_TIP_Y - y;
    let az = EAR_TIP_Z + 0.06 * y;
    let g = 15.0;
    let e = 13.0;
    let s = -2.0;
    let pitch = -ear.pitch * k;
    let splay = -ear.splay * k;
    let mut wx = ax - g;
    let mut ty = ay - e;
    let mut mz = az - s;

    let cp = pitch.cos();
    let sp = pitch.sin();
    let ny = ty * cp - mz * sp;
    mz = ty * sp + mz * cp;
    ty = ny;

    let cs = splay.cos();
    let ss = splay.sin();
    let nx = wx * cs - ty * ss;
    ty = wx * ss + ty * cs;
    wx = nx;

    EarSlice {
        x: side * (g + wx),
        y: e + ty,
        z: s + mz,
        hw: (o + i) * 0.5,
        th,
        a: pitch,
        b: side * splay,
    }
}

#[inline]
pub fn tail_radius(idx_f: f32) -> f32 {
    mix(TAIL_R0, TAIL_R1, (idx_f / TAIL_N as f32).powf(0.9))
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct SolvedLeg {
    pub hip: Vec3,
    pub knee: Vec3,
    pub paw: Vec3,
    pub foot: Vec3,
    pub toe: Vec3,
    pub dir: Vec3,
    pub side: f32,
    pub front: bool,
    pub floor: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct SolvedEar {
    pub base: Vec3,
    pub tip: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct HeadAxes {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

/// Full solved 3D cat skeleton (`fA(e)` in reference).
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SolvedSkeleton {
    pub root: Vec3,
    pub pelvis: Vec3,
    pub spine: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    pub head: Vec3,
    pub ear_l: SolvedEar,
    pub ear_r: SolvedEar,
    pub legs: [SolvedLeg; 4], // [FL, FR, BL, BR]
    pub tail: [Vec3; TAIL_N + 1],
    pub head_axes: HeadAxes,
    // Internal metadata (`_`)
    pub frame: RootFrame,
    pub mid: Vec3,
    pub neck_ctl: Vec3,
    pub back: Vec3,
    pub up: f32,
    pub spine_len: f32,
}

impl SolvedSkeleton {
    #[inline]
    pub fn head_pt(&self, lx: f32, ly: f32, lz: f32) -> Vec3 {
        let d = self.head_axes.x;
        let u = self.head_axes.y;
        let k = self.head_axes.z;
        Vec3::new(
            self.head.x + d.x * lx + u.x * ly + k.x * lz,
            self.head.y + d.y * lx + u.y * ly + k.y * lz,
            self.head.z + d.z * lx + u.z * ly + k.z * lz,
        )
    }

    pub fn solve(pose: &Pose) -> Self {
        let mut frame = RootFrame::new(&pose.root);
        let f_loc = Vec3::new(pose.pelvis.x, pose.pelvis.y, pose.pelvis.z);
        let k_loc = Vec3::new(pose.chest.x, pose.chest.y, pose.chest.z);
        let a_vec = k_loc.sub(f_loc);
        let i_dir = a_vec.nrm(Vec3::new(0.0, 0.0, 1.0));
        let spine_len = a_vec.len();
        let up = smoothstep(0.05, 0.85, i_dir.y);
        let e_fwd = Vec3::new(a_vec.x, 0.0, a_vec.z.max(-6.0) + 9.0 + 6.0 * up)
            .nrm(Vec3::new(0.0, 0.0, 1.0));
        let s_left = Vec3::new(e_fwd.z, 0.0, -e_fwd.x);

        let socket = |base: Vec3, side: f32, lat: f32, drop: f32, fwd: f32, roll: f32| -> Vec3 {
            let cr = roll.cos();
            let sr = roll.sin();
            let kv = side * lat;
            let uv = -drop;
            let fv = kv * cr - uv * sr;
            let gv = kv * sr + uv * cr;
            Vec3::new(base.x, base.y + gv, base.z)
                .add_scaled(s_left, fv)
                .add_scaled(e_fwd, fwd)
        };

        let mut back_loc = Vec3::new(-e_fwd.x * up, 1.0 - up, -e_fwd.z * up);
        back_loc = back_loc
            .add_scaled(i_dir, -back_loc.dot(i_dir))
            .nrm(Vec3::new(0.0, 1.0, 0.0));
        let arch = clamp(1.5 + (28.0 - spine_len) * 0.35, -2.0, 7.0);
        let mid_loc = f_loc.lerp(k_loc, 0.5).add_scaled(back_loc, arch);

        let floor_pen = 8.0 - (frame.pt(f_loc).y - pose.root.y).min(frame.pt(k_loc).y - pose.root.y);
        frame.lift = floor_pen.max(0.0);

        // Head local orientation -> world axes
        let h = pose.head;
        let (cy, sy) = (h.yaw.cos(), h.yaw.sin());
        let (cp, sp) = (h.pitch.cos(), h.pitch.sin());
        let (cr, sr) = (h.roll.cos(), h.roll.sin());
        let head_rot = |lx: f32, ly: f32, lz: f32| -> Vec3 {
            let pa = lx * cr - ly * sr;
            let cq = lx * sr + ly * cr;
            let dq = cq * cp - lz * sp;
            let nq = cq * sp + lz * cp;
            Vec3::new(pa * cy + nq * sy, dq, -pa * sy + nq * cy)
        };

        let d_ax = frame.vec(head_rot(HEAD_SCALE, 0.0, 0.0));
        let u_ax = frame.vec(head_rot(0.0, HEAD_SCALE, 0.0));
        let k_ax = frame.vec(head_rot(0.0, 0.0, HEAD_SCALE));
        let mut head_world = frame.pt(k_loc.lerp(Vec3::new(h.x, h.y, h.z), HEAD_PULL));
        let skull_y_ext = ((d_ax.y * SKULL[0]).powi(2)
            + (u_ax.y * SKULL[1]).powi(2)
            + (k_ax.y * SKULL[2]).powi(2))
        .sqrt();
        head_world.y += (skull_y_ext - (head_world.y - pose.root.y)).max(0.0);

        let hp = |lx: f32, ly: f32, lz: f32| -> Vec3 {
            Vec3::new(
                head_world.x + d_ax.x * lx + u_ax.x * ly + k_ax.x * lz,
                head_world.y + d_ax.y * lx + u_ax.y * ly + k_ax.y * lz,
                head_world.z + d_ax.z * lx + u_ax.z * ly + k_ax.z * lz,
            )
        };

        // 4 legs with 2-bone IK + foot alignment
        let solve_leg = |side: f32, front: bool, lp: LegPose| -> SolvedLeg {
            let hip_loc = if front {
                socket(k_loc, side, 8.6, 5.0 + up, 1.0 + 9.5 * up, pose.chest.roll)
            } else {
                socket(
                    f_loc,
                    side,
                    9.2 + 2.0 * up,
                    5.0 - 4.0 * up,
                    2.5 * up,
                    pose.pelvis.roll,
                )
            };
            let dq = smoothstep(4.0, 16.0, lp.y);
            let nq = clamp(lp.curl, 0.0, 1.0);
            let rv = Vec3::new(0.1 * side, 0.0, 1.0)
                .add_scaled(e_fwd, 0.6)
                .nrm(Vec3::new(0.0, 0.0, 1.0));
            let kv = Vec3::new(lp.x, lp.y + 4.6, lp.z);
            let uv = kv.sub(hip_loc).nrm(Vec3::new(0.0, -1.0, 0.0));
            let fv = uv.cross(s_left);
            let gv = if front { -1.0 } else { 1.0 };
            let s_dot = uv.dot(s_left);
            let pole = fv
                .scale(gv)
                .add_scaled(
                    if front {
                        Vec3::new(0.0, 1.0, 0.0)
                    } else {
                        e_fwd
                    },
                    0.7 * gv * s_dot * s_dot,
                )
                .add_scaled(s_left, 0.28 * side);

            let (knee_loc, paw_loc) = if front {
                solve_ik(hip_loc, kv, UPPER_LEN, FORE_LEN, pole)
            } else {
                solve_ik(hip_loc, kv, THIGH_LEN, SHIN_LEN, pole)
            };
            let lv = paw_loc
                .sub(knee_loc)
                .nrm(Vec3::new(0.0, -1.0, 0.0))
                .add_scaled(e_fwd, if front { 0.9 } else { 0.0 })
                .nrm(Vec3::new(0.0, -1.0, 0.0));
            let mut foot_dir = rv.lerp(lv, dq * 0.85).nrm(rv);
            foot_dir = foot_dir
                .lerp(Vec3::new(0.0, -1.0, -0.25), nq * 0.8)
                .nrm(rv);
            let mut tv = paw_loc.add_scaled(foot_dir, 1.8);
            tv.y -= 0.2;
            SolvedLeg {
                hip: frame.pt(hip_loc),
                knee: frame.pt(knee_loc),
                paw: frame.pt(paw_loc),
                foot: frame.pt(tv),
                toe: frame.pt(tv.add_scaled(foot_dir, 6.5)),
                dir: foot_dir,
                side,
                front,
                floor: frame.pt(Vec3::new(lp.x, lp.y, lp.z)),
            }
        };

        let legs = [
            solve_leg(1.0, true, pose.leg_fl),
            solve_leg(-1.0, true, pose.leg_fr),
            solve_leg(1.0, false, pose.leg_bl),
            solve_leg(-1.0, false, pose.leg_br),
        ];

        // 12-segment procedural whip tail with analytic ground contact sliding
        let tp = pose.tail;
        let seg_len = TAIL_LEN / TAIL_N as f32;
        let cl = tp.lift.cos();
        let sl = tp.lift.sin();
        let mut t_dir = Vec3::new(-e_fwd.x * cl, sl, -e_fwd.z * cl);
        let mut t_up = Vec3::new(e_fwd.x * sl, cl, e_fwd.z * sl);
        t_dir = t_dir.rot_axis(Vec3::new(0.0, 1.0, 0.0), -tp.side);
        t_up = t_up.rot_axis(Vec3::new(0.0, 1.0, 0.0), -tp.side);
        let base_loc = f_loc
            .add_scaled(i_dir, -9.0 - up)
            .add_scaled(e_fwd, -3.0 - 7.0 * up)
            .add_scaled(back_loc, 3.0 * (1.0 - up));
        t_dir = frame.dir(t_dir);
        t_up = frame.dir(t_up);

        let mut tail = [Vec3::ZERO; TAIL_N + 1];
        tail[0] = frame.pt(base_loc);
        let root_y = pose.root.y;
        let ground_w = clamp(tp.ground, 0.0, 1.0);
        if ground_w > 0.0 {
            let r0 = tail_radius(0.0);
            tail[0].y = tail[0].y.max(mix(tail[0].y, root_y + r0, ground_w));
        }

        let mut prev_wave = 0.0f32;
        let (mut cq_x, mut cq_z) = {
            let nq = frame.dir(Vec3::new(-e_fwd.x, 0.0, -e_fwd.z).rot_axis(
                Vec3::new(0.0, 1.0, 0.0),
                -tp.side,
            ));
            let h = nq.x.hypot(nq.z);
            if h > 0.05 {
                (nq.x / h, nq.z / h)
            } else {
                (0.0, 1.0)
            }
        };

        for nq in 1..=TAIL_N {
            let side_ax = t_up.cross(t_dir);
            let u = nq as f32 / TAIL_N as f32;
            let wave_ang = tp.wave * (tp.phase - 3.6 * u).sin() * (0.15 + 0.85 * u);
            let d_side = tp.curl_side / TAIL_N as f32 + (wave_ang - prev_wave);
            let d_up = tp.curl_up / TAIL_N as f32;
            prev_wave = wave_ang;

            let n_dir = t_dir
                .add_scaled(side_ax, -clamp(d_side, -1.2, 1.2).tan())
                .nrm(t_dir);
            let cu = d_up.cos();
            let su = d_up.sin();
            let rv = n_dir.scale(cu).add_scaled(t_up, su);
            t_up = t_up
                .add_scaled(n_dir, -su / cu.max(0.2))
                .nrm(Vec3::new(0.0, 1.0, 0.0));
            t_dir = rv.nrm(n_dir);
            t_up = t_up
                .add_scaled(t_dir, -t_up.dot(t_dir))
                .nrm(Vec3::new(0.0, 1.0, 0.0));

            let prev_pt = tail[nq - 1];
            let mut next_pt = prev_pt.add_scaled(t_dir, seg_len);
            let min_y = root_y + tail_radius(nq as f32);
            if ground_w > 0.0 && next_pt.y < min_y {
                let raw_pt = next_pt;
                let raw_up = t_up;
                let pen = ((min_y - next_pt.y) / seg_len).min(1.0);
                let target_y = mix(next_pt.y, min_y, ground_w);
                let dy = clamp(target_y - prev_pt.y, -seg_len, seg_len);
                let horiz = (seg_len * seg_len - dy * dy).max(0.05).sqrt();
                let push = (0.45 - (t_dir.x * cq_x + t_dir.z * cq_z)).max(0.0);
                let mut zx = t_dir.x + cq_x * push;
                let mut zz = t_dir.z + cq_z * push;
                let jv = zx.hypot(zz).max(1e-6);
                zx /= jv;
                zz /= jv;
                next_pt = Vec3::new(prev_pt.x + zx * horiz, target_y, prev_pt.z + zz * horiz);
                t_dir = next_pt.sub(prev_pt).nrm(t_dir);
                t_up = t_up.add_scaled(Vec3::new(0.0, 1.0, 0.0), 3.0 * pen * ground_w);
                t_up = t_up
                    .add_scaled(t_dir, -t_up.dot(t_dir))
                    .nrm(Vec3::new(0.0, 1.0, 0.0));
                if ground_w < 1.0 {
                    next_pt = raw_pt.lerp(next_pt, ground_w);
                    t_dir = next_pt.sub(prev_pt).nrm(t_dir);
                    t_up = raw_up.lerp(t_up, ground_w);
                    t_up = t_up.add_scaled(t_dir, -t_up.dot(t_dir)).nrm(raw_up);
                }
            }
            let gv = t_dir.x.hypot(t_dir.z);
            let dv = cq_x * (1.0 - gv) + t_dir.x;
            let kv = cq_z * (1.0 - gv) + t_dir.z;
            let lv = dv.hypot(kv).max(1e-6);
            cq_x = dv / lv;
            cq_z = kv / lv;
            tail[nq] = next_pt;
        }

        let pelvis = frame.pt(f_loc);
        let chest = frame.pt(k_loc);
        let mid_world = frame.pt(mid_loc);
        let spine = frame.pt(f_loc.lerp(k_loc, 0.5).lerp(mid_loc, 0.5));
        let neck_ctl_loc = k_loc.add_scaled(i_dir, 6.0);
        let neck_ctl = frame.pt(neck_ctl_loc);
        let neck = neck_ctl.lerp(head_world, 0.45);

        let solve_ear = |side: f32, ep: EarPose| -> SolvedEar {
            let tip_s = ear_slice(side, ep, 0.0);
            let base_s = ear_slice(side, ep, EAR_H);
            SolvedEar {
                base: hp(base_s.x, base_s.y, base_s.z),
                tip: hp(tip_s.x, tip_s.y, tip_s.z),
            }
        };

        Self {
            root: Vec3::new(pose.root.x, pose.root.y, pose.root.z),
            pelvis,
            spine,
            chest,
            neck,
            head: head_world,
            ear_l: solve_ear(1.0, pose.ear_l),
            ear_r: solve_ear(-1.0, pose.ear_r),
            legs,
            tail,
            head_axes: HeadAxes {
                x: d_ax,
                y: u_ax,
                z: k_ax,
            },
            frame,
            mid: mid_world,
            neck_ctl,
            back: frame.dir(back_loc),
            up,
            spine_len,
        }
    }
}
