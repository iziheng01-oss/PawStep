use std::f32::consts::PI;

pub const DEG: f32 = PI / 180.0;
pub const TAU: f32 = std::f32::consts::TAU;

#[inline]
pub fn wrap_angle(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

#[inline]
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn frac(x: f32) -> f32 {
    x - x.floor()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub pivot_y: f32,
    pub squash: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PelvisPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChestPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EarPose {
    pub pitch: f32,
    pub splay: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub curl: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TailPose {
    pub lift: f32,
    pub side: f32,
    pub curl_up: f32,
    pub curl_side: f32,
    pub wave: f32,
    pub phase: f32,
    pub ground: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyesPose {
    pub open: f32,
    pub look_x: f32,
    pub look_y: f32,
    pub happy: f32,
    pub dizzy: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouthPose {
    pub open: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpinnerPose {
    pub alpha: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowPose {
    pub alpha: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxPose {
    pub zzz: f32,
    pub hearts: f32,
    pub stars: f32,
    pub impact_l: f32,
    pub impact_r: f32,
    pub purr: f32,
    pub meow: f32,
    pub loud: f32,
    pub boil: f32,
    pub phase: f32,
}

/// Complete 3D pose matching `CatPose.rest()` 1:1.
/// Coordinate system: +X = cat's left, +Y = up, +Z = forward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub root: RootPose,
    pub pelvis: PelvisPose,
    pub chest: ChestPose,
    pub head: HeadPose,
    pub ear_l: EarPose,
    pub ear_r: EarPose,
    pub leg_fl: LegPose,
    pub leg_fr: LegPose,
    pub leg_bl: LegPose,
    pub leg_br: LegPose,
    pub tail: TailPose,
    pub eyes: EyesPose,
    pub mouth: MouthPose,
    pub spinner: SpinnerPose,
    pub shadow: ShadowPose,
    pub fx: FxPose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegId {
    FL = 0,
    FR = 1,
    BL = 2,
    BR = 3,
}

pub const ALL_LEGS: [LegId; 4] = [LegId::FL, LegId::FR, LegId::BL, LegId::BR];

impl LegId {
    #[inline]
    pub fn opposite(self) -> Self {
        match self {
            LegId::FL => LegId::FR,
            LegId::FR => LegId::FL,
            LegId::BL => LegId::BR,
            LegId::BR => LegId::BL,
        }
    }

    #[inline]
    pub fn is_front(self) -> bool {
        matches!(self, LegId::FL | LegId::FR)
    }

    #[inline]
    pub fn side(self) -> f32 {
        match self {
            LegId::FL | LegId::BL => 1.0,
            LegId::FR | LegId::BR => -1.0,
        }
    }
}

pub const FULL_DIM: usize = 70;
pub const BLEND_DIM: usize = 66;
pub const BLEND_ROOT_YAW_IDX: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartGroup {
    Other,
    Head,
    EarL,
    EarR,
    Tail,
}

impl Default for Pose {
    fn default() -> Self {
        Self::rest()
    }
}

impl Pose {
    pub fn rest() -> Self {
        Self {
            root: RootPose {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
                pivot_y: 0.0,
                squash: 1.0,
            },
            pelvis: PelvisPose {
                x: 0.0,
                y: 25.0,
                z: -15.0,
                roll: 0.0,
            },
            chest: ChestPose {
                x: 0.0,
                y: 27.0,
                z: 13.0,
                roll: 0.0,
            },
            head: HeadPose {
                x: 0.0,
                y: 50.0,
                z: 22.0,
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
            },
            ear_l: EarPose {
                pitch: 0.0,
                splay: 0.0,
            },
            ear_r: EarPose {
                pitch: 0.0,
                splay: 0.0,
            },
            leg_fl: LegPose {
                x: 10.0,
                y: 0.0,
                z: 17.0,
                curl: 0.0,
            },
            leg_fr: LegPose {
                x: -10.0,
                y: 0.0,
                z: 17.0,
                curl: 0.0,
            },
            leg_bl: LegPose {
                x: 10.0,
                y: 0.0,
                z: -17.0,
                curl: 0.0,
            },
            leg_br: LegPose {
                x: -10.0,
                y: 0.0,
                z: -17.0,
                curl: 0.0,
            },
            tail: TailPose {
                lift: 35.0 * DEG,
                side: 0.0,
                curl_up: 40.0 * DEG,
                curl_side: 0.0,
                wave: 0.0,
                phase: 0.0,
                ground: 1.0,
            },
            eyes: EyesPose {
                open: 1.0,
                look_x: 0.0,
                look_y: 0.0,
                happy: 0.0,
                dizzy: 0.0,
                phase: 0.0,
            },
            mouth: MouthPose { open: 0.0 },
            spinner: SpinnerPose {
                alpha: 0.0,
                phase: 0.0,
            },
            shadow: ShadowPose {
                alpha: 1.0,
                scale: 1.0,
            },
            fx: FxPose {
                zzz: 0.0,
                hearts: 0.0,
                stars: 0.0,
                impact_l: 0.0,
                impact_r: 0.0,
                purr: 0.0,
                meow: 0.0,
                loud: 1.0,
                boil: 0.0,
                phase: 0.0,
            },
        }
    }

    #[inline]
    pub fn leg(&self, id: LegId) -> LegPose {
        match id {
            LegId::FL => self.leg_fl,
            LegId::FR => self.leg_fr,
            LegId::BL => self.leg_bl,
            LegId::BR => self.leg_br,
        }
    }

    #[inline]
    pub fn leg_mut(&mut self, id: LegId) -> &mut LegPose {
        match id {
            LegId::FL => &mut self.leg_fl,
            LegId::FR => &mut self.leg_fr,
            LegId::BL => &mut self.leg_bl,
            LegId::BR => &mut self.leg_br,
        }
    }

    /// Exact port of `CatPose.lerp(a, b, t)` with shortest-arc angle wrapping.
    pub fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let la = |x: f32, y: f32| x + wrap_angle(y - x) * t;
        Self {
            root: RootPose {
                x: mix(a.root.x, b.root.x, t),
                y: mix(a.root.y, b.root.y, t),
                z: mix(a.root.z, b.root.z, t),
                yaw: la(a.root.yaw, b.root.yaw),
                pitch: la(a.root.pitch, b.root.pitch),
                roll: la(a.root.roll, b.root.roll),
                pivot_y: mix(a.root.pivot_y, b.root.pivot_y, t),
                squash: mix(a.root.squash, b.root.squash, t),
            },
            pelvis: PelvisPose {
                x: mix(a.pelvis.x, b.pelvis.x, t),
                y: mix(a.pelvis.y, b.pelvis.y, t),
                z: mix(a.pelvis.z, b.pelvis.z, t),
                roll: mix(a.pelvis.roll, b.pelvis.roll, t),
            },
            chest: ChestPose {
                x: mix(a.chest.x, b.chest.x, t),
                y: mix(a.chest.y, b.chest.y, t),
                z: mix(a.chest.z, b.chest.z, t),
                roll: mix(a.chest.roll, b.chest.roll, t),
            },
            head: HeadPose {
                x: mix(a.head.x, b.head.x, t),
                y: mix(a.head.y, b.head.y, t),
                z: mix(a.head.z, b.head.z, t),
                yaw: la(a.head.yaw, b.head.yaw),
                pitch: mix(a.head.pitch, b.head.pitch, t),
                roll: mix(a.head.roll, b.head.roll, t),
            },
            ear_l: EarPose {
                pitch: mix(a.ear_l.pitch, b.ear_l.pitch, t),
                splay: mix(a.ear_l.splay, b.ear_l.splay, t),
            },
            ear_r: EarPose {
                pitch: mix(a.ear_r.pitch, b.ear_r.pitch, t),
                splay: mix(a.ear_r.splay, b.ear_r.splay, t),
            },
            leg_fl: LegPose {
                x: mix(a.leg_fl.x, b.leg_fl.x, t),
                y: mix(a.leg_fl.y, b.leg_fl.y, t),
                z: mix(a.leg_fl.z, b.leg_fl.z, t),
                curl: mix(a.leg_fl.curl, b.leg_fl.curl, t),
            },
            leg_fr: LegPose {
                x: mix(a.leg_fr.x, b.leg_fr.x, t),
                y: mix(a.leg_fr.y, b.leg_fr.y, t),
                z: mix(a.leg_fr.z, b.leg_fr.z, t),
                curl: mix(a.leg_fr.curl, b.leg_fr.curl, t),
            },
            leg_bl: LegPose {
                x: mix(a.leg_bl.x, b.leg_bl.x, t),
                y: mix(a.leg_bl.y, b.leg_bl.y, t),
                z: mix(a.leg_bl.z, b.leg_bl.z, t),
                curl: mix(a.leg_bl.curl, b.leg_bl.curl, t),
            },
            leg_br: LegPose {
                x: mix(a.leg_br.x, b.leg_br.x, t),
                y: mix(a.leg_br.y, b.leg_br.y, t),
                z: mix(a.leg_br.z, b.leg_br.z, t),
                curl: mix(a.leg_br.curl, b.leg_br.curl, t),
            },
            tail: TailPose {
                lift: mix(a.tail.lift, b.tail.lift, t),
                side: mix(a.tail.side, b.tail.side, t),
                curl_up: mix(a.tail.curl_up, b.tail.curl_up, t),
                curl_side: mix(a.tail.curl_side, b.tail.curl_side, t),
                wave: mix(a.tail.wave, b.tail.wave, t),
                phase: la(a.tail.phase, b.tail.phase),
                ground: mix(a.tail.ground, b.tail.ground, t),
            },
            eyes: EyesPose {
                open: mix(a.eyes.open, b.eyes.open, t),
                look_x: mix(a.eyes.look_x, b.eyes.look_x, t),
                look_y: mix(a.eyes.look_y, b.eyes.look_y, t),
                happy: mix(a.eyes.happy, b.eyes.happy, t),
                dizzy: mix(a.eyes.dizzy, b.eyes.dizzy, t),
                phase: mix(a.eyes.phase, b.eyes.phase, t),
            },
            mouth: MouthPose {
                open: mix(a.mouth.open, b.mouth.open, t),
            },
            spinner: SpinnerPose {
                alpha: mix(a.spinner.alpha, b.spinner.alpha, t),
                phase: mix(a.spinner.phase, b.spinner.phase, t),
            },
            shadow: ShadowPose {
                alpha: mix(a.shadow.alpha, b.shadow.alpha, t),
                scale: mix(a.shadow.scale, b.shadow.scale, t),
            },
            fx: FxPose {
                zzz: mix(a.fx.zzz, b.fx.zzz, t),
                hearts: mix(a.fx.hearts, b.fx.hearts, t),
                stars: mix(a.fx.stars, b.fx.stars, t),
                impact_l: mix(a.fx.impact_l, b.fx.impact_l, t),
                impact_r: mix(a.fx.impact_r, b.fx.impact_r, t),
                purr: mix(a.fx.purr, b.fx.purr, t),
                meow: mix(a.fx.meow, b.fx.meow, t),
                loud: mix(a.fx.loud, b.fx.loud, t),
                boil: mix(a.fx.boil, b.fx.boil, t),
                phase: mix(a.fx.phase, b.fx.phase, t),
            },
        }
    }

    /// Exact port of `YV(q)` mirroring left/right symmetry.
    pub fn mirror(&self) -> Self {
        let mut out = *self;
        std::mem::swap(&mut out.ear_l, &mut out.ear_r);
        std::mem::swap(&mut out.leg_fl, &mut out.leg_fr);
        std::mem::swap(&mut out.leg_bl, &mut out.leg_br);
        std::mem::swap(&mut out.fx.impact_l, &mut out.fx.impact_r);

        out.root.x = -out.root.x;
        out.root.yaw = -out.root.yaw;
        out.root.roll = -out.root.roll;
        out.pelvis.x = -out.pelvis.x;
        out.pelvis.roll = -out.pelvis.roll;
        out.chest.x = -out.chest.x;
        out.chest.roll = -out.chest.roll;
        out.head.x = -out.head.x;
        out.head.yaw = -out.head.yaw;
        out.head.roll = -out.head.roll;
        out.leg_fl.x = -out.leg_fl.x;
        out.leg_fr.x = -out.leg_fr.x;
        out.leg_bl.x = -out.leg_bl.x;
        out.leg_br.x = -out.leg_br.x;
        out.tail.side = -out.tail.side;
        out.tail.curl_side = -out.tail.curl_side;
        out.eyes.look_x = -out.eyes.look_x;
        out
    }

    pub fn to_full_vec(self) -> [f32; FULL_DIM] {
        [
            // 0..8: root
            self.root.x,
            self.root.y,
            self.root.z,
            self.root.yaw,
            self.root.pitch,
            self.root.roll,
            self.root.pivot_y,
            self.root.squash,
            // 8..12: pelvis
            self.pelvis.x,
            self.pelvis.y,
            self.pelvis.z,
            self.pelvis.roll,
            // 12..16: chest
            self.chest.x,
            self.chest.y,
            self.chest.z,
            self.chest.roll,
            // 16..22: head
            self.head.x,
            self.head.y,
            self.head.z,
            self.head.yaw,
            self.head.pitch,
            self.head.roll,
            // 22..24: earL
            self.ear_l.pitch,
            self.ear_l.splay,
            // 24..26: earR
            self.ear_r.pitch,
            self.ear_r.splay,
            // 26..42: legs FL, FR, BL, BR
            self.leg_fl.x,
            self.leg_fl.y,
            self.leg_fl.z,
            self.leg_fl.curl,
            self.leg_fr.x,
            self.leg_fr.y,
            self.leg_fr.z,
            self.leg_fr.curl,
            self.leg_bl.x,
            self.leg_bl.y,
            self.leg_bl.z,
            self.leg_bl.curl,
            self.leg_br.x,
            self.leg_br.y,
            self.leg_br.z,
            self.leg_br.curl,
            // 42..49: tail
            self.tail.lift,
            self.tail.side,
            self.tail.curl_up,
            self.tail.curl_side,
            self.tail.wave,
            self.tail.phase,
            self.tail.ground,
            // 49..55: eyes
            self.eyes.open,
            self.eyes.look_x,
            self.eyes.look_y,
            self.eyes.happy,
            self.eyes.dizzy,
            self.eyes.phase,
            // 55: mouth
            self.mouth.open,
            // 56..58: spinner
            self.spinner.alpha,
            self.spinner.phase,
            // 58..60: shadow
            self.shadow.alpha,
            self.shadow.scale,
            // 60..70: fx
            self.fx.zzz,
            self.fx.hearts,
            self.fx.stars,
            self.fx.impact_l,
            self.fx.impact_r,
            self.fx.purr,
            self.fx.meow,
            self.fx.loud,
            self.fx.boil,
            self.fx.phase,
        ]
    }

    pub fn from_full_vec(v: &[f32; FULL_DIM]) -> Self {
        Self {
            root: RootPose {
                x: v[0],
                y: v[1],
                z: v[2],
                yaw: v[3],
                pitch: v[4],
                roll: v[5],
                pivot_y: v[6],
                squash: v[7],
            },
            pelvis: PelvisPose {
                x: v[8],
                y: v[9],
                z: v[10],
                roll: v[11],
            },
            chest: ChestPose {
                x: v[12],
                y: v[13],
                z: v[14],
                roll: v[15],
            },
            head: HeadPose {
                x: v[16],
                y: v[17],
                z: v[18],
                yaw: v[19],
                pitch: v[20],
                roll: v[21],
            },
            ear_l: EarPose {
                pitch: v[22],
                splay: v[23],
            },
            ear_r: EarPose {
                pitch: v[24],
                splay: v[25],
            },
            leg_fl: LegPose {
                x: v[26],
                y: v[27],
                z: v[28],
                curl: v[29],
            },
            leg_fr: LegPose {
                x: v[30],
                y: v[31],
                z: v[32],
                curl: v[33],
            },
            leg_bl: LegPose {
                x: v[34],
                y: v[35],
                z: v[36],
                curl: v[37],
            },
            leg_br: LegPose {
                x: v[38],
                y: v[39],
                z: v[40],
                curl: v[41],
            },
            tail: TailPose {
                lift: v[42],
                side: v[43],
                curl_up: v[44],
                curl_side: v[45],
                wave: v[46],
                phase: v[47],
                ground: v[48],
            },
            eyes: EyesPose {
                open: v[49],
                look_x: v[50],
                look_y: v[51],
                happy: v[52],
                dizzy: v[53],
                phase: v[54],
            },
            mouth: MouthPose { open: v[55] },
            spinner: SpinnerPose {
                alpha: v[56],
                phase: v[57],
            },
            shadow: ShadowPose {
                alpha: v[58],
                scale: v[59],
            },
            fx: FxPose {
                zzz: v[60],
                hearts: v[61],
                stars: v[62],
                impact_l: v[63],
                impact_r: v[64],
                purr: v[65],
                meow: v[66],
                loud: v[67],
                boil: v[68],
                phase: v[69],
            },
        }
    }

    #[inline]
    pub const fn full_field_group(idx: usize) -> PartGroup {
        if idx >= 16 && idx < 22 {
            PartGroup::Head
        } else if idx >= 22 && idx < 24 {
            PartGroup::EarL
        } else if idx >= 24 && idx < 26 {
            PartGroup::EarR
        } else if idx >= 42 && idx < 49 {
            PartGroup::Tail
        } else {
            PartGroup::Other
        }
    }

    /// Pack the 66 controller-blended fields (excludes `eyes.phase`, `spinner.alpha`, `spinner.phase`, `fx.phase`).
    pub fn write_blend_vec(&self, out: &mut [f64; BLEND_DIM]) {
        let full = self.to_full_vec();
        let mut j = 0usize;
        for (i, &val) in full.iter().enumerate() {
            if matches!(i, 54 | 56 | 57 | 69) {
                continue;
            }
            out[j] = val as f64;
            j += 1;
        }
    }

    /// Apply the 66 controller-blended fields back onto `self`, preserving unblended phase/spinner fields.
    pub fn apply_blend_vec(&mut self, src: &[f64; BLEND_DIM]) {
        let mut full = self.to_full_vec();
        let mut j = 0usize;
        for (i, slot) in full.iter_mut().enumerate() {
            if matches!(i, 54 | 56 | 57 | 69) {
                continue;
            }
            *slot = src[j] as f32;
            j += 1;
        }
        *self = Self::from_full_vec(&full);
    }

    /// True if blend index `k` is an angular channel wrapped modulo 2*PI.
    #[inline]
    pub const fn blend_is_angle(k: usize) -> bool {
        matches!(k, 3 | 4 | 5 | 19 | 47)
    }

    /// True if blend index `k` belongs to the tail (gets 1.6x smoother quintic decay).
    #[inline]
    pub const fn blend_is_tail(k: usize) -> bool {
        k >= 42 && k < 49
    }
}
