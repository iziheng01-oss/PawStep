use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::pose::{clamp, mix, smoothstep, Pose, TAU};
use crate::rig::{
    ear_slice, project, tail_radius, CoatKind, CoatPalette, ProjPt, SolvedSkeleton, Vec3,
    BODY_BACK_0, BODY_BACK_1, BODY_CHEST, BODY_FOOT, BODY_FRONT, BODY_MID, BODY_NECK, BODY_PAW,
    BODY_PELVIS, CE, COL_AMBER, COL_GREY, COL_INK, COL_STICKER, COL_TONGUE, EAR_H, EAR_MELT,
    EYE_AZ, EYE_EL, EYE_R, EYE_W, HEAD_SCALE, OUTLINE_ISO, SE, SKULL, SPIN_EL, SPIN_R, SPOKE_L,
    SPOKE_W, TAIL_N,
};

/// Logical rig canvas dimensions (plenty of headroom so MEOW bubble, stars, Zzz, ripples never clip).
pub const CANVAS_W: f32 = 240.0;
pub const CANVAS_H: f32 = 244.0;
pub const ANCHOR_X: f32 = 120.0;
pub const ANCHOR_Y: f32 = 170.0;

const MAX_ELL: usize = 150;
const SUP_N: usize = 48;
const PART_BODY: u8 = 0;
const PART_TAIL: u8 = 5;
const PART_SKULL: u8 = 6;
const PART_EAR_L: u8 = 7;
const PART_EAR_R: u8 = 8;

const SDF_PAD: f64 = 7.0;
const SDF_INF: f32 = 30.0;
const SH_LX: f64 = 0.34;
const SH_LZ: f64 = 0.13;
const SH_EA: f64 = 34.0;

#[derive(Debug, Clone, Copy)]
pub struct ClickRipple {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, Copy)]
struct GroupRange {
    part: u8,
    a: usize,
    b: usize,
    rim: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct DrawOpts {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub coat: CoatKind,
    pub shadow: bool,
    pub outline: bool,
    pub rim: bool,
    pub fx: bool,
    pub debug: bool,
    pub view: Option<[f32; 4]>,
}

impl Default for DrawOpts {
    fn default() -> Self {
        Self {
            x: ANCHOR_X,
            y: ANCHOR_Y,
            scale: 1.0,
            coat: CoatKind::Black,
            shadow: true,
            outline: true,
            rim: true,
            fx: true,
            debug: false,
            view: None,
        }
    }
}

/// Reusable 3D Ellipsoid SDF + Marching Squares renderer (zero hot-loop heap churn).
pub struct CatRenderer {
    // 48-direction unit circle LUT
    cos_lut: [f64; SUP_N],
    sin_lut: [f64; SUP_N],

    // Ellipsoid SoA buffers (`MAX_ELL`)
    count: usize,
    groups: Vec<GroupRange>,
    chest_at: usize,
    part: [u8; MAX_ELL],
    mq_y: [f64; MAX_ELL],
    mx: [f64; MAX_ELL],
    my: [f64; MAX_ELL],
    md: [f64; MAX_ELL],
    vq: [f64; MAX_ELL],
    pq: [f64; MAX_ELL],
    c_xx: [f64; MAX_ELL],
    c_xy: [f64; MAX_ELL],
    c_yy: [f64; MAX_ELL],
    inv_xx: [f64; MAX_ELL],
    inv_xy: [f64; MAX_ELL],
    inv_yy: [f64; MAX_ELL],
    dz_x: [f64; MAX_ELL],
    dz_y: [f64; MAX_ELL],
    dz_var: [f64; MAX_ELL],
    sh_x: [f64; MAX_ELL],
    sh_z: [f64; MAX_ELL],
    sh_xx: [f64; MAX_ELL],
    sh_xz: [f64; MAX_ELL],
    sh_zz: [f64; MAX_ELL],
    sh_rad: [f64; MAX_ELL],

    // Support tables (`MAX_ELL * SUP_N`)
    sup_x: Vec<f64>,
    sup_y: Vec<f64>,
    sup_h: Vec<f64>,
    sup_m: Vec<f64>,

    // SDF Grid buffers
    gw: usize,
    gh: usize,
    gx0: f64,
    gy0: f64,
    gstep: f64,
    cap: usize,
    part_sdf: [Vec<f32>; 9],
    ya_sdf: Vec<f32>,
    ta_sdf: Vec<f32>,
    blur_tmp: Vec<f32>,
    ms_next: Vec<i32>,
}

impl Default for CatRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl CatRenderer {
    pub fn new() -> Self {
        let mut cos_lut = [0.0f64; SUP_N];
        let mut sin_lut = [0.0f64; SUP_N];
        let tau64 = std::f64::consts::TAU;
        for i in 0..SUP_N {
            let a = (i as f64 / SUP_N as f64) * tau64;
            cos_lut[i] = a.cos();
            sin_lut[i] = a.sin();
        }
        Self {
            cos_lut,
            sin_lut,
            count: 0,
            groups: Vec::with_capacity(16),
            chest_at: 0,
            part: [0; MAX_ELL],
            mq_y: [0.0; MAX_ELL],
            mx: [0.0; MAX_ELL],
            my: [0.0; MAX_ELL],
            md: [0.0; MAX_ELL],
            vq: [0.0; MAX_ELL],
            pq: [0.0; MAX_ELL],
            c_xx: [0.0; MAX_ELL],
            c_xy: [0.0; MAX_ELL],
            c_yy: [0.0; MAX_ELL],
            inv_xx: [0.0; MAX_ELL],
            inv_xy: [0.0; MAX_ELL],
            inv_yy: [0.0; MAX_ELL],
            dz_x: [0.0; MAX_ELL],
            dz_y: [0.0; MAX_ELL],
            dz_var: [0.0; MAX_ELL],
            sh_x: [0.0; MAX_ELL],
            sh_z: [0.0; MAX_ELL],
            sh_xx: [0.0; MAX_ELL],
            sh_xz: [0.0; MAX_ELL],
            sh_zz: [0.0; MAX_ELL],
            sh_rad: [0.0; MAX_ELL],
            sup_x: vec![0.0; MAX_ELL * SUP_N],
            sup_y: vec![0.0; MAX_ELL * SUP_N],
            sup_h: vec![0.0; MAX_ELL * SUP_N],
            sup_m: vec![0.0; MAX_ELL * SUP_N],
            gw: 0,
            gh: 0,
            gx0: 0.0,
            gy0: 0.0,
            gstep: 1.0,
            cap: 0,
            part_sdf: std::array::from_fn(|_| Vec::new()),
            ya_sdf: Vec::new(),
            ta_sdf: Vec::new(),
            blur_tmp: Vec::new(),
            ms_next: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_ellipsoid(
        &mut self,
        part: u8,
        r: Vec3,
        mut y_xx: f64,
        mut f_xy: f64,
        mut k_xz: f64,
        mut a_yy: f64,
        mut i_yz: f64,
        mut h_zz: f64,
        floor_y: Option<f32>,
    ) -> usize {
        debug_assert!(self.count < MAX_ELL);
        let idx = self.count;
        self.count += 1;

        if let Some(fy) = floor_y {
            let m = a_yy.max(1e-9).sqrt();
            let p = r.y as f64 - fy as f64;
            if p < m {
                let j = (p / m).max(0.3);
                let u = j.powf(-0.22);
                f_xy *= j * u;
                i_yz *= j * u;
                a_yy *= j * j;
                y_xx *= u * u;
                k_xz *= u * u;
                h_zz *= u * u;
            }
        }

        let se = SE as f64;
        let ce = CE as f64;
        let rx = r.x as f64;
        let ry = r.y as f64;
        let rz = r.z as f64;

        self.part[idx] = part;
        self.mq_y[idx] = ry;
        self.mx[idx] = rx;
        self.my[idx] = rz * se - ry * ce;
        self.md[idx] = rz * ce + ry * se;

        let s = y_xx;
        let g = k_xz * se - f_xy * ce;
        let m = h_zz * se * se - 2.0 * i_yz * se * ce + a_yy * ce * ce;
        let w = k_xz * ce + f_xy * se;
        let t = h_zz * se * ce + i_yz * (se * se - ce * ce) - a_yy * se * ce;
        let ma = h_zz * ce * ce + 2.0 * i_yz * se * ce + a_yy * se * se;

        self.c_xx[idx] = s;
        self.c_xy[idx] = g;
        self.c_yy[idx] = m;

        let det = (s * m - g * g).max(1e-6);
        let ixx = m / det;
        let ixy = -g / det;
        let iyy = s / det;
        self.inv_xx[idx] = ixx;
        self.inv_xy[idx] = ixy;
        self.inv_yy[idx] = iyy;

        let dzx = ixx * w + ixy * t;
        let dzy = ixy * w + iyy * t;
        self.dz_x[idx] = dzx;
        self.dz_y[idx] = dzy;
        self.dz_var[idx] = (ma - (dzx * w + dzy * t)).max(0.0);
        self.vq[idx] = s + m;
        self.pq[idx] = ((s + m) * 0.5).max(0.0).sqrt();

        let b = (-ry.max(0.0) / SH_EA).exp();
        let lx = SH_LX * b;
        let lz = SH_LZ * b;
        let q = SH_EA * (1.0 - b);
        self.sh_x[idx] = rx + SH_LX * q;
        self.sh_z[idx] = rz + SH_LZ * q;
        let sxx = y_xx + 2.0 * lx * f_xy + lx * lx * a_yy;
        let sxz = k_xz + lx * i_yz + lz * f_xy + lx * lz * a_yy;
        let szz = h_zz + 2.0 * lz * i_yz + lz * lz * a_yy;
        self.sh_xx[idx] = sxx;
        self.sh_xz[idx] = sxz;
        self.sh_zz[idx] = szz;

        let mid = (sxx + szz) * 0.5;
        let rad = ((sxx - szz) * 0.5).hypot(sxz);
        self.sh_rad[idx] = (if part >= PART_EAR_L { mid + rad } else { mid - rad })
            .max(0.0)
            .sqrt();
        idx
    }

    fn build_ellipsoids(&mut self, skel: &SolvedSkeleton, pose: &Pose, hi: bool) {
        self.count = 0;
        self.groups.clear();

        let frame = &skel.frame;
        let up = skel.up;
        let root_y = pose.root.y;

        let hx = frame.vec(Vec3::new(1.0, 0.0, 0.0));
        let hy = frame.vec(Vec3::new(0.0, 1.0, 0.0));
        let hz = frame.vec(Vec3::new(0.0, 0.0, 1.0));
        let m_xx = (hx.x * hx.x + hy.x * hy.x + hz.x * hz.x) as f64;
        let m_xy = (hx.x * hx.y + hy.x * hy.y + hz.x * hz.y) as f64;
        let m_xz = (hx.x * hx.z + hy.x * hy.z + hz.x * hz.z) as f64;
        let m_yy = (hx.y * hx.y + hy.y * hy.y + hz.y * hz.y) as f64;
        let m_yz = (hx.y * hx.z + hy.y * hy.z + hz.y * hz.z) as f64;
        let m_zz = (hx.z * hx.z + hy.z * hy.z + hz.z * hz.z) as f64;

        let push_sphere = |this: &mut Self, part: u8, pos: Vec3, rad: f32, floor: Option<f32>| {
            let r2 = (rad as f64) * (rad as f64);
            this.push_ellipsoid(
                part,
                pos,
                m_xx * r2,
                m_xy * r2,
                m_xz * r2,
                m_yy * r2,
                m_yz * r2,
                m_zz * r2,
                floor,
            );
        };

        // 1. Body spine + neck (`PART_BODY`)
        let b0 = self.count;
        let vol = clamp((28.0 / skel.spine_len.max(8.0)).powf(0.25), 0.93, 1.13);
        let r_pelvis = mix(BODY_PELVIS[0], BODY_PELVIS[1], up) * vol;
        let r_mid = mix(BODY_MID[0], BODY_MID[1], up) * vol;
        let r_chest = mix(BODY_CHEST[0], BODY_CHEST[1], up) * vol;
        let r_neck = mix(BODY_NECK[0], BODY_NECK[1], up);
        let u_steps = if hi { 10 } else { 5 };
        let d_steps = if hi { 8 } else { 3 };
        for i in 0..=u_steps {
            let t = i as f32 / u_steps as f32;
            let rad = (1.0 - t) * (1.0 - t) * r_pelvis
                + 2.0 * t * (1.0 - t) * r_mid
                + t * t * r_chest;
            let pos = Vec3::bezier(skel.pelvis, skel.mid, skel.chest, t);
            push_sphere(self, PART_BODY, pos, rad, Some(root_y));
        }
        for i in 1..=d_steps {
            let t = i as f32 / d_steps as f32;
            let rad = mix(r_chest, r_neck, t.sqrt());
            let pos = Vec3::bezier(skel.chest, skel.neck_ctl, skel.head, t);
            push_sphere(self, PART_BODY, pos, rad, Some(root_y));
        }
        self.groups.push(GroupRange {
            part: PART_BODY,
            a: b0,
            b: self.count - 1,
            rim: 0,
        });
        self.chest_at = b0 + u_steps;

        // 2. 4 legs (`1..=4`, `rim = 1`)
        for (idx, leg) in skel.legs.iter().enumerate() {
            let part = 1 + idx as u8;
            let start = self.count;
            let anchor = leg
                .hip
                .lerp(if leg.front { skel.chest } else { skel.pelvis }, 0.22);
            let knee_ctl = Vec3::new(
                leg.knee.x * 1.7 - (leg.hip.x + leg.paw.x) * 0.35,
                leg.knee.y * 1.7 - (leg.hip.y + leg.paw.y) * 0.35,
                leg.knee.z * 1.7 - (leg.hip.z + leg.paw.z) * 0.35,
            );
            let r0 = if leg.front {
                BODY_FRONT[0]
            } else {
                mix(BODY_BACK_0[0], BODY_BACK_0[1], up)
            };
            let r1 = if leg.front {
                BODY_FRONT[1]
            } else {
                mix(BODY_BACK_1[0], BODY_BACK_1[1], up)
            };
            let r2 = BODY_PAW;
            let segs = if hi { 8 } else { 4 };
            for i in 0..=segs {
                let t = i as f32 / segs as f32;
                let rad = (1.0 - t) * (1.0 - t) * r0 + 2.0 * t * (1.0 - t) * r1 + t * t * r2;
                let pos = Vec3::bezier(anchor, knee_ctl, leg.paw, t);
                push_sphere(self, part, pos, rad, Some(root_y));
            }
            // Oriented foot ellipsoid
            let ia = frame.vec(leg.dir);
            let na = (BODY_FOOT[0] as f64).powi(2);
            let sa = (BODY_FOOT[1] as f64).powi(2) - na;
            let cq = Vec3::new(0.0, 1.0, 0.0)
                .cross(leg.dir)
                .nrm(Vec3::new(1.0, 0.0, 0.0));
            let va = frame.vec(cq);
            let sq = (BODY_FOOT[2] as f64).powi(2) - na;
            let (ix, iy, iz) = (ia.x as f64, ia.y as f64, ia.z as f64);
            let (vx, vy, vz) = (va.x as f64, va.y as f64, va.z as f64);
            self.push_ellipsoid(
                part,
                leg.foot,
                m_xx * na + ix * ix * sa + vx * vx * sq,
                m_xy * na + ix * iy * sa + vx * vy * sq,
                m_xz * na + ix * iz * sa + vx * vz * sq,
                m_yy * na + iy * iy * sa + vy * vy * sq,
                m_yz * na + iy * iz * sa + vy * vz * sq,
                m_zz * na + iz * iz * sa + vz * vz * sq,
                Some(root_y),
            );
            self.groups.push(GroupRange {
                part,
                a: start,
                b: self.count - 1,
                rim: 1,
            });
        }

        // 3. 12-segment tail (`PART_TAIL = 5`, `rim = 1`)
        let b_tail = self.count;
        for q in 0..=TAIL_N {
            push_sphere(self, PART_TAIL, skel.tail[q], tail_radius(q as f32), None);
            if hi && q < TAIL_N {
                let p0 = skel.tail[q.saturating_sub(1)];
                let p1 = skel.tail[q];
                let p2 = skel.tail[q + 1];
                let p3 = skel.tail[(q + 2).min(TAIL_N)];
                let mid = Vec3::new(
                    (9.0 * (p1.x + p2.x) - p0.x - p3.x) / 16.0,
                    (9.0 * (p1.y + p2.y) - p0.y - p3.y) / 16.0,
                    (9.0 * (p1.z + p2.z) - p0.z - p3.z) / 16.0,
                );
                push_sphere(self, PART_TAIL, mid, tail_radius(q as f32 + 0.5), None);
            }
        }
        self.groups.push(GroupRange {
            part: PART_TAIL,
            a: b_tail,
            b: self.count - 1,
            rim: 1,
        });

        // Helper for arbitrary oriented ellipsoid
        let push_oriented = |this: &mut Self,
                             part: u8,
                             pos: Vec3,
                             ax0: Vec3,
                             ax1: Vec3,
                             ax2: Vec3,
                             r0: f32,
                             r1: f32,
                             r2: f32| {
            let x0 = (r0 as f64) * (r0 as f64);
            let x1 = (r1 as f64) * (r1 as f64);
            let x2 = (r2 as f64) * (r2 as f64);
            let (a0x, a0y, a0z) = (ax0.x as f64, ax0.y as f64, ax0.z as f64);
            let (a1x, a1y, a1z) = (ax1.x as f64, ax1.y as f64, ax1.z as f64);
            let (a2x, a2y, a2z) = (ax2.x as f64, ax2.y as f64, ax2.z as f64);
            this.push_ellipsoid(
                part,
                pos,
                a0x * a0x * x0 + a1x * a1x * x1 + a2x * a2x * x2,
                a0x * a0y * x0 + a1x * a1y * x1 + a2x * a2y * x2,
                a0x * a0z * x0 + a1x * a1z * x1 + a2x * a2z * x2,
                a0y * a0y * x0 + a1y * a1y * x1 + a2y * a2y * x2,
                a0y * a0z * x0 + a1y * a1z * x1 + a2y * a2z * x2,
                a0z * a0z * x0 + a1z * a1z * x1 + a2z * a2z * x2,
                None,
            );
        };

        // 4. Skull (`PART_SKULL = 6`, `rim = 2`)
        let v = skel.head_axes.x;
        let o = skel.head_axes.y;
        let oa = skel.head_axes.z;
        let b_skull = self.count;
        push_oriented(
            self,
            PART_SKULL,
            skel.head,
            v,
            o,
            oa,
            SKULL[0],
            SKULL[1],
            SKULL[2],
        );
        self.groups.push(GroupRange {
            part: PART_SKULL,
            a: b_skull,
            b: self.count - 1,
            rim: 2,
        });

        // 5. Left & right sculpted 3D cat ears (`PART_EAR_L = 7`, `PART_EAR_R = 8`, `rim = 3`)
        for &(part, side, ear_pose) in &[
            (PART_EAR_L, 1.0f32, pose.ear_l),
            (PART_EAR_R, -1.0f32, pose.ear_r),
        ] {
            let b_ear = self.count;
            let slices = if hi { 12 } else { 6 };
            for d in 0..slices {
                let ba = d as f32 / (slices - 1) as f32;
                let wa = EAR_H * (0.4 * ba + 0.6 * ba * ba);
                let sl = ear_slice(side, ear_pose, wa);
                let (ca, sa) = (sl.a.cos(), sl.a.sin());
                let (cb, sb) = (sl.b.cos(), sl.b.sin());
                let rot_ax = |sx: f32, sy: f32, sz: f32| -> Vec3 {
                    let pv = sy * ca - sz * sa;
                    let ev = sy * sa + sz * ca;
                    let nq = sx * cb - pv * sb;
                    let xa = sx * sb + pv * cb;
                    Vec3::new(
                        v.x * nq + o.x * xa + oa.x * ev,
                        v.y * nq + o.y * xa + oa.y * ev,
                        v.z * nq + o.z * xa + oa.z * ev,
                    )
                };
                push_oriented(
                    self,
                    part,
                    skel.head_pt(sl.x, sl.y, sl.z),
                    rot_ax(1.0, 0.0, 0.0),
                    rot_ax(0.0, 1.0, 0.0),
                    rot_ax(0.0, 0.0, 1.0),
                    sl.hw,
                    1.0 + 0.03 * wa,
                    sl.th,
                );
            }
            self.groups.push(GroupRange {
                part,
                a: b_ear,
                b: self.count - 1,
                rim: 3,
            });
            // Seamless inner ear-base to skull capsule (`rim = 0`)
            let bridge_a = self.count - 1;
            push_oriented(
                self,
                PART_SKULL,
                skel.head,
                v,
                o,
                oa,
                SKULL[0] * 0.995,
                SKULL[1] * 0.995,
                SKULL[2] * 0.995,
            );
            self.groups.push(GroupRange {
                part,
                a: bridge_a,
                b: self.count - 1,
                rim: 0,
            });
        }
    }

    /// Precompute support function for all ellipsoids in `48 / step` directions (`bq`).
    fn precompute_supports(&mut self, step: usize) {
        for r in 0..self.count {
            let y = self.c_xx[r];
            let f = self.c_xy[r];
            let k = self.c_yy[r];
            let a = self.mx[r];
            let i = self.my[r];
            let base = r * SUP_N;
            let mut g = 0;
            while g < SUP_N {
                let e = self.cos_lut[g];
                let s = self.sin_lut[g];
                let gx = y * e + f * s;
                let gy = f * e + k * s;
                let w = (gx * e + gy * s).max(1e-12).sqrt();
                self.sup_x[base + g] = a + gx / w;
                self.sup_y[base + g] = i + gy / w;
                self.sup_h[base + g] = a * e + i * s + w;
                g += step;
            }
        }
    }

    /// Analytic frontmost 3D ellipsoid depth at 2D screen point `(x, y)` excluding `skip_mask` (`hq`).
    #[inline]
    fn depth_at(&self, x: f64, y: f64, skip_mask: u16) -> f64 {
        let mut best = -1e9f64;
        for k in 0..self.count {
            if ((skip_mask >> self.part[k]) & 1) != 0 {
                continue;
            }
            let ax = x - self.mx[k];
            let ay = y - self.my[k];
            if ax * ax + ay * ay > self.vq[k] {
                continue;
            }
            let h = 1.0 - (ax * ax * self.inv_xx[k] + 2.0 * ax * ay * self.inv_xy[k] + ay * ay * self.inv_yy[k]);
            if h <= 0.0 {
                continue;
            }
            let d = self.md[k] + self.dz_x[k] * ax + self.dz_y[k] * ay + (h * self.dz_var[k]).sqrt();
            if d > best {
                best = d;
            }
        }
        best
    }

    fn alloc_grid(&mut self, eff_scale: f64) {
        let mut min_x = 1e9f64;
        let mut min_y = 1e9f64;
        let mut max_x = -1e9f64;
        let mut max_y = -1e9f64;
        for i in 0..self.count {
            let hx = self.c_xx[i].max(0.0).sqrt();
            let hy = self.c_yy[i].max(0.0).sqrt();
            min_x = min_x.min(self.mx[i] - hx);
            max_x = max_x.max(self.mx[i] + hx);
            min_y = min_y.min(self.my[i] - hy);
            max_y = max_y.max(self.my[i] + hy);
        }
        let step = if eff_scale > 3.0 {
            0.55
        } else {
            (3.2 / eff_scale).clamp(1.0, 1.25)
        };
        self.gstep = step;
        self.gx0 = ((min_x - SDF_PAD) / step).floor() * step;
        self.gy0 = ((min_y - SDF_PAD) / step).floor() * step;
        self.gw = (((max_x + SDF_PAD - self.gx0) / step).ceil() as usize) + 1;
        self.gh = (((max_y + SDF_PAD - self.gy0) / step).ceil() as usize) + 1;
        let cells = self.gw * self.gh;
        if cells > self.cap {
            self.cap = ((cells as f64) * 1.3).ceil() as usize;
            for p in &mut self.part_sdf {
                p.resize(self.cap, SDF_INF);
            }
            self.ya_sdf.resize(self.cap, SDF_INF);
            self.ta_sdf.resize(self.cap, SDF_INF);
            self.blur_tmp.resize(self.cap, 0.0);
            self.ms_next.resize(self.cap * 2, -1);
        }
    }

    /// Exact convex-hull 2D capsule SDF between ellipsoid `r` and `y` (`zA`).
    fn eval_capsule_sdf(&mut self, part_idx: usize, r: usize, y: usize, step: usize, k_blend: f64, shrink: f64) {
        let i0 = r * SUP_N;
        let i1 = y * SUP_N;
        let mut g = [0.0f64; SUP_N];
        let mut d = 0;
        while d < SUP_N {
            g[d] = self.sup_h[i0 + d].max(self.sup_h[i1 + d]) - shrink;
            d += step;
        }
        let e = SUP_N / 8; // 6
        let gw = self.gw;
        let gh = self.gh;
        let gx0 = self.gx0;
        let gy0 = self.gy0;
        let gs = self.gstep;

        let s_col = (((-g[SUP_N / 2] - SDF_PAD - gx0) / gs).floor() as isize).max(0) as usize;
        let g_col = (((g[0] + SDF_PAD - gx0) / gs).ceil() as isize).clamp(0, (gw - 1) as isize) as usize;
        let m_row = (((-g[SUP_N * 3 / 4] - SDF_PAD - gy0) / gs).floor() as isize).max(0) as usize;
        let w_row = (((g[SUP_N / 4] + SDF_PAD - gy0) / gs).ceil() as isize).clamp(0, (gh - 1) as isize) as usize;
        if s_col > g_col || m_row > w_row {
            return;
        }

        let g0 = g[0];
        let g1 = g[e];
        let g2 = g[2 * e];
        let g3 = g[3 * e];
        let g4 = g[4 * e];
        let g5 = g[5 * e];
        let g6 = g[6 * e];
        let g7 = g[7 * e];

        let px = (self.mx[r] + self.mx[y]) * 0.5;
        let py = (self.my[r] + self.my[y]) * 0.5;
        let r_r = (self.c_xx[r].max(self.c_yy[r]) + self.c_xy[r].abs()).max(0.0).sqrt();
        let r_y = (self.c_xx[y].max(self.c_yy[y]) + self.c_xy[y].abs()).max(0.0).sqrt();
        let u_rad = r_r.max(r_y) + (self.mx[r] - self.mx[y]).hypot(self.my[r] - self.my[y]) * 0.5 - shrink;

        let cos_lut = &self.cos_lut;
        let sin_lut = &self.sin_lut;
        let grid = &mut self.part_sdf[part_idx];
        let sqrt1_2 = std::f64::consts::FRAC_1_SQRT_2;

        for row in m_row..=w_row {
            let uy = gy0 + row as f64 * gs;
            let dy2 = (uy - py) * (uy - py);
            let row_off = row * gw;
            for col in s_col..=g_col {
                let vx = gx0 + col as f64 * gs;
                let cell = row_off + col;
                let cur = grid[cell] as f64;
                if cur < -7.0 {
                    continue;
                }
                let ta = u_rad + if cur + k_blend < SDF_PAD { cur + k_blend } else { SDF_PAD };
                if ta < 0.0 || (vx - px) * (vx - px) + dy2 > ta * ta {
                    continue;
                }
                let qa = (vx + uy) * sqrt1_2;
                let aa = (uy - vx) * sqrt1_2;
                let mut sa = vx - g0;
                let mut ra = 0usize;
                let mut ca = qa - g1;
                if ca > sa { sa = ca; ra = e; }
                ca = uy - g2;
                if ca > sa { sa = ca; ra = 2 * e; }
                ca = aa - g3;
                if ca > sa { sa = ca; ra = 3 * e; }
                ca = -vx - g4;
                if ca > sa { sa = ca; ra = 4 * e; }
                ca = -qa - g5;
                if ca > sa { sa = ca; ra = 5 * e; }
                ca = -uy - g6;
                if ca > sa { sa = ca; ra = 6 * e; }
                ca = -aa - g7;
                if ca > sa { sa = ca; ra = 7 * e; }
                if sa > cur + k_blend || sa > SDF_PAD {
                    continue;
                }

                let mut dn = ra + step;
                if dn == SUP_N { dn = 0; }
                let mut ba = vx * cos_lut[dn] + uy * sin_lut[dn] - g[dn];
                let dp = if ra == 0 { SUP_N - step } else { ra - step };
                let mut wa = vx * cos_lut[dp] + uy * sin_lut[dp] - g[dp];

                if ba > sa {
                    while ba > sa {
                        wa = sa;
                        sa = ba;
                        ra = if ra + step == SUP_N { 0 } else { ra + step };
                        let n2 = if ra + step == SUP_N { 0 } else { ra + step };
                        ba = vx * cos_lut[n2] + uy * sin_lut[n2] - g[n2];
                    }
                } else {
                    while wa > sa {
                        ba = sa;
                        sa = wa;
                        ra = if ra == 0 { SUP_N - step } else { ra - step };
                        let p2 = if ra == 0 { SUP_N - step } else { ra - step };
                        wa = vx * cos_lut[p2] + uy * sin_lut[p2] - g[p2];
                    }
                }

                let denom = 2.0 * sa - wa - ba;
                if denom > 1e-6 {
                    sa += (ba - wa) * (ba - wa) / (8.0 * denom);
                }

                if k_blend > 0.0 {
                    let ia = (k_blend - (sa - cur).abs()).max(0.0) / k_blend;
                    grid[cell] = (sa.min(cur) - ia * ia * k_blend * 0.25) as f32;
                } else if sa < cur {
                    grid[cell] = sa as f32;
                }
            }
        }
    }

    fn part_bbox(&self, part: u8) -> [usize; 4] {
        let mut r = 1e9f64;
        let mut y = 1e9f64;
        let mut f = -1e9f64;
        let mut k = -1e9f64;
        for a in 0..self.count {
            if self.part[a] == part || (part >= PART_EAR_L && self.part[a] == PART_SKULL) {
                let rad = self.pq[a] * 1.5 + 4.0;
                r = r.min(self.mx[a] - rad);
                f = f.max(self.mx[a] + rad);
                y = y.min(self.my[a] - rad);
                k = k.max(self.my[a] + rad);
            }
        }
        [
            (((r - self.gx0) / self.gstep).floor() as isize).max(0) as usize,
            (((y - self.gy0) / self.gstep).floor() as isize).max(0) as usize,
            (((f - self.gx0) / self.gstep).ceil() as isize).clamp(0, (self.gw - 1) as isize) as usize,
            (((k - self.gy0) / self.gstep).ceil() as isize).clamp(0, (self.gh - 1) as isize) as usize,
        ]
    }

    fn box_blur(field: &mut [f32], tmp: &mut [f32], gw: usize, passes: usize, bbox: [usize; 4]) {
        let [x0, y0, x1, y1] = bbox;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for _ in 0..passes {
            for h in y0..=y1 {
                let row = h * gw;
                let g = row + x0;
                let e = row + x1;
                tmp[g] = field[g];
                tmp[e] = field[e];
                for s in (g + 1)..e {
                    tmp[s] = (field[s - 1] + 2.0 * field[s] + field[s + 1]) * 0.25;
                }
            }
            for h in (y0 + 1)..y1 {
                let row = h * gw;
                for s in (row + x0)..=(row + x1) {
                    field[s] = (tmp[s - gw] + 2.0 * tmp[s] + tmp[s + gw]) * 0.25;
                }
            }
        }
    }

    /// Evaluate all per-part SDFs and blend into `ya_sdf` with smooth-min & ear-tip preservation (`bA`).
    fn compute_sdf(&mut self, eff_scale: f64, step: usize, skel: &SolvedSkeleton, pose: &Pose) {
        self.alloc_grid(eff_scale);
        let cells = self.gw * self.gh;
        let mut init = [false; 9];

        let groups = self.groups.clone();
        for gr in &groups {
            let p = gr.part as usize;
            if !init[p] {
                init[p] = true;
                self.part_sdf[p][..cells].fill(SDF_INF);
            }
            let m = gr.b.max(gr.a + 1);
            let is_leg = gr.rim == 1 && gr.part != PART_TAIL;
            for j in gr.a..m {
                let k_blend = if is_leg && j == m - 1 { 2.5 } else { 0.0 };
                self.eval_capsule_sdf(p, j, (j + 1).min(gr.b), step, k_blend, 0.0);
            }
        }

        // Belly bridge when crouching / sitting / sleeping
        let root_y = pose.root.y;
        let up = skel.up;
        let g = (1.0 - smoothstep(17.0, 24.0, skel.pelvis.y - root_y))
            * (1.0 - smoothstep(0.2, 0.6, pose.root.roll.abs()));
        if g > 0.02 {
            let mut leg_ends = [(0usize, 0.0f64); 4];
            let mut n_leg = 0usize;
            for gr in &groups {
                if gr.rim == 1 && gr.part != PART_TAIL && n_leg < 4 {
                    leg_ends[n_leg] = (gr.b, (self.mq_y[gr.b] - root_y as f64 - 5.0).max(0.0));
                    n_leg += 1;
                }
            }
            if n_leg == 4 {
                let g64 = g as f64;
                let up64 = up as f64;
                let chest_at = self.chest_at;
                for q in 0..4 {
                    for m in (q + 1)..4 {
                        let shrink = 14.0 * (1.0 - g64) + 1.2 * leg_ends[q].1.max(leg_ends[m].1);
                        self.eval_capsule_sdf(PART_BODY as usize, leg_ends[q].0, leg_ends[m].0, step, 0.0, shrink);
                    }
                    if q < 2 && up > 0.05 {
                        let shrink = 14.0 * (1.0 - g64 * up64) + 1.2 * leg_ends[q].1;
                        self.eval_capsule_sdf(PART_BODY as usize, chest_at, leg_ends[q].0, step, 0.0, shrink);
                    }
                }
            }
        }

        let leg_k = 0.5 + 4.5 * (1.0 - g);
        let blur_n = |rad: f64| -> usize {
            ((2.0 * rad * rad) / (self.gstep * self.gstep)).round().max(0.0) as usize
        };

        let leg_passes = blur_n(1.1);
        for p in 1..=4usize {
            if init[p] {
                let bb = self.part_bbox(p as u8);
                Self::box_blur(&mut self.part_sdf[p], &mut self.blur_tmp, self.gw, leg_passes, bb);
            }
        }

        #[inline]
        fn smin(t: f32, q: f32, m: f32) -> f32 {
            let p = m - (t - q).abs();
            t.min(q) - if p > 0.0 { p * p / (4.0 * m) } else { 0.0 }
        }

        let s_body = &self.part_sdf[PART_BODY as usize];
        let s_l1 = &self.part_sdf[1];
        let s_l2 = &self.part_sdf[2];
        let s_l3 = &self.part_sdf[3];
        let s_l4 = &self.part_sdf[4];
        let s_skull = &self.part_sdf[PART_SKULL as usize];
        let s_ear_l = &self.part_sdf[PART_EAR_L as usize];
        let s_ear_r = &self.part_sdf[PART_EAR_R as usize];
        let s_tail = &self.part_sdf[PART_TAIL as usize];

        for i in 0..cells {
            let q = s_body[i];
            let mut m = smin(q, s_skull[i], 4.0);
            m = m.min(smin(q, s_l1[i], leg_k));
            m = m.min(smin(q, s_l2[i], leg_k));
            m = m.min(smin(q, s_l3[i], leg_k));
            m = m.min(smin(q, s_l4[i], leg_k));
            let ears = s_ear_l[i].min(s_ear_r[i]);
            self.ya_sdf[i] = m.min(smin(s_skull[i], ears, EAR_MELT));
        }

        self.ta_sdf[..cells].copy_from_slice(&self.ya_sdf[..cells]);
        let body_passes = blur_n(1.7);
        let full_bb = [0, 0, self.gw - 1, self.gh - 1];
        Self::box_blur(&mut self.ya_sdf, &mut self.blur_tmp, self.gw, body_passes, full_bb);

        let tip_l = project(skel.ear_l.tip);
        let tip_r = project(skel.ear_r.tip);
        let (blx, bly) = (tip_l.x as f64, tip_l.y as f64);
        let (brx, bry) = (tip_r.x as f64, tip_r.y as f64);

        let mut idx = 0usize;
        for row in 0..self.gh {
            let jy = self.gy0 + row as f64 * self.gstep;
            for col in 0..self.gw {
                let px = self.gx0 + col as f64 * self.gstep;
                let dl = (px - blx) * (px - blx) + (jy - bly) * (jy - bly);
                let dr = (px - brx) * (px - brx) + (jy - bry) * (jy - bry);
                let u = dl.min(dr);
                if u < 144.0 {
                    let t = smoothstep(4.0, 12.0, u.sqrt() as f32);
                    self.ya_sdf[idx] = mix(self.ta_sdf[idx], self.ya_sdf[idx], t);
                }
                self.ya_sdf[idx] = smin(self.ya_sdf[idx], s_tail[idx], 5.0);
                idx += 1;
            }
        }
        Self::box_blur(&mut self.ya_sdf, &mut self.blur_tmp, self.gw, 1, full_bb);
    }

    /// Exact Marching Squares contour extraction + Laplacian smoothing (`Pq`).
    fn marching_squares(&mut self, field_src: FieldSrc, iso: f32, smooth_passes: usize, bbox: Option<[usize; 4]>) -> Vec<Vec<f32>> {
        let gw = self.gw;
        let gh = self.gh;
        let k = gw * gh;
        self.ms_next[..k * 2].fill(-1);

        let [x0, y0, x1, y1] = bbox.unwrap_or([0, 0, gw - 1, gh - 1]);
        let field: &[f32] = match field_src {
            FieldSrc::Merged => &self.ya_sdf,
            FieldSrc::Part(p) => &self.part_sdf[p],
        };

        for s in y0..y1 {
            let row = s * gw;
            for g in (row + x0)..(row + x1) {
                let w = ((field[g] < iso) as u8)
                    | (((field[g + 1] < iso) as u8) << 1)
                    | (((field[g + gw + 1] < iso) as u8) << 2)
                    | (((field[g + gw] < iso) as u8) << 3);
                if w == 0 || w == 15 {
                    continue;
                }
                let t = (g * 2) as i32;
                let ma = ((g + 1) * 2 + 1) as i32;
                let x = ((g + gw) * 2) as i32;
                let b = (g * 2 + 1) as i32;
                match w {
                    1 => self.ms_next[b as usize] = t,
                    2 => self.ms_next[t as usize] = ma,
                    3 => self.ms_next[b as usize] = ma,
                    4 => self.ms_next[ma as usize] = x,
                    6 => self.ms_next[t as usize] = x,
                    7 => self.ms_next[b as usize] = x,
                    8 => self.ms_next[x as usize] = b,
                    9 => self.ms_next[x as usize] = t,
                    11 => self.ms_next[x as usize] = ma,
                    12 => self.ms_next[ma as usize] = b,
                    13 => self.ms_next[ma as usize] = t,
                    14 => self.ms_next[t as usize] = b,
                    5 => {
                        self.ms_next[b as usize] = t;
                        self.ms_next[ma as usize] = x;
                    }
                    10 => {
                        self.ms_next[t as usize] = ma;
                        self.ms_next[x as usize] = b;
                    }
                    _ => {}
                }
            }
        }

        let mut loops = Vec::new();
        let start_e = y0 * gw * 2;
        let end_e = k.min((y1 + 1) * gw) * 2;
        for s in start_e..end_e {
            if self.ms_next[s] < 0 {
                continue;
            }
            let mut m = Vec::with_capacity(64);
            let mut w = s as i32;
            while w >= 0 {
                let wu = w as usize;
                let nxt = self.ms_next[wu];
                if nxt < 0 {
                    break;
                }
                let t = wu >> 1;
                let ma = (wu & 1) != 0;
                let xv = field[t];
                let bv = field[if ma { t + gw } else { t + 1 }];
                let denom = bv - xv;
                let u = if denom.abs() > 1e-8 {
                    clamp((iso - xv) / denom, 0.0, 1.0)
                } else {
                    0.5
                };
                let cx = t % gw;
                let cy = t / gw;
                m.push((self.gx0 + (cx as f64 + if ma { 0.0 } else { u as f64 }) * self.gstep) as f32);
                m.push((self.gy0 + (cy as f64 + if ma { u as f64 } else { 0.0 }) * self.gstep) as f32);
                self.ms_next[wu] = -1;
                w = nxt;
            }
            if m.len() >= 12 {
                for _ in 0..smooth_passes {
                    let len = m.len();
                    let mut sm = vec![0.0f32; len];
                    for x in 0..len {
                        let prev = (x + len - 2) % len;
                        let next = (x + 2) % len;
                        sm[x] = (m[prev] + 2.0 * m[x] + m[next]) * 0.25;
                    }
                    m = sm;
                }
                loops.push(m);
            }
        }
        loops
    }

    /// Render the complete 3D cat with shadow, sticker outline, fur, optional tabby stripes,
    /// 3D skull decals (eyes, mouth, fangs, forehead spinner), 3D depth rim light, and VFX (`uV`).
    pub fn draw(&mut self, pixmap: &mut Pixmap, pose: &Pose, opts: DrawOpts, base_tf: Transform) -> SolvedSkeleton {
        let pal = opts.coat.palette();
        let skel = SolvedSkeleton::solve(pose);
        let eff_scale = (opts.scale * base_tf.sx.hypot(base_tf.kx)) as f64;
        let hi = eff_scale > 3.0;
        let sup_step = if hi { 1 } else { 2 };

        let tf = Transform::from_scale(opts.scale, opts.scale)
            .post_translate(opts.x, opts.y)
            .post_concat(base_tf);

        self.build_ellipsoids(&skel, pose, false);

        // 1. Multi-layer soft projected ground shadow (`Aq`)
        if opts.shadow {
            self.draw_shadow(pixmap, pose, hi, tf);
        }

        // 2. Back-layer VFX (`stars` behind head, `purr` arcs, back-facing paw impact)
        if opts.fx {
            draw_fx(pixmap, pose, &skel, FxLayer::Back, opts.view, tf);
        }

        if hi {
            self.build_ellipsoids(&skel, pose, true);
        }
        self.precompute_supports(sup_step);
        self.compute_sdf(eff_scale, sup_step, &skel, pose);

        // 3. Sticker white-cream outline (`#F6F6F3` at iso = 3.1, 6 smooth passes)
        if opts.outline {
            let outline_loops = self.marching_squares(FieldSrc::Merged, OUTLINE_ISO, 6, None);
            if let Some(p) = contours_to_path(&outline_loops) {
                fill_path(pixmap, &p, rgb(COL_STICKER, 255), tf, None);
            }
        }

        // 4. Main fur silhouette (`iso = 0`, 1 smooth pass)
        let fur_loops = self.marching_squares(FieldSrc::Merged, 0.0, 1, None);
        let fur_path = contours_to_path(&fur_loops);
        if let Some(ref p) = fur_path {
            fill_path(pixmap, p, rgb(pal.fur, 255), tf, None);
        }

        // 5. Orange striped cat 3D surface-projected tabby markings clipped to fur silhouette (`sV`)
        if let (Some(stripe_col), Some(ref p)) = (pal.stripe, &fur_path) {
            if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
                mask.fill_path(p, FillRule::Winding, true, tf);
                self.draw_tabby_stripes(pixmap, &skel, pose, stripe_col, hi, tf, &mask);
            }
        }

        // 6. 3D skull-surface decals: eyes, mouth + tongue + fangs, forehead loading spinner (`DV`)
        self.draw_face(pixmap, &skel, pose, &pal, eff_scale as f32, hi, tf);

        // 7. 3D depth-aware inner rim highlight (`zq`)
        if opts.rim {
            self.draw_rim(pixmap, &skel, &pal, eff_scale as f32, tf);
        }

        // 8. Front-layer VFX (`stars` in front, `zzz`, `hearts`, comic `MEOW!` bubble, front paw impact)
        if opts.fx {
            let local_view = opts.view.map(|v| {
                [
                    (v[0] - opts.x) / opts.scale,
                    (v[1] - opts.y) / opts.scale,
                    (v[2] - opts.x) / opts.scale,
                    (v[3] - opts.y) / opts.scale,
                ]
            });
            draw_fx(pixmap, pose, &skel, FxLayer::Front, local_view, tf);
        }

        // 9. Optional 3D Skeleton overlay (`xV`)
        if opts.debug {
            draw_debug_bones(pixmap, &skel, opts.scale, tf);
        }

        skel
    }

    fn draw_shadow(&mut self, pixmap: &mut Pixmap, pose: &Pose, hi: bool, tf: Transform) {
        let f_alpha = clamp(pose.shadow.alpha, 0.0, 1.0) * 0.16;
        if f_alpha <= 0.002 {
            return;
        }
        let k_scale = pose.shadow.scale as f64;
        let layers = if hi { 11usize } else { 8usize };
        let rx0 = pose.root.x as f64;
        let rz0 = pose.root.z as f64;
        let g_step = 4usize;

        for e in 0..self.count {
            let base = e * SUP_N;
            let gx = rx0 + (self.sh_x[e] - rx0) * k_scale;
            let gz = rz0 + (self.sh_z[e] - rz0) * k_scale;
            let wxx = self.sh_xx[e] * k_scale * k_scale;
            let wxz = self.sh_xz[e] * k_scale * k_scale;
            let wzz = self.sh_zz[e] * k_scale * k_scale;
            let mut x = 0;
            while x < SUP_N {
                let b = self.cos_lut[x];
                let s = self.sin_lut[x];
                let tx = wxx * b + wxz * s;
                let tz = wxz * b + wzz * s;
                let m = (tx * b + tz * s).max(1e-12).sqrt();
                self.sup_x[base + x] = gx + tx / m;
                self.sup_y[base + x] = gz + tz / m;
                self.sup_h[base + x] = gx * b + gz * s + m;
                self.sup_m[base + x] = m * 0.95;
                x += g_step;
            }
        }

        let layer_a = ((1.0 - (1.0 - f_alpha).powf(1.0 / layers as f32)) * 255.0).round() as u8;
        let sh_tf = Transform::from_row(1.0, 0.0, 0.0, SE, 0.0, 0.0).post_concat(tf);
        let col = Color::from_rgba8(0, 0, 0, layer_a);

        for e in 0..layers {
            let s_val = mix(-4.5, 4.5, e as f32 / (layers - 1) as f32) as f64;
            let mut pb = PathBuilder::new();
            for gr in &self.groups {
                let step = if gr.part >= PART_EAR_L && gr.b > gr.a {
                    gr.b - gr.a
                } else if gr.a == gr.b {
                    1
                } else if gr.part == PART_TAIL {
                    2
                } else {
                    1
                };
                let w_end = gr.b.max(gr.a + 1);
                let mut t = gr.a;
                while t < w_end {
                    let ma = (t + step).min(gr.b);
                    let x0 = t * SUP_N;
                    let x1 = ma * SUP_N;
                    let off0 = s_val * (0.55 + self.mq_y[t].max(0.0) / 38.0);
                    let off1 = s_val * (0.55 + self.mq_y[ma].max(0.0) / 38.0);
                    if !(off0 < -self.sh_rad[t] && off1 < -self.sh_rad[ma]) {
                        let mut q = 0;
                        while q < SUP_N {
                            let m = self.cos_lut[q];
                            let p = self.sin_lut[q];
                            let d0 = off0.max(-self.sup_m[x0 + q]);
                            let d1 = off1.max(-self.sup_m[x1 + q]);
                            let pick0 = self.sup_h[x0 + q] + d0 >= self.sup_h[x1 + q] + d1;
                            let idx = (if pick0 { x0 } else { x1 }) + q;
                            let v = if pick0 { d0 } else { d1 };
                            let px = (self.sup_x[idx] + m * v) as f32;
                            let py = (self.sup_y[idx] + p * v) as f32;
                            if q == 0 {
                                pb.move_to(px, py);
                            } else {
                                pb.line_to(px, py);
                            }
                            q += g_step;
                        }
                        pb.close();
                    }
                    t += step;
                }
            }
            if let Some(path) = pb.finish() {
                fill_path(pixmap, &path, col, sh_tf, None);
            }
        }
    }

    /// 3D depth-aware inner rim highlight (`zq`).
    fn draw_rim(&mut self, pixmap: &mut Pixmap, skel: &SolvedSkeleton, pal: &CoatPalette, eff_scale: f32, tf: Transform) {
        let rim_w = 0.85f32.max(1.0 / eff_scale.max(0.01));
        let groups = self.groups.clone();
        let mut pb = PathBuilder::new();

        for gr in &groups {
            if gr.rim == 0 {
                continue;
            }
            let a_rim = gr.rim;
            let bit = 1u16 << gr.part;
            let mask: u16 = match a_rim {
                1 => bit,
                2 => bit | (1 << PART_EAR_L) | (1 << PART_EAR_R),
                _ => bit | (1 << PART_SKULL),
            };
            let g_lo = if a_rim == 3 { 5.0 } else if a_rim == 2 { 0.8 } else { 0.6 };
            let g_hi = if a_rim == 3 { 14.0 } else if a_rim == 2 { 5.0 } else { 3.6 };
            let ear_tip = if a_rim == 3 {
                Some(project(if gr.part == PART_EAR_L { skel.ear_l.tip } else { skel.ear_r.tip }))
            } else {
                None
            };

            let bb = self.part_bbox(gr.part);
            let loops = self.marching_squares(FieldSrc::Part(gr.part as usize), 0.0, 3, Some(bb));
            for contour in loops {
                let m = contour.len() / 2;
                if m < 4 {
                    continue;
                }
                let mut w = vec![0.0f32; m];
                let mut nx = vec![0.0f32; m];
                let mut ny = vec![0.0f32; m];
                let mut any = false;

                for q in 0..m {
                    let prev = (q + m - 2) % m;
                    let next = (q + 2) % m;
                    let jx = contour[next * 2] - contour[prev * 2];
                    let jy = contour[next * 2 + 1] - contour[prev * 2 + 1];
                    let d = jx.hypot(jy).max(1e-6);
                    nx[q] = jy / d;
                    ny[q] = -jx / d;

                    let ux = contour[q * 2] as f64;
                    let uy = contour[q * 2 + 1] as f64;
                    let mut n_sum = 0.0f64;
                    let mut w_sum = 0.0f64;
                    for t in gr.a..=gr.b {
                        let dx = ux - self.mx[t];
                        let dy = uy - self.my[t];
                        let sd = (dx * dx + dy * dy).sqrt() - self.pq[t];
                        if sd > 12.0 {
                            continue;
                        }
                        let wt = if sd > 0.0 { (-sd / 1.5).exp() } else { 1.0 };
                        n_sum += wt * (self.md[t] + self.dz_x[t] * dx + self.dz_y[t] * dy);
                        w_sum += wt;
                    }
                    if w_sum < 1e-9 {
                        continue;
                    }
                    let n_depth = n_sum / w_sum;
                    let bg_depth = self.depth_at(ux + nx[q] as f64 * 0.6, uy + ny[q] as f64 * 0.6, mask);
                    let gy_i = (((uy - self.gy0) / self.gstep).round() as isize)
                        .clamp(0, (self.gh - 1) as isize) as usize;
                    let gx_i = (((ux - self.gx0) / self.gstep).round() as isize)
                        .clamp(0, (self.gw - 1) as isize) as usize;
                    let oa = -self.ya_sdf[gy_i * self.gw + gx_i];
                    if bg_depth > -1e8 && bg_depth < n_depth + 0.4 {
                        let tip_fade = if let Some(tp) = ear_tip {
                            1.0 - smoothstep(7.0, 15.0, (ux as f32 - tp.x).hypot(uy as f32 - tp.y))
                        } else {
                            1.0
                        };
                        let val = smoothstep(g_lo, g_hi, (n_depth - bg_depth) as f32)
                            * smoothstep(0.8, 2.6, oa)
                            * tip_fade;
                        w[q] = val;
                        if val > 0.0 {
                            any = true;
                        }
                    }
                }
                if !any {
                    continue;
                }

                let b_rad = (2.6 / self.gstep).round().max(1.0) as isize;
                let morph = |src: &[f32], take_max: bool| -> Vec<f32> {
                    let mut out = vec![0.0f32; m];
                    for p in 0..m {
                        let mut acc = src[p];
                        for u in -b_rad..=b_rad {
                            let idx = (p as isize + u).rem_euclid(m as isize) as usize;
                            acc = if take_max { acc.max(src[idx]) } else { acc.min(src[idx]) };
                        }
                        out[p] = acc;
                    }
                    out
                };
                w = morph(&w, true);
                w = morph(&w, false);
                w = morph(&w, false);
                w = morph(&w, true);
                for _ in 0..2 {
                    let mut out = vec![0.0f32; m];
                    let denom = (2 * b_rad + 1) as f32;
                    for (p, slot) in out.iter_mut().enumerate() {
                        let mut sum = 0.0f32;
                        for u in -b_rad..=b_rad {
                            let idx = (p as isize + u).rem_euclid(m as isize) as usize;
                            sum += w[idx];
                        }
                        *slot = sum / denom;
                    }
                    w = out;
                }

                let mut t0 = 0usize;
                while t0 < m && w[t0] > 0.04 {
                    t0 += 1;
                }
                if t0 == m {
                    t0 = 0;
                }

                let mut q = 0usize;
                while q < m {
                    if w[(t0 + q) % m] <= 0.04 {
                        q += 1;
                        continue;
                    }
                    let mut m_end = q;
                    let mut arc_len = 0.0f32;
                    let mut peak = 0.0f32;
                    while m_end < m && w[(t0 + m_end) % m] > 0.04 {
                        let u = (t0 + m_end) % m;
                        let d = (u + 1) % m;
                        arc_len += (contour[d * 2] - contour[u * 2]).hypot(contour[d * 2 + 1] - contour[u * 2 + 1]);
                        peak = peak.max(w[u]);
                        m_end += 1;
                    }
                    if arc_len > 9.0 && peak > 0.45 {
                        for u in q..m_end {
                            let d = (t0 + u) % m;
                            if u == q {
                                pb.move_to(contour[d * 2], contour[d * 2 + 1]);
                            } else {
                                pb.line_to(contour[d * 2], contour[d * 2 + 1]);
                            }
                        }
                        for u in (q..m_end).rev() {
                            let d = (t0 + u) % m;
                            let off = w[d] * rim_w;
                            pb.line_to(contour[d * 2] - nx[d] * off, contour[d * 2 + 1] - ny[d] * off);
                        }
                        pb.close();
                    }
                    q = m_end;
                }
            }
        }
        if let Some(path) = pb.finish() {
            fill_path(pixmap, &path, rgb(pal.rim, 255), tf, None);
        }
    }

    /// 3D curved surface band helper (`Tq`) for orange tabby stripes.
    fn append_band<F>(
        &self,
        pb: &mut PathBuilder,
        sample: F,
        half_w: f32,
        steps: usize,
        depth_bias: f64,
        taper: bool,
    ) where
        F: Fn(f32) -> (Vec3, Vec3, Vec3), // (pos, normal, tangent)
    {
        #[derive(Clone, Copy)]
        struct BandPt {
            k: f32,
            p: Vec3,
            t: Vec3,
            q: ProjPt,
            no: u8,
        }

        let eval = |k: f32| -> BandPt {
            let (p, n, t) = sample(k);
            let q = project(p);
            let no = if n.y * SE + n.z * CE < -0.12 {
                1
            } else if self.depth_at(q.x as f64, q.y as f64, 0) > q.depth as f64 + depth_bias {
                2
            } else {
                0
            };
            BandPt { k, p, t, q, no }
        };

        let bisect = |mut good: BandPt, mut bad: BandPt| -> (BandPt, bool) {
            for _ in 0..4 {
                let mid = eval((good.k + bad.k) * 0.5);
                if mid.no != 0 {
                    bad = mid;
                } else {
                    good = mid;
                }
            }
            (good, bad.no == 2)
        };

        let flush = |pb: &mut PathBuilder, pts: &mut Vec<BandPt>, start_cut: bool, end_cut: bool| {
            let w = pts.len();
            if w < 2 {
                pts.clear();
                return;
            }
            let mut dists = Vec::with_capacity(w);
            dists.push(0.0f32);
            for i in 1..w {
                let d = (pts[i].q.x - pts[i - 1].q.x).hypot(pts[i].q.y - pts[i - 1].q.y);
                dists.push(dists[i - 1] + d);
            }
            let total = dists[w - 1];
            let x_w = smoothstep(half_w * 1.4, half_w * 4.0, total);
            let b_len = half_w * 4.0;
            if x_w > 0.05 {
                let mut side_a = Vec::with_capacity(w);
                let mut side_b = Vec::with_capacity(w);
                for (i, pt) in pts.iter().enumerate() {
                    let mut j = half_w * x_w * if taper { (1.0 - pt.k * pt.k).max(0.0).powf(0.6) } else { 1.0 };
                    if taper && start_cut {
                        j *= (dists[i] / b_len).clamp(0.0, 1.0).sqrt();
                    }
                    if taper && end_cut {
                        j *= ((total - dists[i]) / b_len).clamp(0.0, 1.0).sqrt();
                    }
                    side_a.push(project(pt.p.add_scaled(pt.t, j)));
                    side_b.push(project(pt.p.add_scaled(pt.t, -j)));
                }
                pb.move_to(side_a[0].x, side_a[0].y);
                for i in 1..w {
                    pb.quad_to(
                        side_a[i - 1].x,
                        side_a[i - 1].y,
                        (side_a[i - 1].x + side_a[i].x) * 0.5,
                        (side_a[i - 1].y + side_a[i].y) * 0.5,
                    );
                }
                pb.line_to(side_a[w - 1].x, side_a[w - 1].y);
                side_b.reverse();
                pb.line_to(side_b[0].x, side_b[0].y);
                for i in 1..w {
                    pb.quad_to(
                        side_b[i - 1].x,
                        side_b[i - 1].y,
                        (side_b[i - 1].x + side_b[i].x) * 0.5,
                        (side_b[i - 1].y + side_b[i].y) * 0.5,
                    );
                }
                pb.line_to(side_b[w - 1].x, side_b[w - 1].y);
                pb.close();
            }
            pts.clear();
        };

        let mut run = Vec::with_capacity(steps + 2);
        let mut start_cut = false;
        let mut prev: Option<BandPt> = None;

        for m in 0..=steps {
            let cur = eval((m as f32 / steps as f32) * 2.0 - 1.0);
            if cur.no != 0 {
                if let Some(p) = prev {
                    if p.no == 0 {
                        let (edge, cut) = bisect(p, cur);
                        if (edge.k - p.k).abs() > 1e-6 {
                            run.push(edge);
                        }
                        flush(pb, &mut run, start_cut, cut);
                    }
                }
            } else {
                if let Some(p) = prev {
                    if p.no != 0 {
                        let (edge, cut) = bisect(cur, p);
                        start_cut = cut;
                        if (edge.k - cur.k).abs() > 1e-6 {
                            run.push(edge);
                        }
                    }
                } else {
                    start_cut = false;
                }
                run.push(cur);
            }
            prev = Some(cur);
        }
        flush(pb, &mut run, start_cut, false);
    }

    /// Exact 3D surface-projected tabby stripes for Orange striped cat (`sV`).
    #[allow(clippy::too_many_arguments)]
    fn draw_tabby_stripes(
        &self,
        pixmap: &mut Pixmap,
        skel: &SolvedSkeleton,
        pose: &Pose,
        stripe_rgb: [u8; 3],
        hi: bool,
        tf: Transform,
        mask: &Mask,
    ) {
        let steps = if hi { 28usize } else { 16usize };
        let mut pb = PathBuilder::new();

        let cyl_sample = |center: Vec3, tangent: Vec3, up_ref: Vec3, rad: f32, span: f32| {
            let v = up_ref
                .add_scaled(tangent, -up_ref.dot(tangent))
                .nrm(Vec3::new(0.0, 1.0, 0.0));
            let o = tangent.cross(v);
            move |k: f32| {
                let ang = k * span;
                let n = v.scale(ang.cos()).add_scaled(o, ang.sin());
                (center.add_scaled(n, rad), n, tangent)
            }
        };

        let bez_tan = |a: Vec3, b: Vec3, c: Vec3, k: f32| -> Vec3 {
            Vec3::bezier(a, b, c, (k + 0.05).min(1.0))
                .sub(Vec3::bezier(a, b, c, (k - 0.05).max(0.0)))
                .nrm(Vec3::new(0.0, 0.0, 1.0))
        };

        let up = skel.up;
        let vol = clamp((28.0 / skel.spine_len.max(8.0)).powf(0.25), 0.93, 1.13);
        let rp = mix(14.8, 19.0, up) * vol;
        let rm = mix(14.4, 19.0, up) * vol;
        let rc = mix(14.6, 16.4, up) * vol;

        // 5 dorsal spine stripes
        for &(u, span, hw) in &[
            (-0.02f32, 1.5f32, 1.9f32),
            (0.24, 1.95, 2.1),
            (0.49, 1.5, 2.1),
            (0.74, 1.95, 2.1),
            (0.98, 1.45, 1.9),
        ] {
            let pos = Vec3::bezier(skel.pelvis, skel.mid, skel.chest, u);
            let rad = (1.0 - u) * (1.0 - u) * rp + 2.0 * u * (1.0 - u) * rm + u * u * rc;
            let tan = bez_tan(skel.pelvis, skel.mid, skel.chest, clamp(u, 0.0, 1.0));
            self.append_band(&mut pb, cyl_sample(pos, tan, skel.back, rad, span), hw, steps, 4.0, true);
        }

        // 2 stripes on each of 4 legs
        for leg in &skel.legs {
            let anc = leg
                .hip
                .lerp(if leg.front { skel.chest } else { skel.pelvis }, 0.22);
            let k_dir = skel.frame.dir(Vec3::new(leg.side, 0.0, 0.35));
            let k_ctl = Vec3::new(
                leg.knee.x * 1.7 - (leg.hip.x + leg.paw.x) * 0.35,
                leg.knee.y * 1.7 - (leg.hip.y + leg.paw.y) * 0.35,
                leg.knee.z * 1.7 - (leg.hip.z + leg.paw.z) * 0.35,
            );
            let r0 = if leg.front { 7.4 } else { mix(8.6, 12.0, up) };
            let r1 = if leg.front { 6.4 } else { mix(7.2, 9.5, up) };
            for &oa in &[0.56f32, 0.86] {
                let pos = Vec3::bezier(anc, k_ctl, leg.paw, oa);
                let tan = bez_tan(anc, k_ctl, leg.paw, oa);
                let rad = (1.0 - oa) * (1.0 - oa) * r0 + 2.0 * oa * (1.0 - oa) * r1 + oa * oa * 5.1;
                self.append_band(&mut pb, cyl_sample(pos, tan, k_dir, rad, 1.35), 1.35, 10, 2.5, true);
            }
        }

        // 4 tail rings
        for &u in &[2.5f32, 4.7, 6.9, 9.1] {
            let d = u.floor() as usize;
            let pos = skel.tail[d].lerp(skel.tail[d + 1], u - d as f32);
            let tan = skel.tail[d + 1].sub(skel.tail[d]).nrm(Vec3::new(0.0, 1.0, 0.0));
            let view_n = Vec3::new(0.0, SE, CE);
            self.append_band(&mut pb, cyl_sample(pos, tan, view_n, tail_radius(u), 1.75), 1.25, 10, 2.0, false);
        }

        if let Some(p) = pb.finish() {
            fill_path(pixmap, &p, rgb(stripe_rgb, 255), tf, Some(mask));
        }

        // Dark orange tail tip (if unoccluded)
        let tip_p = project(skel.tail[TAIL_N]);
        if self.depth_at(tip_p.x as f64, tip_p.y as f64, 1 << PART_TAIL) < tip_p.depth as f64 + 1.0 {
            for &u in &[10.9f32, 11.4, 12.0] {
                let k = (u.floor() as usize).min(TAIL_N - 1);
                let pt = project(skel.tail[k].lerp(skel.tail[k + 1], u - k as f32));
                if let Some(c) = PathBuilder::from_circle(pt.x, pt.y, tail_radius(u) + 0.9) {
                    fill_path(pixmap, &c, rgb(stripe_rgb, 255), tf, Some(mask));
                }
            }
        }

        // Head cheek, crown & forehead M stripes
        let tx = skel.head_axes.x.nrm(Vec3::new(1.0, 0.0, 0.0));
        let ty = skel.head_axes.y.nrm(Vec3::new(0.0, 1.0, 0.0));
        let tz = skel.head_axes.z.nrm(Vec3::new(0.0, 0.0, 1.0));
        let skull_pt = |az: f32, el: f32| -> (Vec3, Vec3) {
            let ux = SKULL[0] * az.sin();
            let uy = SKULL[1] * az.cos() * el.sin();
            let uz = SKULL[2] * az.cos() * el.cos();
            let nx = ux / (SKULL[0] * SKULL[0]);
            let ny = uy / (SKULL[1] * SKULL[1]);
            let nz = uz / (SKULL[2] * SKULL[2]);
            let n = tx
                .scale(nx)
                .add_scaled(ty, ny)
                .add_scaled(tz, nz)
                .nrm(Vec3::new(0.0, 0.0, 1.0));
            (skel.head_pt(ux, uy, uz), n)
        };

        let head_stripe = |pb: &mut PathBuilder, az0: f32, el0: f32, az1: f32, el1: f32, hw: f32, st: usize| {
            self.append_band(
                pb,
                |k| {
                    let oa = (k + 1.0) * 0.5;
                    let (p0, n0) = skull_pt(mix(az0, az1, oa), mix(el0, el1, oa));
                    let (p1, _) = skull_pt(mix(az0, az1, oa + 0.03), mix(el0, el1, oa + 0.03));
                    let t = p1.sub(p0).cross(n0).nrm(Vec3::new(1.0, 0.0, 0.0));
                    (p0, n0, t)
                },
                hw,
                st,
                1.2,
                true,
            );
        };

        let mut pb_h = PathBuilder::new();
        for &u in &[1.0f32, -1.0] {
            head_stripe(&mut pb_h, u * 0.98, 0.02, u * 1.5, -0.25, 1.25, 8);
            head_stripe(&mut pb_h, u * 0.94, -0.42, u * 1.42, -0.95, 1.2, 8);
            head_stripe(&mut pb_h, u * 0.36, 1.85, u * 0.42, 2.75, 1.5, 10);
        }
        head_stripe(&mut pb_h, 0.0, 1.75, 0.0, 2.95, 1.7, 12);
        if let Some(p) = pb_h.finish() {
            fill_path(pixmap, &p, rgb(stripe_rgb, 255), tf, Some(mask));
        }

        let forehead_alpha = 1.0 - clamp(pose.spinner.alpha, 0.0, 1.0);
        if forehead_alpha > 0.01 {
            let mut pb_m = PathBuilder::new();
            head_stripe(&mut pb_m, 0.0, 0.62, 0.0, 1.6, 1.7, 12);
            for &u in &[1.0f32, -1.0] {
                head_stripe(&mut pb_m, u * 0.27, 0.68, u * 0.3, 1.5, 1.5, 12);
            }
            if let Some(p) = pb_m.finish() {
                fill_path(
                    pixmap,
                    &p,
                    rgb(stripe_rgb, (forehead_alpha * 255.0).round() as u8),
                    tf,
                    Some(mask),
                );
            }
        }
    }

    /// 3D skull ellipsoid decal projector (`CV`).
    fn make_decal<'a>(
        &'a self,
        skel: &'a SolvedSkeleton,
        az: f32,
        el: f32,
        bias: f64,
    ) -> impl Fn(f32, f32) -> DecalPt + 'a {
        let h = az.sin() * el.cos();
        let g = el.sin();
        let e = az.cos() * el.cos();
        let s = 1.0 / ((h / SKULL[0]).powi(2) + (g / SKULL[1]).powi(2) + (e / SKULL[2]).powi(2)).sqrt();
        let gx = h * s;
        let gy = g * s;
        let gz = e * s;
        let t_n = Vec3::new(
            gx / (SKULL[0] * SKULL[0]),
            gy / (SKULL[1] * SKULL[1]),
            gz / (SKULL[2] * SKULL[2]),
        )
        .nrm(Vec3::new(0.0, 0.0, 1.0));
        let ma = Vec3::new(t_n.z, 0.0, -t_n.x).nrm(Vec3::new(1.0, 0.0, 0.0));
        let xb = t_n.cross(ma);
        let ax = skel.head_axes;

        move |b: f32, u: f32| -> DecalPt {
            let mut tx = gx + ma.x * b + xb.x * u;
            let mut ty = gy + ma.y * b + xb.y * u;
            let mut tz = gz + ma.z * b + xb.z * u;
            let p = 1.0 / ((tx / SKULL[0]).powi(2) + (ty / SKULL[1]).powi(2) + (tz / SKULL[2]).powi(2)).sqrt();
            tx *= p;
            ty *= p;
            tz *= p;
            let jx = tx / (SKULL[0] * SKULL[0]);
            let jy = ty / (SKULL[1] * SKULL[1]);
            let jz = tz / (SKULL[2] * SKULL[2]);
            let jlen = (jx * jx + jy * jy + jz * jz).sqrt().max(1e-6);
            let ky = ax.x.y * jx + ax.y.y * jy + ax.z.y * jz;
            let kz = ax.x.z * jx + ax.y.z * jy + ax.z.z * jz;
            let world = skel.head_pt(tx, ty, tz);
            let facing = (ky * SE + kz * CE) / jlen / HEAD_SCALE;
            let u_x = world.x;
            let v_y = world.z * SE - world.y * CE;
            let depth = world.z * CE + world.y * SE;
            let ok = facing > 0.06
                && self.depth_at(u_x as f64, v_y as f64, 1 << PART_SKULL) < depth as f64 + bias;
            DecalPt {
                u: u_x,
                v: v_y,
                f: facing,
                ok,
            }
        }
    }

    /// 3D projected eyes, mouth+tongue+fangs, and forehead loading spinner (`DV`).
    #[allow(clippy::too_many_arguments)]
    fn draw_face(
        &self,
        pixmap: &mut Pixmap,
        skel: &SolvedSkeleton,
        pose: &Pose,
        pal: &CoatPalette,
        eff_scale: f32,
        hi: bool,
        tf: Transform,
    ) {
        let eyes = pose.eyes;
        let min_w = 0.95 / eff_scale.max(0.01);
        let e_open = clamp(eyes.open, 0.0, 1.25);
        let s_happy = clamp(eyes.happy, 0.0, 1.0);
        let g_dizzy = clamp(eyes.dizzy, 0.0, 1.0);

        for &ma in &[1.0f32, -1.0] {
            let proj_d = self.make_decal(
                skel,
                ma * EYE_AZ + clamp(eyes.look_x, -1.0, 1.0) * 0.09,
                EYE_EL + clamp(eyes.look_y, -1.0, 1.0) * 0.09,
                0.3,
            );
            let alpha = smoothstep(0.08, 0.26, proj_d(0.0, 0.0).f);
            if alpha <= 0.0 {
                continue;
            }
            let a_u8 = (alpha * 255.0).round() as u8;
            let t_lid = s_happy.max(1.0 - smoothstep(0.3, 0.55, e_open));
            let stroke_rgb = if g_dizzy > 0.5 || t_lid > 0.5 {
                pal.lid
            } else {
                pal.eye
            };

            if g_dizzy > 0.5 {
                let k = if hi { 44usize } else { 30usize };
                let phase = eyes.phase * ma;
                let rad = EYE_R + 0.5;
                let mut pts = Vec::with_capacity(k + 1);
                for o in 0..=k {
                    let u = o as f32 / k as f32;
                    let ang = u * TAU * 2.15 + phase;
                    let r = rad * (0.06 + 0.94 * u);
                    pts.push(proj_d(ang.cos() * r * ma, ang.sin() * r));
                }
                stroke_decal(pixmap, &pts, false, EYE_W * 0.92, min_w, rgb(stroke_rgb, a_u8), tf);
                continue;
            }

            let q_rad = EYE_R * mix(1.0, 0.75, g_dizzy * 2.0);
            let m_pts = if hi { 40usize } else { 26usize };
            let p = e_open.min(1.0);
            let mut j_top = if p > 0.12 {
                mix(0.3, 1.0, (p - 0.12) / 0.88)
            } else {
                mix(-0.5, 0.3, p / 0.12)
            };
            let mut u_bot = mix(-0.5, -1.0, (p / 0.3).min(1.0));
            let d_tilt = 0.16 * smoothstep(0.0, 0.3, p) * (1.0 - smoothstep(0.45, 0.95, p)) * (1.0 - s_happy) * ma;
            if e_open > 1.0 {
                j_top = e_open;
                u_bot = -e_open;
            }
            j_top = mix(j_top, 0.62, s_happy);
            u_bot = mix(u_bot, 0.62, s_happy);
            let y_off = mix(mix(1.2, 0.0, p), -2.0, s_happy);
            let rx_scale = mix(1.0, 1.04, s_happy.max(1.0 - p));

            let mut pts = Vec::with_capacity(m_pts);
            for k in 0..m_pts {
                let ang = (k as f32 / m_pts as f32) * TAU;
                let sv = ang.sin();
                let cv = ang.cos();
                let ly = y_off
                    + q_rad
                        * (if sv > 0.0 {
                            j_top * sv - d_tilt * cv * sv
                        } else {
                            -u_bot * sv
                        });
                pts.push(proj_d(cv * q_rad * rx_scale, ly));
            }

            if let (Some(pupil_rgb), true) = (pal.pupil, t_lid <= 0.5) {
                let ok_pts: Vec<&DecalPt> = pts.iter().filter(|pt| pt.ok).collect();
                if ok_pts.len() > 5 {
                    let mut pb = PathBuilder::new();
                    for (idx, pt) in ok_pts.iter().enumerate() {
                        if idx == 0 {
                            pb.move_to(pt.u, pt.v);
                        } else {
                            pb.line_to(pt.u, pt.v);
                        }
                    }
                    pb.close();
                    if let Some(path) = pb.finish() {
                        fill_path(pixmap, &path, rgb(pupil_rgb, a_u8), tf, None);
                    }
                }
            }
            stroke_decal(
                pixmap,
                &pts,
                true,
                EYE_W * mix(1.0, 1.12, s_happy),
                min_w,
                rgb(stroke_rgb, a_u8),
                tf,
            );
        }

        // Open mouth + pink tongue + 2 white fangs
        let m_open = clamp(pose.mouth.open, 0.0, 1.15);
        if m_open > 0.03 {
            let proj_m = self.make_decal(skel, 0.0, -0.3, 0.6);
            let m_alpha = smoothstep(0.06, 0.24, proj_m(0.0, 0.0).f);
            if m_alpha > 0.0 {
                let a_u8 = (m_alpha * 255.0).round() as u8;
                let bw = mix(2.8, 8.0, m_open.min(1.0).sqrt());
                let bh = 12.5 * m_open;
                let q_y = 3.2f32;
                let p_cnt = if hi { 36usize } else { 22usize };

                let fill_poly = |pixmap: &mut Pixmap, coords: &[(f32, f32)], col: Color| {
                    let ok: Vec<DecalPt> = coords
                        .iter()
                        .map(|&(x, y)| proj_m(x, y))
                        .filter(|pt| pt.ok)
                        .collect();
                    if ok.len() >= 3 {
                        let mut pb = PathBuilder::new();
                        for (i, pt) in ok.iter().enumerate() {
                            if i == 0 {
                                pb.move_to(pt.u, pt.v);
                            } else {
                                pb.line_to(pt.u, pt.v);
                            }
                        }
                        pb.close();
                        if let Some(path) = pb.finish() {
                            fill_path(pixmap, &path, col, tf, None);
                        }
                    }
                };

                let outer: Vec<(f32, f32)> = (0..p_cnt)
                    .map(|i| {
                        let u = (i as f32 / p_cnt as f32) * TAU;
                        let su = u.sin();
                        let x = u.cos() * bw * if su < 0.0 { 1.0 - 0.1 * su * su } else { 1.0 };
                        let y = q_y - 1.6 * m_open + su * if su > 0.0 { 2.2 * m_open } else { bh };
                        (x, y)
                    })
                    .collect();
                fill_poly(pixmap, &outer, rgb(pal.mouth, a_u8));

                let tongue: Vec<(f32, f32)> = (0..p_cnt)
                    .map(|i| {
                        let u = (i as f32 / p_cnt as f32) * TAU;
                        let su = u.sin();
                        let y = q_y - 1.6 * m_open - bh * 0.72 + su * bh * if su > 0.0 { 0.26 } else { 0.2 };
                        (u.cos() * bw * 0.62, y)
                    })
                    .collect();
                fill_poly(pixmap, &tongue, rgb(COL_TONGUE, a_u8));

                if m_open > 0.35 {
                    for &side in &[1.0f32, -1.0] {
                        let fang = [
                            (side * bw * 0.74, q_y - 0.5 * m_open),
                            (side * bw * 0.34, q_y + 0.3 * m_open),
                            (side * bw * 0.52, q_y - 4.2 * m_open),
                        ];
                        fill_poly(pixmap, &fang, Color::from_rgba8(255, 255, 255, a_u8));
                    }
                }
            }
        }

        // Forehead 3D-projected 8-spoke Loading Spinner
        let spin_vis = clamp(pose.spinner.alpha, 0.0, 1.0)
            * smoothstep(-0.5, -0.15, skel.head_axes.z.y * SE + skel.head_axes.z.z * CE);
        if spin_vis > 0.01 {
            let proj_s = self.make_decal(skel, 0.0, SPIN_EL, 5.0);
            let half_bar = (SPOKE_L - SPOKE_W) * 0.5;
            let cap_r = SPOKE_W * 0.5;
            let phase = pose.spinner.phase.rem_euclid(1.0);

            for q in 0..8usize {
                let ang = (q as f32 / 8.0) * TAU;
                let sa = ang.sin();
                let ca = ang.cos();
                let map_pt = |ox: f32, oy: f32| proj_s(-(sa * ox) - ca * oy, ca * ox - sa * oy);
                let center = map_pt(SPIN_R, 0.0);
                let vis = if center.ok { smoothstep(0.16, 0.42, center.f) } else { 0.0 };
                if vis < 0.02 {
                    continue;
                }
                let k = (phase - q as f32 / 8.0).rem_euclid(1.0);
                let n = smoothstep(0.12, 0.98, k);
                let c0 = pal.spin[0];
                let c1 = pal.spin[1];
                let r = mix(c0[0] as f32, c1[0] as f32, n).round() as u8;
                let g = mix(c0[1] as f32, c1[1] as f32, n).round() as u8;
                let b = mix(c0[2] as f32, c1[2] as f32, n).round() as u8;
                let a = (spin_vis * vis * 255.0).round() as u8;

                let mut pb = PathBuilder::new();
                for o in 0..14usize {
                    let sgn = if o < 7 { 1.0 } else { -1.0 };
                    let ta = ((o % 7) as f32 / 6.0) * PI - PI * 0.5 + if sgn < 0.0 { PI } else { 0.0 };
                    let pt = map_pt(SPIN_R + sgn * half_bar + ta.cos() * cap_r, ta.sin() * cap_r);
                    if o == 0 {
                        pb.move_to(pt.u, pt.v);
                    } else {
                        pb.line_to(pt.u, pt.v);
                    }
                }
                pb.close();
                if let Some(path) = pb.finish() {
                    fill_path(pixmap, &path, Color::from_rgba8(r, g, b, a), tf, None);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum FieldSrc {
    Merged,
    Part(usize),
}

#[derive(Clone, Copy)]
struct DecalPt {
    u: f32,
    v: f32,
    f: f32,
    ok: bool,
}

fn stroke_decal(
    pixmap: &mut Pixmap,
    pts: &[DecalPt],
    closed: bool,
    base_w: f32,
    min_w: f32,
    color: Color,
    tf: Transform,
) {
    let a = pts.len();
    let mut sum_f = 0.0f32;
    let mut ok_cnt = 0usize;
    for pt in pts {
        if pt.ok {
            sum_f += pt.f;
            ok_cnt += 1;
        }
    }
    if ok_cnt < 2 {
        return;
    }
    let lw = min_w.max(base_w * (0.45 + 0.55 * clamp((sum_f / ok_cnt as f32) * 1.15, 0.0, 1.0)));
    let mut pb = PathBuilder::new();
    if closed && ok_cnt == a {
        for (i, pt) in pts.iter().enumerate() {
            if i == 0 {
                pb.move_to(pt.u, pt.v);
            } else {
                pb.line_to(pt.u, pt.v);
            }
        }
        pb.close();
    } else {
        let mut g = 0usize;
        if closed {
            while g < a && pts[g].ok {
                g += 1;
            }
            if g == a {
                g = 0;
            }
        }
        let mut pen_down = false;
        for s in 0..a {
            let pt = pts[(g + s) % a];
            if pt.ok {
                if pen_down {
                    pb.line_to(pt.u, pt.v);
                } else {
                    pb.move_to(pt.u, pt.v);
                    pen_down = true;
                }
            } else {
                pen_down = false;
            }
        }
    }
    if let Some(path) = pb.finish() {
        stroke_round(pixmap, &path, color, lw, tf);
    }
}

fn contours_to_path(loops: &[Vec<f32>]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut any = false;
    for lp in loops {
        let f = lp.len();
        if f < 6 {
            continue;
        }
        any = true;
        pb.move_to((lp[f - 2] + lp[0]) * 0.5, (lp[f - 1] + lp[1]) * 0.5);
        let mut k = 0;
        while k < f {
            let a = (k + 2) % f;
            pb.quad_to(lp[k], lp[k + 1], (lp[k] + lp[a]) * 0.5, (lp[k + 1] + lp[a + 1]) * 0.5);
            k += 2;
        }
        pb.close();
    }
    if any {
        pb.finish()
    } else {
        None
    }
}

// =============================================================================
// Back & Front Sticker VFX (`qV`, `yV`, `cV`)
// =============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum FxLayer {
    Back,
    Front,
}

fn draw_fx(
    pixmap: &mut Pixmap,
    pose: &Pose,
    skel: &SolvedSkeleton,
    layer: FxLayer,
    view: Option<[f32; 4]>,
    tf: Transform,
) {
    let fx = pose.fx;
    if !(fx.zzz > 0.01
        || fx.hearts > 0.01
        || fx.stars > 0.01
        || fx.impact_l > 0.01
        || fx.impact_r > 0.01
        || fx.purr > 0.01
        || fx.meow > 0.01)
    {
        return;
    }

    let g = fx.phase.rem_euclid(1.0);
    let front_pass = layer != FxLayer::Back;
    let back_pass = layer != FxLayer::Front;
    let head_2d = project(skel.head);

    // 1. 5 Orbiting 3D amber stars (depth-sorted into back and front layers)
    if fx.stars > 0.01 {
        let rad = 24.0 * (0.7 + 0.3 * fx.stars);
        let ty = skel.head.y + 40.0;
        let mut pts = [Vec3::ZERO; 5];
        for (m, pt) in pts.iter_mut().enumerate() {
            let p = (m as f32 / 5.0 + g) * TAU;
            *pt = Vec3::new(
                skel.head.x + p.cos() * rad,
                ty + 1.5 * (p * 2.0).sin(),
                skel.head.z + p.sin() * rad,
            );
        }
        pts.sort_by(|a, b| a.z.total_cmp(&b.z));
        let alpha = (clamp(fx.stars * 1.5, 0.0, 1.0) * 255.0).round() as u8;
        for m in pts {
            if if m.z < skel.head.z { !back_pass } else { !front_pass } {
                continue;
            }
            let jp = project(m);
            let u = 4.1 * (0.85 + 0.15 * (m.z - skel.head.z) / rad) * mix(0.4, 1.0, fx.stars);
            let mut pb = PathBuilder::new();
            for d in 0..10 {
                let ang = -PI * 0.5 + d as f32 * (PI / 5.0);
                let k = if (d & 1) != 0 { u * 0.52 } else { u };
                let px = jp.x + ang.cos() * k;
                let py = jp.y + ang.sin() * k;
                if d == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
            }
            pb.close();
            if let Some(p) = pb.finish() {
                stroke_round(pixmap, &p, rgb(COL_STICKER, alpha), 2.6, tf);
                fill_path(pixmap, &p, rgb(COL_AMBER, alpha), tf, None);
            }
        }
    }

    // 2. Floating Zzz (front layer)
    if front_pass && fx.zzz > 0.01 {
        for b in 0..3 {
            let u = (g + b as f32 / 3.0) % 1.0;
            let t = smoothstep(0.0, 0.18, u) * (1.0 - smoothstep(0.72, 1.0, u)) * fx.zzz;
            if t < 0.02 {
                continue;
            }
            let q = mix(2.4, 5.4, u);
            let mx = head_2d.x + 17.0 + u * 17.0 + (u * 7.0).sin() * 2.2;
            let my = head_2d.y - 20.0 - u * 30.0;
            let rot = (-0.14 + 0.1 * (u * 6.0).sin()).to_degrees();
            let a_u8 = (t * 255.0).round() as u8;
            let lw = mix(1.5, 2.2, u);
            let z_tf = Transform::from_rotate(rot)
                .post_translate(mx, my)
                .post_concat(tf);
            let mut pb = PathBuilder::new();
            pb.move_to(-q * 0.8, -q);
            pb.line_to(q * 0.8, -q);
            pb.line_to(-q * 0.8, q);
            pb.line_to(q * 0.8, q);
            if let Some(p) = pb.finish() {
                stroke_round(pixmap, &p, rgb(COL_STICKER, a_u8), lw + 2.6, z_tf);
                stroke_round(pixmap, &p, Color::from_rgba8(0x3a, 0x3a, 0x3a, a_u8), lw, z_tf);
            }
        }
    }

    // 3. Floating amber hearts (front layer)
    if front_pass && fx.hearts > 0.01 {
        for b in 0..3 {
            let u = (g + b as f32 / 3.0) % 1.0;
            let t = smoothstep(0.0, 0.15, u) * (1.0 - smoothstep(0.7, 1.0, u)) * fx.hearts;
            if t < 0.02 {
                continue;
            }
            let side = if b == 1 { -1.0 } else { 1.0 };
            let m = mix(2.6, 4.8, smoothstep(0.0, 0.5, u));
            let px = head_2d.x + side * (22.0 + 9.0 * u + 2.5 * (u * 9.0 + b as f32).sin());
            let py = head_2d.y - 14.0 - u * 32.0;
            let rot = (0.16 * (u * 8.0 + b as f32).sin()).to_degrees();
            let a_u8 = (t * 255.0).round() as u8;
            let h_tf = Transform::from_scale(m, m)
                .post_rotate(rot)
                .post_translate(px, py)
                .post_concat(tf);
            let mut pb = PathBuilder::new();
            pb.move_to(0.0, 1.0);
            pb.cubic_to(-1.5, -0.05, -1.15, -1.15, -0.5, -1.05);
            pb.cubic_to(-0.2, -1.0, 0.0, -0.75, 0.0, -0.5);
            pb.cubic_to(0.0, -0.75, 0.2, -1.0, 0.5, -1.05);
            pb.cubic_to(1.15, -1.15, 1.5, -0.05, 0.0, 1.0);
            pb.close();
            if let Some(p) = pb.finish() {
                stroke_round(pixmap, &p, rgb(COL_STICKER, a_u8), 2.6 / m, h_tf);
                fill_path(pixmap, &p, rgb(COL_AMBER, a_u8), h_tf, None);
            }
        }
    }

    // 4. Hand-drawn boiling comic MEOW / MEOW! bubble (front layer)
    if front_pass && fx.meow > 0.01 {
        draw_meow_bubble(pixmap, skel, pose, view, tf);
    }

    // 5. Purr vibration arcs (back layer)
    if back_pass && fx.purr > 0.01 {
        let b = project(skel.chest.lerp(skel.head, 0.15));
        let q_min = (skel.pelvis.x - 17.0)
            .min(skel.chest.x - 18.0)
            .min(head_2d.x - 24.0);
        let m_max = (skel.pelvis.x + 17.0)
            .max(skel.chest.x + 18.0)
            .max(head_2d.x + 24.0);
        for &p_side in &[-1.0f32, 1.0] {
            for j in 0..3 {
                let u = (g * 2.0 + j as f32 / 3.0) % 1.0;
                let rad = 29.0 + u * 11.0;
                let alpha = smoothstep(0.0, 0.25, u) * (1.0 - smoothstep(0.55, 1.0, u)) * fx.purr;
                if alpha < 0.02 {
                    continue;
                }
                let cx = if p_side > 0.0 { m_max - 24.0 } else { q_min + 24.0 };
                let a0 = if p_side > 0.0 { -0.3 } else { PI - 0.3 };
                let a1 = if p_side > 0.0 { 0.3 } else { PI + 0.3 };
                let mut pb = PathBuilder::new();
                for s in 0..=12 {
                    let ang = mix(a0, a1, s as f32 / 12.0);
                    let px = cx + ang.cos() * rad;
                    let py = b.y + ang.sin() * rad;
                    if s == 0 {
                        pb.move_to(px, py);
                    } else {
                        pb.line_to(px, py);
                    }
                }
                if let Some(path) = pb.finish() {
                    stroke_round(
                        pixmap,
                        &path,
                        rgb(COL_GREY, (alpha * 255.0).round() as u8),
                        1.5,
                        tf,
                    );
                }
            }
        }
    }

    // 6. 5-ray ground-projected paw impact burst
    let w_fwd = skel.frame.dir(Vec3::new(0.0, 0.0, 1.0));
    let imp_l = fx.impact_l;
    let imp_r = fx.impact_r;
    let both = imp_l > 0.01 && imp_r > 0.01;
    let show_imp = if w_fwd.z > 0.1 { front_pass } else { back_pass };
    if show_imp && (imp_l > 0.01 || imp_r > 0.01) {
        let mut items: Vec<(f32, Vec3)> = Vec::with_capacity(2);
        if both {
            items.push((imp_l.max(imp_r), skel.legs[0].foot.lerp(skel.legs[1].foot, 0.5)));
        } else {
            if imp_l > 0.01 {
                items.push((imp_l, skel.legs[0].foot));
            }
            if imp_r > 0.01 {
                items.push((imp_r, skel.legs[1].foot));
            }
        }
        let base_ang = w_fwd.x.atan2(w_fwd.z);
        for (b, foot) in items {
            let m = (if both { 17.0 } else { 11.0 }) + (1.0 - b) * 7.0;
            let p = (3.0 + 5.0 * b) * if both { 1.15 } else { 1.0 };
            let alpha = (clamp(b * 1.8, 0.0, 1.0) * 255.0).round() as u8;
            let mut pb = PathBuilder::new();
            for d in -2..=2i32 {
                let u = base_ang + d as f32 * 0.62;
                let k = if (d & 1) != 0 { 0.6 } else { 1.0 };
                let sn = u.sin();
                let cs = u.cos();
                pb.move_to(foot.x + sn * m, (foot.z + cs * m) * SE - pose.root.y * CE);
                pb.line_to(
                    foot.x + sn * (m + p * k),
                    (foot.z + cs * (m + p * k)) * SE - pose.root.y * CE,
                );
            }
            if let Some(path) = pb.finish() {
                stroke_round(pixmap, &path, rgb(COL_STICKER, alpha), 4.4, tf);
                stroke_round(pixmap, &path, Color::from_rgba8(0x2b, 0x2b, 0x2b, alpha), 2.0, tf);
            }
        }
    }
}

#[inline]
fn hash_jitter(e: f32) -> f32 {
    let r = ((e as f64) * 127.1 + 3.7).sin() * 43758.5453;
    ((r - r.floor()) * 2.0 - 1.0) as f32
}

/// Variable-width hand-drawn ink ribbon (`cV`).
fn draw_ink_line(pixmap: &mut Pixmap, pts: &[[f32; 2]], width_fn: impl Fn(f32) -> f32, col: Color, tf: Transform) {
    let f = pts.len();
    if f < 2 {
        return;
    }
    let mut left = Vec::with_capacity(f);
    let mut right = Vec::with_capacity(f);
    for (h, &pt) in pts.iter().enumerate() {
        let g = pts[h.saturating_sub(1)];
        let e = pts[(h + 1).min(f - 1)];
        let s = (e[0] - g[0]).hypot(e[1] - g[1]).max(1e-6);
        let hw = width_fn(h as f32 / (f - 1) as f32) * 0.5;
        let mx = -(e[1] - g[1]) / s * hw;
        let my = (e[0] - g[0]) / s * hw;
        left.push([pt[0] + mx, pt[1] + my]);
        right.push([pt[0] - mx, pt[1] - my]);
    }
    let mut pb = PathBuilder::new();
    for (i, p) in left.iter().enumerate() {
        if i == 0 {
            pb.move_to(p[0], p[1]);
        } else {
            pb.line_to(p[0], p[1]);
        }
    }
    for p in right.iter().rev() {
        pb.line_to(p[0], p[1]);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, col, tf, None);
    }
    for (pt, u) in [(pts[0], 0.0f32), (pts[f - 1], 1.0f32)] {
        if let Some(c) = PathBuilder::from_circle(pt[0], pt[1], (width_fn(u) * 0.5).max(0.2)) {
            fill_path(pixmap, &c, col, tf, None);
        }
    }
}

/// Exact hand-drawn boiling speech bubble (`yV`) for `"MEOW"` / `"MEOW!"`.
fn draw_meow_bubble(
    pixmap: &mut Pixmap,
    skel: &SolvedSkeleton,
    pose: &Pose,
    view: Option<[f32; 4]>,
    tf: Transform,
) {
    let loud = clamp(pose.fx.loud, 0.0, 1.0);
    let meow = clamp(pose.fx.meow, 0.0, 1.0);
    let alpha = smoothstep(0.05, 0.4, meow);
    if alpha <= 0.01 {
        return;
    }
    let a_u8 = (alpha * 255.0).round() as u8;

    let letters: &[char] = if loud > 0.5 {
        &['M', 'E', 'O', 'W', '!']
    } else {
        &['M', 'E', 'O', 'W']
    };
    let letter_w = |ch: char| -> f32 {
        match ch {
            'M' => 10.6,
            'E' => 6.6,
            'O' => 9.4,
            'W' => 12.0,
            '!' => 1.2,
            _ => 8.0,
        }
    };
    let gap = 3.1f32;
    let boil = pose.fx.boil * 31.0;
    let s = mix(0.72, 1.0, loud) * mix(0.35, 1.0, meow);
    let word_w: f32 = letters.iter().map(|&c| letter_w(c) + gap).sum::<f32>() - gap;
    let rx = (word_w * 0.5 + 10.5) * s;
    let ry = 13.6 * s;
    let head_2d = project(skel.head);
    let dir_x = clamp(skel.head_axes.z.x / HEAD_SCALE * 1.5, -1.0, 1.0);
    let mut cx = head_2d.x + dir_x * 24.0;
    let mut cy = head_2d.y - 53.5 - 4.0 * loud;
    if let Some(v) = view {
        cx = clamp(cx, v[0] + rx + 5.0, v[2] - rx - 5.0);
        cy = clamp(cy, v[1] + ry + 4.5, v[3]);
    }

    let wobble = |dx: f32, dy: f32, kx: f32, ky: f32, ang: f32, seed: f32, amp: f32| -> [f32; 2] {
        let ca = ang.cos();
        let sa = ang.sin();
        let aa = 1.0
            + amp
                * ((2.0 * ang + seed).sin() * 0.5
                    + (3.0 * ang + seed * 1.7).sin() * 0.35
                    + (5.0 * ang + seed * 2.3).sin() * 0.18);
        let exp = if kx > 9.0 * s { 0.86 } else { 1.0 };
        [
            dx + ca.signum() * ca.abs().powf(exp) * kx * aa,
            dy + sa.signum() * sa.abs().powf(exp) * ky * aa,
        ]
    };

    let draw_blob = |pixmap: &mut Pixmap,
                     dx: f32,
                     dy: f32,
                     kx: f32,
                     ky: f32,
                     seed: f32,
                     amp: f32,
                     over: f32,
                     lw: f32| {
        let steps = if kx > 9.0 * s { 64usize } else { 24usize };
        let start_a = -2.2f32;
        let mut pb = PathBuilder::new();
        for c in 0..steps {
            let pt = wobble(dx, dy, kx, ky, start_a + (c as f32 / steps as f32) * TAU, seed, amp);
            if c == 0 {
                pb.move_to(pt[0], pt[1]);
            } else {
                pb.line_to(pt[0], pt[1]);
            }
        }
        pb.close();
        if let Some(path) = pb.finish() {
            fill_path(pixmap, &path, Color::from_rgba8(255, 255, 255, a_u8), tf, None);
            if kx < 9.0 * s {
                stroke_round(pixmap, &path, Color::from_rgba8(255, 255, 255, a_u8), lw + 3.0 * s, tf);
            }
        }
        let mut ring = Vec::with_capacity(steps + 1);
        for c in 0..=steps {
            let d = c as f32 / steps as f32;
            let ba = start_a + d * (TAU + over);
            let wa = wobble(dx, dy, kx, ky, ba, seed, amp);
            let x = 1.0 + amp * 1.5 * (smoothstep(0.8, 1.0, d) - smoothstep(0.86, 1.0, 1.0 - d) * 0.5);
            ring.push([dx + (wa[0] - dx) * x, dy + (wa[1] - dy) * x]);
        }
        draw_ink_line(
            pixmap,
            &ring,
            |u| {
                lw * (0.8 + 0.3 * (u * 9.0 + seed).sin() * (u * 4.0 + 1.0).sin())
                    * (0.45 + 0.55 * smoothstep(0.0, 0.09, u.min(1.0 - u)))
            },
            rgb(COL_INK, a_u8),
            tf,
        );
    };

    let q_tx = head_2d.x + dir_x * 5.0;
    let mx = cx + clamp((q_tx - cx) * 0.55, -rx * 0.62, rx * 0.62);
    let p_y = ry * (1.0 - ((mx - cx) / rx.max(1e-3)).powi(2)).max(0.0).sqrt() + 1.2 * s;
    let j_x = clamp(q_tx - mx, -8.0, 8.0) * s;

    draw_blob(pixmap, mx + j_x * 0.35, cy + p_y + 4.6 * s, 3.9 * s, 3.0 * s, 1.3 + boil, 0.1, 0.4, 1.7 * s);
    draw_blob(pixmap, mx + j_x, cy + p_y + 11.2 * s, 2.2 * s, 1.8 * s, 4.1 + boil, 0.1, 0.4, 1.4 * s);
    draw_blob(pixmap, cx, cy, rx, ry, 0.6 + boil * 0.4, 0.045, 0.3, 3.0 * s);

    // Hand-drawn jittered MEOW / MEOW! strokes (`Yq`)
    const TILTS: [[f32; 2]; 5] = [[-7.0, 0.7], [4.0, -0.8], [-3.0, 0.5], [6.0, -0.3], [9.0, -0.9]];
    let strokes_for = |ch: char| -> &'static [&'static [[f32; 2]]] {
        match ch {
            'M' => &[&[[0.2, 10.3], [0.9, 0.1], [4.7, 6.6], [8.5, -0.3], [9.5, 10.0]]],
            'E' => &[
                &[[6.3, 0.2], [0.5, 0.0], [0.0, 9.8], [6.6, 10.1]],
                &[[-0.3, 5.1], [5.3, 4.6]],
            ],
            'O' => &[&[
                [5.4, -0.2], [1.5, 0.9], [-0.1, 5.2], [1.8, 9.4], [5.2, 10.1],
                [8.8, 8.0], [9.3, 4.0], [7.3, 0.6], [4.0, 0.1],
            ]],
            'W' => &[&[[0.0, -0.2], [2.8, 10.1], [6.0, 2.6], [8.9, 9.8], [12.1, -0.6]]],
            '!' => &[&[[0.9, -0.9], [0.4, 6.3]], &[[0.1, 9.7], [0.4, 10.0]]],
            _ => &[],
        }
    };

    let mut cur_x = cx - word_w * 0.5 * s;
    for (u_idx, &ch) in letters.iter().enumerate() {
        let kw = letter_w(ch);
        let tilt = TILTS[u_idx % TILTS.len()];
        let ang = (tilt[0] + 1.6 * hash_jitter(u_idx as f32 + boil)) * PI / 180.0;
        let ca = ang.cos();
        let sa = ang.sin();
        for (aa, stroke) in strokes_for(ch).iter().enumerate() {
            let pts: Vec<[f32; 2]> = stroke
                .iter()
                .enumerate()
                .map(|(d, &[sx, sy])| {
                    let ba = (u_idx * 40 + aa * 9 + d) as f32 + boil;
                    let wx = (sx - kw * 0.5 + hash_jitter(ba) * 0.32) * s;
                    let wy = (sy - 5.0 + hash_jitter(ba + 0.5) * 0.32) * s;
                    [
                        cur_x + kw * 0.5 * s + wx * ca - wy * sa,
                        cy + tilt[1] * s + wx * sa + wy * ca,
                    ]
                })
                .collect();
            let lw = (2.45 + 0.35 * hash_jitter((u_idx * 3 + aa) as f32)) * s;
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0][0], pts[0][1]);
            for ra in 1..pts.len() {
                let prev = pts[ra - 1];
                let curr = pts[ra];
                if ch == 'O' {
                    if let Some(&next) = pts.get(ra + 1) {
                        pb.quad_to(curr[0], curr[1], (curr[0] + next[0]) * 0.5, (curr[1] + next[1]) * 0.5);
                    } else {
                        pb.line_to(curr[0], curr[1]);
                    }
                } else {
                    let ba = 0.045 * hash_jitter((u_idx * 7 + aa * 3 + ra) as f32);
                    pb.quad_to(
                        (prev[0] + curr[0]) * 0.5 - (curr[1] - prev[1]) * ba,
                        (prev[1] + curr[1]) * 0.5 + (curr[0] - prev[0]) * ba,
                        curr[0],
                        curr[1],
                    );
                }
            }
            if let Some(path) = pb.finish() {
                stroke_round(pixmap, &path, rgb(COL_INK, a_u8), lw, tf);
            }
        }
        cur_x += (kw + gap) * s;
    }
}

/// Exact reference `Show Bones` debug overlay (`xV`).
fn draw_debug_bones(pixmap: &mut Pixmap, skel: &SolvedSkeleton, scale: f32, tf: Transform) {
    let inv = 1.0 / scale.max(0.1);
    let draw_chain = |pixmap: &mut Pixmap, pts: &[Vec3], col: Color| {
        let proj: Vec<ProjPt> = pts.iter().map(|&p| project(p)).collect();
        let mut pb = PathBuilder::new();
        for (i, p) in proj.iter().enumerate() {
            if i == 0 {
                pb.move_to(p.x, p.y);
            } else {
                pb.line_to(p.x, p.y);
            }
        }
        if let Some(path) = pb.finish() {
            stroke_round(pixmap, &path, col, 1.1f32.max(1.4 * inv), tf);
        }
        let r = 1.15f32.max(1.5 * inv);
        let sw = 0.5f32.max(0.7 * inv);
        for p in &proj {
            if let Some(c) = PathBuilder::from_circle(p.x, p.y, r) {
                fill_path(pixmap, &c, Color::WHITE, tf, None);
                stroke_round(pixmap, &c, col, sw, tf);
            }
        }
    };

    let cyan = Color::from_rgba8(0x33, 0xb5, 0xe5, 255);
    let pink = Color::from_rgba8(0xff, 0x5d, 0x73, 255);
    let purple = Color::from_rgba8(0xb0, 0x7c, 0xff, 255);
    let green = Color::from_rgba8(0x5f, 0xd3, 0x8d, 255);
    let gold = rgb(COL_AMBER, 255);

    draw_chain(
        pixmap,
        &[skel.chest, skel.legs[0].hip, skel.legs[0].knee, skel.legs[0].paw, skel.legs[0].toe],
        cyan,
    );
    draw_chain(
        pixmap,
        &[skel.pelvis, skel.legs[2].hip, skel.legs[2].knee, skel.legs[2].paw, skel.legs[2].toe],
        cyan,
    );
    draw_chain(
        pixmap,
        &[skel.chest, skel.legs[1].hip, skel.legs[1].knee, skel.legs[1].paw, skel.legs[1].toe],
        pink,
    );
    draw_chain(
        pixmap,
        &[skel.pelvis, skel.legs[3].hip, skel.legs[3].knee, skel.legs[3].paw, skel.legs[3].toe],
        pink,
    );
    let mut tail_chain = Vec::with_capacity(TAIL_N + 2);
    tail_chain.push(skel.pelvis);
    tail_chain.extend_from_slice(&skel.tail);
    draw_chain(pixmap, &tail_chain, purple);
    draw_chain(pixmap, &[skel.head, skel.ear_l.base, skel.ear_l.tip], green);
    draw_chain(pixmap, &[skel.head, skel.ear_r.base, skel.ear_r.tip], green);
    draw_chain(pixmap, &[skel.pelvis, skel.spine, skel.chest, skel.neck, skel.head], gold);
}

/// Exact foreshortened elliptical click ground ripple (`I` in `app.js`).
pub fn draw_click_ripples(
    pixmap: &mut Pixmap,
    ripples: &[ClickRipple],
    cat_screen: (f32, f32),
    total_scale: f32,
    dpi_scale: f32,
    sub: (f32, f32),
) {
    let base_tf = Transform::from_translate(sub.0, sub.1);
    let dpi = dpi_scale.max(0.5);
    let pad = 8.0 * dpi;
    for r in ripples {
        let i = clamp(r.age / 0.5, 0.0, 1.0);
        let h = 1.0 - (1.0 - i).powi(3);
        let g = r.scale * (8.0 + 34.0 * h);
        let rx = ANCHOR_X * total_scale + (r.x - cat_screen.0);
        let ry = ANCHOR_Y * total_scale + (r.y - cat_screen.1);
        if rx < -g - pad
            || rx > pixmap.width() as f32 + g + pad
            || ry < -g - pad
            || ry > pixmap.height() as f32 + g + pad
        {
            continue;
        }
        if let Some(p) = oval_path(rx, ry, g, g * SE) {
            let fill_a = (0.07 * (1.0 - i) * 255.0).round() as u8;
            let stroke_a = ((1.0 - i) * 255.0).round() as u8;
            fill_path(pixmap, &p, Color::from_rgba8(0, 0, 0, fill_a), base_tf, None);
            stroke_round(
                pixmap,
                &p,
                rgb(COL_STICKER, stroke_a),
                (2.5 * (1.0 - i) + 0.5) * dpi,
                base_tf,
            );
        }
    }
}

/// Exact 3-ring translucent cursor-away indicator (`EA` in `app.js`) drawn centered in a
/// cursor-anchored layered buffer (never clipped regardless of distance from the cat).
pub fn draw_away_dot_centered(pixmap: &mut Pixmap, dpi_scale: f32, sub_x: f32, sub_y: f32, alpha: f32) {
    if alpha < 0.02 {
        return;
    }
    let gx = pixmap.width() as f32 * 0.5 + sub_x;
    let gy = pixmap.height() as f32 * 0.5 + sub_y;
    for (r, a) in [(7.5f32, 0.10f32), (6.0, 0.18), (4.5, 0.32)] {
        if let Some(c) = PathBuilder::from_circle(gx, gy, r * dpi_scale) {
            fill_path(
                pixmap,
                &c,
                Color::from_rgba8(60, 60, 58, (a * alpha * 255.0).round() as u8),
                Transform::identity(),
                None,
            );
        }
    }
}

/// Crisp system-tray / app icon matching the exact SVG favicon of `cat-cursor-xi.vercel.app`.
pub fn render_tray_icon(size: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("valid tray icon size");
    let s = size as f32 / 64.0;
    let tf = Transform::from_translate(-1.57, -2.11).post_scale(s * (64.0 / 61.39), s * (64.0 / 61.39));

    let mut pb = PathBuilder::new();
    pb.move_to(9.0, 6.0);
    pb.cubic_to(8.0, 5.0, 6.0, 6.0, 6.0, 8.0);
    pb.line_to(9.0, 41.0);
    pb.cubic_to(10.0, 50.0, 18.0, 54.0, 27.0, 53.0);
    pb.line_to(38.0, 52.0);
    pb.cubic_to(41.0, 56.0, 45.0, 60.0, 51.0, 60.0);
    pb.cubic_to(56.0, 60.0, 60.0, 56.0, 58.0, 52.0);
    pb.cubic_to(57.0, 50.0, 54.0, 50.0, 53.0, 52.0);
    pb.cubic_to(52.0, 54.0, 49.0, 53.0, 47.0, 50.0);
    pb.cubic_to(52.0, 45.0, 53.0, 39.0, 51.0, 33.0);
    pb.line_to(52.0, 17.0);
    pb.cubic_to(52.0, 14.0, 49.0, 13.0, 47.0, 15.0);
    pb.line_to(37.0, 24.0);
    pb.cubic_to(34.0, 23.0, 31.0, 23.0, 28.0, 24.0);
    pb.close();

    if let Some(body) = pb.finish() {
        stroke_round(&mut pixmap, &body, rgb(COL_STICKER, 255), 7.0, tf);
        fill_path(&mut pixmap, &body, rgb(COL_STICKER, 255), tf, None);
        fill_path(&mut pixmap, &body, rgb(COL_INK, 255), tf, None);
    }
    for (cx, cy) in [(21.0, 37.0), (37.0, 36.0)] {
        if let Some(eye) = PathBuilder::from_circle(cx, cy, 4.6) {
            stroke_round(&mut pixmap, &eye, Color::from_rgba8(0xE9, 0xB5, 0x3A, 255), 3.0, tf);
        }
    }
    pixmap
}

#[inline]
fn rgb(c: [u8; 3], a: u8) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], a)
}

fn fill_path(pixmap: &mut Pixmap, path: &Path, color: Color, tf: Transform, mask: Option<&Mask>) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(path, &paint, FillRule::Winding, tf, mask);
}

fn stroke_round(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32, tf: Transform) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, tf, None);
}

fn oval_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    let k = 0.552_284_8;
    let ox = rx * k;
    let oy = ry * k;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry);
    pb.cubic_to(cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy);
    pb.cubic_to(cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry);
    pb.close();
    pb.finish()
}
