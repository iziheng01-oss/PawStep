use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::pose::{
    clamp, frac, mix, smoothstep, LegId, PartGroup, Pose, DEG, FULL_DIM, TAU,
};

pub const DEFAULT_HEADING: f32 = -PI / 4.0;
pub const PAW_HIT: f32 = 0.4;
pub const PAW_REACH_X: f32 = 5.0;
pub const PAW_REACH_Z: f32 = 40.0;
pub const WALK_STRIDE: f32 = 40.0;
pub const WALK_DUTY: f32 = 0.62;
pub const RUN_STRIDE: f32 = 100.0;
pub const RUN_DUTY: f32 = 0.27;
pub const MEOW_UP: f32 = 0.17;
pub const MEOW_DOWN: f32 = 0.72;
pub const MEOW_END: f32 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipId {
    Idle,
    Walk,
    Run,
    Sit,
    Loading,
    LieDown,
    Sleep,
    Wake,
    PawLeft,
    PawRight,
    PawBoth,
    SpinFall,
    Purr360,
    Stretch,
    Meow,
    Roll,
}

#[cfg(test)]
pub const ALL_CLIPS: [ClipId; 16] = [
    ClipId::Idle,
    ClipId::Walk,
    ClipId::Run,
    ClipId::Sit,
    ClipId::Loading,
    ClipId::LieDown,
    ClipId::Sleep,
    ClipId::Wake,
    ClipId::PawLeft,
    ClipId::PawRight,
    ClipId::PawBoth,
    ClipId::SpinFall,
    ClipId::Purr360,
    ClipId::Stretch,
    ClipId::Meow,
    ClipId::Roll,
];

impl ClipId {
    pub fn duration(self) -> f32 {
        match self {
            ClipId::Idle => 4.0,
            ClipId::Walk => 0.72,
            ClipId::Run => 0.44,
            ClipId::Sit => 4.0,
            ClipId::Loading => 3.2,
            ClipId::LieDown => 2.1,
            ClipId::Sleep => 3.6,
            ClipId::Wake => 2.8,
            ClipId::PawLeft | ClipId::PawRight => 0.42,
            ClipId::PawBoth => 0.52,
            ClipId::SpinFall => 3.6,
            ClipId::Purr360 => 2.6,
            ClipId::Stretch => 2.8,
            ClipId::Meow => 1.1,
            ClipId::Roll => 0.64,
        }
    }

    pub fn looping(self) -> bool {
        matches!(
            self,
            ClipId::Idle
                | ClipId::Walk
                | ClipId::Run
                | ClipId::Sit
                | ClipId::Loading
                | ClipId::Sleep
                | ClipId::Stretch
                | ClipId::Roll
        )
    }

    pub fn is_shake(self) -> bool {
        matches!(self, ClipId::SpinFall | ClipId::Purr360)
    }

    pub fn is_rest(self) -> bool {
        matches!(self, ClipId::Sit | ClipId::LieDown | ClipId::Sleep)
    }

    pub fn stride_length(self) -> f32 {
        match self {
            ClipId::Walk => WALK_STRIDE,
            ClipId::Run => RUN_STRIDE,
            _ => 60.0,
        }
    }
}

#[inline]
fn sin_t(q: f32) -> f32 {
    (q * TAU).sin()
}

#[inline]
fn cos_t(q: f32) -> f32 {
    (q * TAU).cos()
}

#[inline]
fn bump(q: f32, center: f32, width: f32) -> f32 {
    let a = (q - center).abs() / width;
    if a >= 1.0 {
        0.0
    } else {
        0.5 * (1.0 + (a * PI).cos())
    }
}

#[inline]
fn win(q: f32, start: f32, end: f32, edge: f32) -> f32 {
    smoothstep(start, start + edge, q) * (1.0 - smoothstep(end - edge, end, q))
}

#[derive(Clone)]
struct PchipLag {
    head: f32,
    ear_l: f32,
    ear_r: f32,
    tail: f32,
}

impl Default for PchipLag {
    fn default() -> Self {
        Self {
            head: 0.0,
            ear_l: 0.0,
            ear_r: 0.0,
            tail: 0.0,
        }
    }
}

struct PchipChannel {
    v: Vec<f32>,
    mi: Vec<f32>,
    mo: Vec<f32>,
}

/// Exact port of monotone cubic Hermite keyframe sequence `Iq(keys, lag)`.
struct PchipSeq {
    times: Vec<f32>,
    channels: Vec<PchipChannel>, // length = FULL_DIM
    lag: PchipLag,
}

impl PchipSeq {
    fn new(keys: &[(f32, Pose, bool)], lag: PchipLag) -> Self {
        let c = keys.len();
        let times: Vec<f32> = keys.iter().map(|k| k.0).collect();
        let vecs: Vec<[f32; FULL_DIM]> = keys.iter().map(|k| k.1.to_full_vec()).collect();
        let mut channels = Vec::with_capacity(FULL_DIM);

        for dim in 0..FULL_DIM {
            let v: Vec<f32> = vecs.iter().map(|arr| arr[dim]).collect();
            let mut slopes = Vec::with_capacity(c - 1);
            for l in 0..(c - 1) {
                slopes.push((v[l + 1] - v[l]) / (times[l + 1] - times[l]));
            }
            let mut mi = vec![0.0f32; c];
            let mut mo = vec![0.0f32; c];
            for l in 1..(c - 1) {
                if keys[l].2 {
                    // "hit" velocity cusp
                    mi[l] = 2.0 * slopes[l - 1];
                    mo[l] = 0.0;
                    continue;
                }
                if slopes[l - 1] * slopes[l] > 0.0 {
                    let h0 = times[l] - times[l - 1];
                    let h1 = times[l + 1] - times[l];
                    let w0 = 2.0 * h1 + h0;
                    let w1 = h1 + 2.0 * h0;
                    let m = (w0 + w1) / (w0 / slopes[l - 1] + w1 / slopes[l]);
                    mi[l] = m;
                    mo[l] = m;
                }
            }
            channels.push(PchipChannel { v, mi, mo });
        }

        Self {
            times,
            channels,
            lag,
        }
    }

    fn eval(&self, j: f32) -> Pose {
        let c = self.times.len();
        let lag_for = |grp: PartGroup| -> f32 {
            match grp {
                PartGroup::Head => self.lag.head,
                PartGroup::EarL => self.lag.ear_l,
                PartGroup::EarR => self.lag.ear_r,
                PartGroup::Tail => self.lag.tail,
                PartGroup::Other => 0.0,
            }
        };
        let eval_t = |q_lag: f32| -> f32 {
            if q_lag > 0.0 {
                clamp(
                    j - q_lag * smoothstep(0.0, 3.0 * q_lag, j) * (1.0 - smoothstep(1.0 - 3.0 * q_lag, 1.0, j)),
                    0.0,
                    1.0,
                )
            } else {
                j
            }
        };

        let t_other = eval_t(0.0);
        let t_head = eval_t(lag_for(PartGroup::Head));
        let t_ear_l = eval_t(lag_for(PartGroup::EarL));
        let t_ear_r = eval_t(lag_for(PartGroup::EarR));
        let t_tail = eval_t(lag_for(PartGroup::Tail));

        let mut out = [0.0f32; FULL_DIM];
        for dim in 0..FULL_DIM {
            let t_eval = match Pose::full_field_group(dim) {
                PartGroup::Other => t_other,
                PartGroup::Head => t_head,
                PartGroup::EarL => t_ear_l,
                PartGroup::EarR => t_ear_r,
                PartGroup::Tail => t_tail,
            };
            let mut seg = 0usize;
            while seg < c - 2 && t_eval >= self.times[seg + 1] {
                seg += 1;
            }
            let dt = self.times[seg + 1] - self.times[seg];
            let u = clamp((t_eval - self.times[seg]) / dt, 0.0, 1.0);
            let u2 = u * u;
            let u3 = u2 * u;
            let ch = &self.channels[dim];
            out[dim] = (2.0 * u3 - 3.0 * u2 + 1.0) * ch.v[seg]
                + (u3 - 2.0 * u2 + u) * dt * ch.mo[seg]
                + (3.0 * u2 - 2.0 * u3) * ch.v[seg + 1]
                + (u3 - u2) * dt * ch.mi[seg + 1];
        }
        Pose::from_full_vec(&out)
    }
}

struct ClipBank {
    idle0: Pose,
    sit_base: Pose,
    sleep_base: Pose,
    roll_base: Pose,
    lie_down_seq: PchipSeq,
    wake_seq: PchipSeq,
    paw_l_side: PchipSeq,
    paw_l_front: PchipSeq,
    paw_r_side: PchipSeq,
    paw_r_front: PchipSeq,
    paw_both_seq: PchipSeq,
    purr_seq: PchipSeq,
    spin_fall_seq: PchipSeq,
    spin_turns_lut: [f32; 201],
}

fn stand_pose() -> Pose {
    let mut p = Pose::rest();
    p.pelvis.y = 28.0;
    p.pelvis.z = -16.5;
    p.chest.y = 29.5;
    p.chest.z = 14.0;
    p.head.y = 53.0;
    p.head.z = 23.0;
    p
}

fn idle_base_pose() -> Pose {
    let mut p = stand_pose();
    p.tail.lift = 50.0 * DEG;
    p.tail.curl_up = 55.0 * DEG;
    p.tail.side = 0.0;
    p.tail.curl_side = 0.0;
    p
}

fn eval_idle_raw(q: f32) -> Pose {
    let mut v = idle_base_pose();
    let c = 0.5 - 0.5 * cos_t(2.0 * q);
    v.chest.y += 0.9 * c;
    v.pelvis.y += 0.5 * c;
    v.head.y += 1.4 * (0.5 - 0.5 * cos_t(2.0 * q - 0.08));
    v.head.x += 0.9 * sin_t(q);
    v.head.yaw += 6.0 * DEG * bump(q, 0.62, 0.2);
    v.head.roll += 4.0 * DEG * bump(q, 0.62, 0.22);
    v.pelvis.x += 0.7 * sin_t(q);
    v.chest.x += 0.7 * sin_t(q);
    v.tail.side += 14.0 * DEG * sin_t(q);
    v.tail.curl_side += 30.0 * DEG * sin_t(q - 0.14);
    v.tail.curl_up += 8.0 * DEG * sin_t(2.0 * q - 0.2);
    v.eyes.open = 1.0 - bump(q, 0.3, 0.035);
    let a = bump(q, 0.545, 0.022) + 0.7 * bump(q, 0.6, 0.022);
    v.ear_l.splay += 24.0 * DEG * a;
    v.ear_l.pitch += 14.0 * DEG * a;
    v
}

fn sit_base_pose() -> Pose {
    let mut p = Pose::rest();
    p.pelvis.y = 14.0;
    p.pelvis.z = -6.0;
    p.chest.y = 33.0;
    p.chest.z = 3.5;
    p.head.y = 62.5;
    p.head.z = 12.0;
    p.head.yaw = 0.47;
    p.head.roll = 0.15;
    p.head.pitch = -0.04;
    p.leg_fl.x = 7.5;
    p.leg_fl.z = 18.0;
    p.leg_fr.x = -7.5;
    p.leg_fr.z = 18.0;
    p.leg_bl.x = 16.0;
    p.leg_bl.z = 8.0;
    p.leg_br.x = -16.0;
    p.leg_br.z = 8.0;
    p.tail.lift = 0.0;
    p.tail.side = 2.35;
    p.tail.curl_up = 0.0;
    p.tail.curl_side = -2.1;
    p
}

fn sleep_base_pose() -> Pose {
    let mut p = Pose::rest();
    p.pelvis.x = 6.0;
    p.pelvis.y = 12.0;
    p.pelvis.z = -15.0;
    p.chest.x = -2.0;
    p.chest.y = 12.0;
    p.chest.z = 5.0;
    p.head.x = 4.0;
    p.head.y = 14.0;
    p.head.z = 22.0;
    p.head.yaw = 52.0 * DEG;
    p.head.pitch = 10.0 * DEG;
    p.head.roll = 14.0 * DEG;
    p.ear_l.pitch = 8.0 * DEG;
    p.ear_l.splay = 6.0 * DEG;
    p.ear_r.pitch = 8.0 * DEG;
    p.ear_r.splay = 4.0 * DEG;
    p.leg_fl.x = 13.0;
    p.leg_fl.z = 9.0;
    p.leg_fl.curl = 1.0;
    p.leg_fr.x = -4.0;
    p.leg_fr.z = 16.0;
    p.leg_fr.curl = 1.0;
    p.leg_bl.x = 17.0;
    p.leg_bl.z = 1.0;
    p.leg_bl.curl = 0.6;
    p.leg_br.x = -9.0;
    p.leg_br.z = -10.0;
    p.leg_br.curl = 0.6;
    p.tail.lift = -10.0 * DEG;
    p.tail.side = 84.0 * DEG;
    p.tail.curl_up = 0.0;
    p.tail.curl_side = 140.0 * DEG;
    p.eyes.open = 0.0;
    p.shadow.scale = 1.05;
    p
}

fn eval_sleep_raw(base: &Pose, q: f32) -> Pose {
    let mut v = *base;
    let c = 0.5 - 0.5 * cos_t(q);
    v.root.squash = 1.0 + 0.035 * c;
    v.chest.y += 1.3 * c;
    v.pelvis.y += 1.0 * c;
    v.head.y += 0.7 * (0.5 - 0.5 * cos_t(q - 0.08));
    v.tail.curl_side += 5.0 * DEG * c;
    let a = bump(q, 0.72, 0.03) + 0.6 * bump(q, 0.79, 0.03);
    v.ear_l.splay += 14.0 * DEG * a;
    v.fx.zzz = 1.0;
    v.fx.phase = q;
    v
}

fn build_paw_seq(base: Pose, side_view: bool) -> PchipSeq {
    let mut wind = base;
    if side_view {
        wind.root.yaw = 24.0 * DEG;
        wind.pelvis.x = 0.0;
        wind.pelvis.y = 21.0;
        wind.pelvis.z = -13.0;
        wind.chest.x = -4.0;
        wind.chest.y = 36.0;
        wind.chest.z = 7.0;
        wind.chest.roll = 10.0 * DEG;
        wind.head.x = -9.0;
        wind.head.y = 57.0;
        wind.head.z = 14.0;
        wind.head.yaw = 2.0 * DEG;
        wind.head.pitch = 2.0 * DEG;
        wind.head.roll = -16.0 * DEG;
        wind.leg_fl.x = 38.0;
        wind.leg_fl.y = 55.0;
        wind.leg_fl.z = 10.0;
        wind.leg_fl.curl = 0.1;
    } else {
        wind.root.yaw = 0.0;
        wind.pelvis.x = 0.0;
        wind.pelvis.y = 21.0;
        wind.pelvis.z = -15.0;
        wind.chest.x = -4.0;
        wind.chest.y = 36.0;
        wind.chest.z = 2.0;
        wind.chest.roll = 10.0 * DEG;
        wind.head.x = -9.0;
        wind.head.y = 57.0;
        wind.head.z = 6.0;
        wind.head.yaw = 4.0 * DEG;
        wind.head.pitch = 2.0 * DEG;
        wind.head.roll = -14.0 * DEG;
        wind.leg_fl.x = 27.0;
        wind.leg_fl.y = 47.0;
        wind.leg_fl.z = 26.0;
        wind.leg_fl.curl = 0.15;
    }
    wind.leg_fr.z = 16.0;
    wind.ear_l.pitch = 10.0 * DEG;
    wind.ear_r.pitch = 10.0 * DEG;
    wind.tail.side = -10.0 * DEG;
    wind.tail.curl_side = -24.0 * DEG;

    let mut hit = base;
    hit.pelvis.x = 0.0;
    hit.pelvis.y = 26.5;
    hit.pelvis.z = -12.0;
    hit.chest.x = 2.0;
    hit.chest.y = 20.5;
    hit.chest.z = 18.0;
    hit.chest.roll = 7.0 * DEG;
    hit.head.x = 0.0;
    hit.head.y = 39.0;
    hit.head.z = 25.0;
    hit.head.yaw = 6.0 * DEG;
    hit.head.pitch = 14.0 * DEG;
    hit.head.roll = 5.0 * DEG;
    hit.leg_fl.x = PAW_REACH_X;
    hit.leg_fl.y = 0.0;
    hit.leg_fl.z = PAW_REACH_Z;
    hit.leg_fl.curl = 0.0;
    hit.leg_fr.z = 16.0;
    hit.ear_l.pitch = 24.0 * DEG;
    hit.ear_l.splay = 6.0 * DEG;
    hit.ear_r.pitch = 24.0 * DEG;
    hit.ear_r.splay = 6.0 * DEG;
    hit.tail.lift = 60.0 * DEG;
    hit.tail.side = 4.0 * DEG;
    hit.tail.curl_side = 4.0 * DEG;

    let mut hold = hit;
    hold.chest.y = 19.8;
    hold.head.y = 38.0;
    hold.leg_fl.z = PAW_REACH_Z + 0.6;

    let mut rec = base;
    rec.chest.y = 28.0;
    rec.chest.z = 14.5;
    rec.head.y = 50.0;
    rec.head.z = 23.5;
    rec.head.pitch = 4.0 * DEG;
    rec.leg_fl.x = 9.0;
    rec.leg_fl.y = 7.0;
    rec.leg_fl.z = 25.0;
    rec.leg_fl.curl = 0.5;

    PchipSeq::new(
        &[
            (0.0, base, false),
            (0.24, wind, false),
            (PAW_HIT, hit, true),
            (0.55, hold, false),
            (0.76, rec, false),
            (1.0, base, false),
        ],
        PchipLag {
            tail: 0.07,
            ear_l: 0.03,
            ear_r: 0.03,
            head: 0.0,
        },
    )
}

fn init_bank() -> ClipBank {
    let idle0 = eval_idle_raw(0.0);
    let sit_base = sit_base_pose();
    let sleep_base = sleep_base_pose();
    let sleep0 = eval_sleep_raw(&sleep_base, 0.0);

    // lieDown sequence (`Fq`)
    let mut ld_sit = sit_base;
    ld_sit.eyes.open = 1.0;
    ld_sit.head.pitch = 3.0 * DEG;

    let mut ld_sit2 = ld_sit;
    ld_sit2.head.y = 61.0;

    let mut ld_crouch = sit_base;
    ld_crouch.pelvis.y = 11.0;
    ld_crouch.pelvis.z = -12.0;
    ld_crouch.chest.y = 12.0;
    ld_crouch.chest.z = 6.0;
    ld_crouch.head.y = 32.0;
    ld_crouch.head.z = 16.0;
    ld_crouch.head.pitch = 6.0 * DEG;
    ld_crouch.head.yaw = 8.0 * DEG;
    ld_crouch.leg_fl.x = 8.0;
    ld_crouch.leg_fl.z = 24.0;
    ld_crouch.leg_fr.x = -8.0;
    ld_crouch.leg_fr.z = 24.0;
    ld_crouch.leg_bl.x = 13.0;
    ld_crouch.leg_bl.z = -5.0;
    ld_crouch.leg_br.x = -12.0;
    ld_crouch.leg_br.z = -6.0;
    ld_crouch.tail.side = 112.0 * DEG;
    ld_crouch.tail.curl_side = 0.0;
    ld_crouch.eyes.open = 0.78;

    let mut ld_curl = sleep_base;
    ld_curl.pelvis.y = 13.0;
    ld_curl.head.y = 22.0;
    ld_curl.head.x = 5.0;
    ld_curl.head.z = 21.0;
    ld_curl.head.yaw = 36.0 * DEG;
    ld_curl.head.roll = 5.0 * DEG;
    ld_curl.head.pitch = 2.0 * DEG;
    ld_curl.chest.y = 13.0;
    ld_curl.leg_fl.z = 19.0;
    ld_curl.leg_fl.curl = 0.6;
    ld_curl.leg_fr.z = 19.0;
    ld_curl.leg_fr.curl = 0.6;
    ld_curl.tail.curl_side = 100.0 * DEG;
    ld_curl.eyes.open = 0.08;

    let mut ld_settle = sleep0;
    ld_settle.root.squash = 0.95;
    ld_settle.head.y = 13.2;
    ld_settle.fx.zzz = 0.0;

    let lie_down_seq = PchipSeq::new(
        &[
            (0.0, idle0, false),
            (0.26, ld_sit, false),
            (0.36, ld_sit2, false),
            (0.58, ld_crouch, false),
            (0.78, ld_curl, false),
            (0.90, ld_settle, false),
            (1.0, sleep0, false),
        ],
        PchipLag {
            tail: 0.05,
            ear_l: 0.03,
            ear_r: 0.03,
            head: 0.02,
        },
    );

    // wake sequence (`hV`)
    let mut wk_lift = sleep_base;
    wk_lift.head.y = 24.0;
    wk_lift.head.x = 8.0;
    wk_lift.head.yaw = 26.0 * DEG;
    wk_lift.head.roll = 4.0 * DEG;
    wk_lift.head.pitch = 0.0;
    wk_lift.eyes.open = 0.55;
    wk_lift.fx.zzz = 0.0;

    let mut wk_lift2 = wk_lift;
    wk_lift2.head.y = 24.6;

    let mut wk_rise = idle0;
    wk_rise.pelvis.y = 21.0;
    wk_rise.pelvis.z = -14.0;
    wk_rise.chest.y = 19.0;
    wk_rise.chest.z = 7.0;
    wk_rise.head.y = 40.0;
    wk_rise.head.z = 18.0;
    wk_rise.head.pitch = 4.0 * DEG;
    wk_rise.leg_fl.z = 20.0;
    wk_rise.leg_fr.z = 20.0;
    wk_rise.tail.lift = 30.0 * DEG;
    wk_rise.tail.side = 20.0 * DEG;
    wk_rise.tail.curl_side = 30.0 * DEG;
    wk_rise.eyes.open = 0.6;

    let mut wk_bow = idle0;
    wk_bow.pelvis.y = 32.0;
    wk_bow.pelvis.z = -18.0;
    wk_bow.chest.y = 13.0;
    wk_bow.chest.z = 7.0;
    wk_bow.head.y = 27.0;
    wk_bow.head.z = 21.0;
    wk_bow.head.pitch = -8.0 * DEG;
    wk_bow.leg_fl.x = 11.0;
    wk_bow.leg_fl.z = 38.0;
    wk_bow.leg_fr.x = -11.0;
    wk_bow.leg_fr.z = 38.0;
    wk_bow.leg_bl.x = 11.0;
    wk_bow.leg_bl.z = -18.0;
    wk_bow.leg_br.x = -11.0;
    wk_bow.leg_br.z = -18.0;
    wk_bow.ear_l.pitch = 13.0 * DEG;
    wk_bow.ear_l.splay = 10.0 * DEG;
    wk_bow.ear_r.pitch = 13.0 * DEG;
    wk_bow.ear_r.splay = 10.0 * DEG;
    wk_bow.tail.lift = 88.0 * DEG;
    wk_bow.tail.curl_up = 55.0 * DEG;
    wk_bow.eyes.open = 0.0;

    let mut wk_bow2 = wk_bow;
    wk_bow2.pelvis.y = 33.5;
    wk_bow2.pelvis.z = -19.0;
    wk_bow2.chest.y = 11.5;
    wk_bow2.head.y = 25.0;
    wk_bow2.head.pitch = -14.0 * DEG;
    wk_bow2.leg_fl.z = 40.0;
    wk_bow2.leg_fr.z = 40.0;
    wk_bow2.tail.lift = 96.0 * DEG;
    wk_bow2.tail.curl_up = 40.0 * DEG;

    let mut wk_stand = idle0;
    wk_stand.pelvis.y = 27.0;
    wk_stand.chest.y = 31.0;
    wk_stand.chest.z = 15.0;
    wk_stand.head.y = 55.0;
    wk_stand.head.z = 24.0;
    wk_stand.head.pitch = -3.0 * DEG;
    wk_stand.eyes.open = 0.35;

    let wake_seq = PchipSeq::new(
        &[
            (0.0, sleep0, false),
            (0.13, wk_lift, false),
            (0.20, wk_lift2, false),
            (0.34, wk_rise, false),
            (0.46, wk_bow, false),
            (0.60, wk_bow2, false),
            (0.74, wk_stand, false),
            (0.90, idle0, false),
            (1.0, idle0, false),
        ],
        PchipLag {
            tail: 0.035,
            ear_l: 0.025,
            ear_r: 0.025,
            head: 0.0,
        },
    );

    // pawLeft / pawRight sequences
    let paw_l_side = build_paw_seq(idle0, true);
    let paw_l_front = build_paw_seq(idle0, false);
    let idle0_m = idle0.mirror();
    let paw_r_side = build_paw_seq(idle0_m, true);
    let paw_r_front = build_paw_seq(idle0_m, false);

    // pawBoth sequence (`xq`)
    let mut pb_ant = idle0;
    pb_ant.pelvis.y = 22.0;
    pb_ant.pelvis.z = -15.0;
    pb_ant.chest.y = 25.0;
    pb_ant.chest.z = 9.0;
    pb_ant.head.x = 0.0;
    pb_ant.head.y = 46.0;
    pb_ant.head.z = 19.0;
    pb_ant.head.pitch = 6.0 * DEG;
    pb_ant.ear_l.pitch = 8.0 * DEG;
    pb_ant.ear_r.pitch = 8.0 * DEG;
    pb_ant.leg_fl = crate::pose::LegPose {
        x: 11.0,
        y: 4.0,
        z: 19.0,
        curl: 0.5,
    };
    pb_ant.leg_fr = crate::pose::LegPose {
        x: -11.0,
        y: 4.0,
        z: 19.0,
        curl: 0.5,
    };

    let mut pb_up = idle0;
    pb_up.pelvis.x = 0.0;
    pb_up.pelvis.y = 21.0;
    pb_up.pelvis.z = -13.0;
    pb_up.chest.x = 0.0;
    pb_up.chest.y = 43.0;
    pb_up.chest.z = 0.0;
    pb_up.head.x = 0.0;
    pb_up.head.y = 65.0;
    pb_up.head.z = 6.0;
    pb_up.head.yaw = 0.0;
    pb_up.head.pitch = -4.0 * DEG;
    pb_up.head.roll = 0.0;
    pb_up.ear_l.pitch = 10.0 * DEG;
    pb_up.ear_l.splay = 8.0 * DEG;
    pb_up.ear_r.pitch = 10.0 * DEG;
    pb_up.ear_r.splay = 8.0 * DEG;
    pb_up.tail.lift = 25.0 * DEG;
    pb_up.tail.curl_up = 50.0 * DEG;
    pb_up.tail.side = 0.0;
    pb_up.tail.curl_side = 0.0;
    pb_up.eyes.open = 1.12;
    pb_up.leg_fl = crate::pose::LegPose {
        x: 39.0,
        y: 58.0,
        z: 9.0,
        curl: 0.1,
    };
    pb_up.leg_fr = crate::pose::LegPose {
        x: -39.0,
        y: 58.0,
        z: 9.0,
        curl: 0.1,
    };

    let mut pb_hit = idle0;
    pb_hit.pelvis.x = 0.0;
    pb_hit.pelvis.y = 28.0;
    pb_hit.pelvis.z = -11.0;
    pb_hit.chest.x = 0.0;
    pb_hit.chest.y = 19.5;
    pb_hit.chest.z = 18.0;
    pb_hit.head.x = 0.0;
    pb_hit.head.y = 37.0;
    pb_hit.head.z = 26.0;
    pb_hit.head.yaw = 0.0;
    pb_hit.head.pitch = 16.0 * DEG;
    pb_hit.head.roll = 0.0;
    pb_hit.ear_l.pitch = 28.0 * DEG;
    pb_hit.ear_l.splay = 10.0 * DEG;
    pb_hit.ear_r.pitch = 28.0 * DEG;
    pb_hit.ear_r.splay = 10.0 * DEG;
    pb_hit.tail.lift = 72.0 * DEG;
    pb_hit.tail.side = 0.0;
    pb_hit.tail.curl_side = 0.0;
    pb_hit.leg_fl = crate::pose::LegPose {
        x: 7.5,
        y: 0.0,
        z: PAW_REACH_Z,
        curl: 0.0,
    };
    pb_hit.leg_fr = crate::pose::LegPose {
        x: -7.5,
        y: 0.0,
        z: PAW_REACH_Z,
        curl: 0.0,
    };

    let mut pb_hold = pb_hit;
    pb_hold.chest.y = 18.6;
    pb_hold.head.y = 35.5;

    let mut pb_rec = idle0;
    pb_rec.chest.y = 28.0;
    pb_rec.chest.z = 14.5;
    pb_rec.head.x = 0.0;
    pb_rec.head.y = 50.0;
    pb_rec.head.z = 23.5;
    pb_rec.head.pitch = 4.0 * DEG;
    pb_rec.leg_fl = crate::pose::LegPose {
        x: 9.5,
        y: 6.0,
        z: 25.0,
        curl: 0.5,
    };
    pb_rec.leg_fr = crate::pose::LegPose {
        x: -9.5,
        y: 6.0,
        z: 25.0,
        curl: 0.5,
    };

    let paw_both_seq = PchipSeq::new(
        &[
            (0.0, idle0, false),
            (0.07, pb_ant, false),
            (0.27, pb_up, false),
            (PAW_HIT, pb_hit, true),
            (0.56, pb_hold, false),
            (0.78, pb_rec, false),
            (1.0, idle0, false),
        ],
        PchipLag {
            tail: 0.07,
            ear_l: 0.03,
            ear_r: 0.03,
            head: 0.0,
        },
    );

    // purr360 sequence (`oq`)
    let mut pr_dip = idle0;
    pr_dip.chest.y = 27.0;
    pr_dip.head.y = 49.0;
    pr_dip.head.pitch = 6.0 * DEG;
    pr_dip.pelvis.y = 26.0;
    pr_dip.tail.lift = 60.0 * DEG;

    let mut pr_high = idle0;
    pr_high.chest.y = 32.0;
    pr_high.chest.z = 14.0;
    pr_high.pelvis.y = 29.5;
    pr_high.head.y = 57.0;
    pr_high.head.z = 22.0;
    pr_high.head.pitch = -7.0 * DEG;
    pr_high.tail.lift = 90.0 * DEG;
    pr_high.tail.curl_up = 6.0 * DEG;

    let mut pr_end = idle0;
    pr_end.chest.y = 28.5;
    pr_end.head.y = 51.0;

    let purr_seq = PchipSeq::new(
        &[
            (0.0, idle0, false),
            (0.07, pr_dip, false),
            (0.17, pr_high, false),
            (0.84, pr_high, false),
            (0.93, pr_end, false),
            (1.0, idle0, false),
        ],
        PchipLag {
            tail: 0.03,
            ear_l: 0.02,
            ear_r: 0.02,
            head: 0.0,
        },
    );

    // spinFall sequence (`rV`)
    let wide_legs = |mut p: Pose| -> Pose {
        p.leg_fl.x = 14.0;
        p.leg_fl.z = 19.0;
        p.leg_fr.x = -14.0;
        p.leg_fr.z = 19.0;
        p.leg_bl.x = 14.0;
        p.leg_bl.z = -19.0;
        p.leg_br.x = -14.0;
        p.leg_br.z = -19.0;
        p
    };

    let mut sf_v = idle0;
    sf_v.root.yaw = -26.0 * DEG;
    sf_v.chest.y = 22.0;
    sf_v.pelvis.y = 21.0;
    sf_v.head.y = 42.0;
    sf_v.head.yaw = -14.0 * DEG;
    sf_v.tail.side = 20.0 * DEG;
    sf_v.tail.curl_side = 40.0 * DEG;
    sf_v.ear_l.pitch = 8.0 * DEG;
    sf_v.ear_r.pitch = 8.0 * DEG;

    let mut sf_c = wide_legs(idle0);
    sf_c.chest.y = 26.0;
    sf_c.pelvis.y = 24.0;
    sf_c.head.y = 48.0;
    sf_c.head.pitch = -2.0 * DEG;
    sf_c.ear_l.pitch = 8.0 * DEG;
    sf_c.ear_l.splay = 14.0 * DEG;
    sf_c.ear_r.pitch = 8.0 * DEG;
    sf_c.ear_r.splay = 14.0 * DEG;
    sf_c.tail.lift = 30.0 * DEG;
    sf_c.tail.curl_up = 10.0 * DEG;
    sf_c.tail.side = -25.0 * DEG;
    sf_c.tail.curl_side = -95.0 * DEG;
    sf_c.eyes.dizzy = 0.7;

    let mut sf_a = wide_legs(idle0);
    sf_a.root.roll = -10.0 * DEG;
    sf_a.chest.x = 6.0;
    sf_a.chest.y = 24.0;
    sf_a.pelvis.x = 3.0;
    sf_a.pelvis.y = 22.0;
    sf_a.head.x = 12.0;
    sf_a.head.y = 44.0;
    sf_a.head.roll = -18.0 * DEG;
    sf_a.head.pitch = 4.0 * DEG;
    sf_a.tail.lift = 45.0 * DEG;
    sf_a.tail.side = 25.0 * DEG;
    sf_a.tail.curl_side = 60.0 * DEG;
    sf_a.eyes.dizzy = 1.0;
    sf_a.leg_fr.y = 9.0;
    sf_a.leg_fr.x = -14.0;
    sf_a.leg_fr.z = 21.0;
    sf_a.leg_fr.curl = 0.3;
    sf_a.leg_br.y = 4.0;

    let mut sf_c2 = wide_legs(idle0);
    sf_c2.root.roll = 13.0 * DEG;
    sf_c2.root.yaw = -10.0 * DEG;
    sf_c2.chest.x = -6.0;
    sf_c2.chest.y = 25.0;
    sf_c2.pelvis.x = -4.0;
    sf_c2.pelvis.y = 22.0;
    sf_c2.head.x = -14.0;
    sf_c2.head.y = 45.0;
    sf_c2.head.roll = 20.0 * DEG;
    sf_c2.head.pitch = -6.0 * DEG;
    sf_c2.tail.lift = 60.0 * DEG;
    sf_c2.tail.side = -20.0 * DEG;
    sf_c2.tail.curl_side = -50.0 * DEG;
    sf_c2.eyes.dizzy = 1.0;
    sf_c2.leg_fl.y = 17.0;
    sf_c2.leg_fl.x = 18.0;
    sf_c2.leg_fl.z = 22.0;
    sf_c2.leg_fl.curl = 0.2;
    sf_c2.leg_bl.y = 9.0;
    sf_c2.leg_bl.x = 17.0;

    let mut sf_i = idle0;
    sf_i.root.roll = 90.0 * DEG;
    sf_i.root.yaw = -30.0 * DEG;
    sf_i.root.x = 24.0;
    sf_i.root.z = 6.0;
    sf_i.root.y = 7.0;
    sf_i.chest.y = 25.0;
    sf_i.chest.z = 11.0;
    sf_i.pelvis.y = 25.0;
    sf_i.head.x = -2.0;
    sf_i.head.y = 38.0;
    sf_i.head.z = 27.0;
    sf_i.head.yaw = 8.0 * DEG;
    sf_i.head.pitch = 40.0 * DEG;
    sf_i.leg_fl = crate::pose::LegPose {
        x: 12.0,
        y: -6.0,
        z: 18.0,
        curl: sf_i.leg_fl.curl,
    };
    sf_i.leg_fr = crate::pose::LegPose {
        x: -6.0,
        y: -8.0,
        z: 23.0,
        curl: sf_i.leg_fr.curl,
    };
    sf_i.leg_bl = crate::pose::LegPose {
        x: 12.0,
        y: -6.0,
        z: -18.0,
        curl: sf_i.leg_bl.curl,
    };
    sf_i.leg_br = crate::pose::LegPose {
        x: -6.0,
        y: -8.0,
        z: -23.0,
        curl: sf_i.leg_br.curl,
    };
    sf_i.tail.lift = 25.0 * DEG;
    sf_i.tail.side = -10.0 * DEG;
    sf_i.tail.curl_up = 25.0 * DEG;
    sf_i.tail.curl_side = 0.0;
    sf_i.eyes.dizzy = 1.0;

    let mut sf_l = sf_i;
    sf_l.root.roll = 150.0 * DEG;
    sf_l.root.yaw = -35.0 * DEG;
    sf_l.root.x = 12.0;
    sf_l.root.z = 9.0;
    sf_l.root.y = 9.0;
    sf_l.head.y = 34.0;
    sf_l.head.yaw = -25.0 * DEG;
    sf_l.head.pitch = 62.0 * DEG;
    sf_l.leg_fl.x = 24.0;
    sf_l.leg_fl.y = -13.0;
    sf_l.leg_fl.z = 13.0;
    sf_l.leg_fr.x = -24.0;
    sf_l.leg_fr.y = -9.0;
    sf_l.leg_fr.z = 12.0;
    sf_l.leg_bl.x = 26.0;
    sf_l.leg_bl.y = -8.0;
    sf_l.leg_bl.z = -22.0;
    sf_l.leg_br.x = -18.0;
    sf_l.leg_br.y = -13.0;
    sf_l.leg_br.z = -22.0;
    sf_l.tail.side = 0.0;
    sf_l.tail.curl_up = -20.0 * DEG;
    sf_l.tail.curl_side = -55.0 * DEG;

    let mut sf_j = sf_l;
    sf_j.root.roll = 162.0 * DEG;
    sf_j.root.y = 13.0;
    sf_j.head.pitch = 50.0 * DEG;
    sf_j.leg_fl.x = 28.0;
    sf_j.leg_fl.y = -14.0;
    sf_j.leg_fl.z = 18.0;
    sf_j.leg_bl.x = 30.0;
    sf_j.leg_bl.y = -8.0;
    sf_j.leg_bl.z = -28.0;
    sf_j.leg_fr.x = -23.0;
    sf_j.leg_fr.y = -10.0;
    sf_j.leg_br.x = -21.0;
    sf_j.leg_br.y = -14.0;
    sf_j.tail.curl_up = 20.0 * DEG;

    let mut sf_ea = idle0;
    sf_ea.root.roll = 34.0 * DEG;
    sf_ea.root.yaw = -14.0 * DEG;
    sf_ea.root.x = 8.0;
    sf_ea.root.y = 3.0;
    sf_ea.chest.y = 18.0;
    sf_ea.pelvis.y = 17.0;
    sf_ea.head.x = 5.0;
    sf_ea.head.y = 37.0;
    sf_ea.head.z = 21.0;
    sf_ea.head.pitch = 14.0 * DEG;
    sf_ea.head.roll = -16.0 * DEG;
    sf_ea.eyes.dizzy = 0.5;
    sf_ea.leg_fl.x = 15.0;
    sf_ea.leg_fl.z = 20.0;
    sf_ea.leg_fr.x = -6.0;
    sf_ea.leg_fr.z = 17.0;
    sf_ea.leg_bl.x = 14.0;
    sf_ea.leg_br.x = -7.0;

    let mut sf_z = wide_legs(idle0);
    sf_z.chest.y = 25.0;
    sf_z.pelvis.y = 23.5;
    sf_z.head.y = 46.0;
    sf_z.head.pitch = 5.0 * DEG;

    let spin_fall_seq = PchipSeq::new(
        &[
            (0.0, idle0, false),
            (0.05, sf_v, false),
            (0.13, sf_c, false),
            (0.34, sf_c, false),
            (0.43, sf_a, false),
            (0.51, sf_c2, false),
            (0.57, sf_i, true),
            (0.61, sf_j, false),
            (0.65, sf_l, false),
            (0.82, sf_l, false),
            (0.885, sf_ea, false),
            (0.925, sf_z, false),
            (1.0, idle0, false),
        ],
        PchipLag {
            tail: 0.02,
            ear_l: 0.012,
            ear_r: 0.012,
            head: 0.0,
        },
    );

    let mut spin_turns_lut = [0.0f32; 201];
    for a in 0..200 {
        let u = (a as f32 + 0.5) / 200.0;
        let v = (u / 0.14).min(1.0) * (1.0 - u).powf(0.75);
        spin_turns_lut[a + 1] = spin_turns_lut[a] + v;
    }

    let mut roll_base = Pose::rest();
    roll_base.root.pivot_y = 22.0;
    roll_base.pelvis.y = 18.0;
    roll_base.pelvis.z = -10.0;
    roll_base.chest.y = 26.0;
    roll_base.chest.z = 0.0;
    roll_base.head.y = 21.0;
    roll_base.head.z = 14.0;
    roll_base.head.pitch = 32.0 * DEG;
    roll_base.leg_fl = crate::pose::LegPose {
        x: 7.0,
        y: 3.0,
        z: 6.0,
        curl: 1.0,
    };
    roll_base.leg_fr = crate::pose::LegPose {
        x: -7.0,
        y: 3.0,
        z: 6.0,
        curl: 1.0,
    };
    roll_base.leg_bl = crate::pose::LegPose {
        x: 9.0,
        y: 2.0,
        z: -2.0,
        curl: 1.0,
    };
    roll_base.leg_br = crate::pose::LegPose {
        x: -9.0,
        y: 2.0,
        z: -2.0,
        curl: 1.0,
    };
    roll_base.tail.lift = -115.0 * DEG;
    roll_base.tail.curl_up = -120.0 * DEG;
    roll_base.tail.ground = 0.0;

    ClipBank {
        idle0,
        sit_base,
        sleep_base,
        roll_base,
        lie_down_seq,
        wake_seq,
        paw_l_side,
        paw_l_front,
        paw_r_side,
        paw_r_front,
        paw_both_seq,
        purr_seq,
        spin_fall_seq,
        spin_turns_lut,
    }
}

fn bank() -> &'static ClipBank {
    static BANK: OnceLock<ClipBank> = OnceLock::new();
    BANK.get_or_init(init_bank)
}

/// Exact Hermite stance/swing foot trajectory (`OA`).
fn foot_cycle(phase: f32, stride: f32, duty: f32, lift: f32) -> (f32, f32, f32, f32) {
    let q = frac(phase);
    let half = stride * duty * 0.5;
    if q < duty {
        return (half - stride * q, 0.0, 0.0, 0.0);
    }
    let i = (q - duty) / (1.0 - duty);
    let l = 1.0 - duty;
    let j = -stride * l;
    let i2 = i * i;
    let i3 = i2 * i;
    let z = (2.0 * i3 - 3.0 * i2 + 1.0) * (-half)
        + (i3 - 2.0 * i2 + i) * j
        + (3.0 * i2 - 2.0 * i3) * half
        + (i3 - i2) * j;
    let y = lift * (PI * i.powf(0.85)).sin().max(0.0).powf(1.25);
    let curl = (PI * i.powf(0.7)).sin().powi(2);
    let swing = (PI * i).sin();
    (z, y, curl, swing)
}

/// Wet-cat head shake overlay (`lV`).
fn apply_head_shake(p: &mut Pose, q: f32, start: f32, end: f32, cycles: f32) {
    if q <= start || q >= end {
        return;
    }
    let i = (q - start) / (end - start);
    let l = (PI * i).sin().max(0.0).powf(1.2);
    let j = sin_t(cycles * i);
    let ea = sin_t(cycles * i - 0.16);
    p.head.roll += 15.0 * DEG * l * j;
    p.head.yaw += 13.0 * DEG * l * j;
    p.ear_l.splay += 20.0 * DEG * l * (0.6 - ea);
    p.ear_r.splay += 20.0 * DEG * l * (0.6 + ea);
    p.chest.roll += 4.0 * DEG * l * sin_t(cycles * i - 0.1);
    p.tail.curl_side -= 14.0 * DEG * l * sin_t(cycles * i - 0.3);
    p.eyes.open *= 1.0 - 0.95 * smoothstep(0.0, 0.2, i) * (1.0 - smoothstep(0.8, 1.0, i));
}

/// Stepping paws during in-place spins (`vq`).
fn apply_spin_steps(p: &mut Pose, yaw: f32, step_arc: f32, duty: f32, lift: f32, weight: f32) {
    const OFFSETS: [(LegId, f32); 4] = [
        (LegId::FL, 0.0),
        (LegId::BR, 0.04),
        (LegId::FR, 0.5),
        (LegId::BL, 0.54),
    ];
    for (leg_id, off) in OFFSETS {
        let ea = frac(yaw / step_arc - off);
        let mut qa: f32;
        let mut fa = 0.0f32;
        let mut qq = 0.0f32;
        if ea < duty {
            qa = step_arc * (duty * 0.5 - ea);
        } else {
            let u = (ea - duty) / (1.0 - duty);
            qa = step_arc * duty * (smoothstep(0.0, 1.0, u) - 0.5);
            fa = (PI * u).sin();
            qq = fa * fa;
        }
        qa *= weight;
        let leg = p.leg_mut(leg_id);
        let (x, z) = (leg.x, leg.z);
        leg.x = x * qa.cos() + z * qa.sin();
        leg.z = z * qa.cos() - x * qa.sin();
        leg.y += lift * weight * fa;
        leg.curl = leg.curl.max(0.9 * weight * qq);
    }
}

/// Bake root.x / root.z into parts for spinFall (`aV`).
fn bake_root_xz(p: &mut Pose) {
    let rx = p.root.x;
    let rz = p.root.z;
    let ca = p.root.roll.cos();
    let sa = p.root.roll.sin();
    p.root.x = 0.0;
    p.root.z = 0.0;
    p.pelvis.x += rx * ca;
    p.pelvis.y -= rx * sa;
    p.pelvis.z += rz;
    p.chest.x += rx * ca;
    p.chest.y -= rx * sa;
    p.chest.z += rz;
    p.head.x += rx * ca;
    p.head.y -= rx * sa;
    p.head.z += rz;
    for id in crate::pose::ALL_LEGS {
        let leg = p.leg_mut(id);
        leg.x += rx * ca;
        leg.y -= rx * sa;
        leg.z += rz;
    }
}

/// Exact `meowAt(q)` envelope (`rA`).
pub fn meow_at(q: f32) -> f32 {
    smoothstep(0.03, MEOW_UP, q) * (1.0 - smoothstep(MEOW_DOWN, MEOW_END, q))
        - 0.16 * bump(q, 0.03, 0.05)
}

/// Exact additive meow overlay (`scream` / `f`).
pub fn apply_scream(p: &mut Pose, v: f32, loud: f32, clock: f32) {
    let c = v * (0.6 + 0.4 * loud);
    let i = clamp(v, 0.0, 1.0);
    let l = v.max(0.0) * loud;
    p.pelvis.y += -1.5 * c;
    p.chest.y += 3.0 * c;
    p.chest.z += 1.5 * c;
    p.head.y += 6.0 * c;
    p.head.z += 3.0 * c;
    p.head.pitch += -19.0 * DEG * c;
    p.ear_l.pitch += 20.0 * DEG * c;
    p.ear_l.splay += 16.0 * DEG * c;
    p.ear_r.pitch += 20.0 * DEG * c;
    p.ear_r.splay += 16.0 * DEG * c;
    p.tail.lift += 16.0 * DEG * c;
    p.tail.curl_up += -22.0 * DEG * c;

    p.mouth.open = p
        .mouth
        .open
        .max(i * (0.62 + 0.38 * loud) * (1.0 + 0.07 * (clock * 41.0).sin()));
    p.head.x += 0.5 * l * (clock * 67.0).sin();
    p.head.roll += 1.6 * DEG * l * (clock * 53.0).sin();
    p.eyes.happy = p.eyes.happy.max(smoothstep(0.3, 0.7, v));
    p.fx.meow = p.fx.meow.max(i);
    p.fx.loud = loud;
    p.fx.boil = ((clock * 7.0).floor() as i32).rem_euclid(3) as f32;
}

/// Exact dynamic drag/stretch pose (`stretchAt` / `$A`).
pub fn stretch_at(q: f32, height: f32) -> Pose {
    let b = bank();
    let c = clamp(height / 34.0, 0.0, 1.0);
    let a = 0.5 - 0.5 * cos_t(2.0 * q);
    let c_wave = 0.5 - 0.5 * cos_t(q);
    let mut p = b.idle0;
    p.pelvis.x = 0.0;
    p.pelvis.y = 32.0 - 2.0 * c;
    p.pelvis.z = -20.0 - 1.5 * c_wave;
    p.chest.x = 0.0;
    p.chest.y = 15.5 + 8.0 * c + 0.6 * a;
    p.chest.z = 11.0 - c_wave;
    p.head.x = 0.0;
    p.head.y = 32.0 + 27.0 * c + 0.8 * a;
    p.head.z = 21.0 - 9.0 * c - c_wave;
    p.head.yaw = 0.0;
    p.head.roll = 3.0 * DEG * sin_t(q);
    p.head.pitch = (4.0 - 2.0 * c) * DEG;
    p.ear_l.pitch = 14.0 * DEG;
    p.ear_l.splay = 8.0 * DEG;
    p.ear_r.pitch = 14.0 * DEG;
    p.ear_r.splay = 8.0 * DEG;
    p.tail.lift = 74.0 * DEG;
    p.tail.curl_up = 34.0 * DEG;
    p.tail.side = 12.0 * DEG * sin_t(q);
    p.tail.curl_side = 34.0 * DEG * sin_t(q - 0.14);

    p.leg_fl.x = 6.5 - c;
    p.leg_fl.y = height;
    p.leg_fl.z = PAW_REACH_Z;
    p.leg_fl.curl = 0.0;
    p.leg_fr.x = -(6.5 - c);
    p.leg_fr.y = height;
    p.leg_fr.z = PAW_REACH_Z;
    p.leg_fr.curl = 0.0;
    p.leg_bl.z = -22.0;
    p.leg_br.z = -22.0;
    p.eyes.open = 1.0 - bump(q, 0.5, 0.05);
    p
}

fn eval_paw_one(q: f32, yaw: f32, side: f32) -> Pose {
    let b = bank();
    let blend = smoothstep(-0.6, 0.6, -side * yaw.sin()).max(smoothstep(-0.1, 0.6, -yaw.cos()));
    let mut a = if side > 0.0 {
        Pose::lerp(&b.paw_l_front.eval(q), &b.paw_l_side.eval(q), blend)
    } else {
        Pose::lerp(&b.paw_r_front.eval(q), &b.paw_r_side.eval(q), blend)
    };
    let cy = a.root.yaw.cos();
    let sy = a.root.yaw.sin();
    for id in [LegId::FR, LegId::BL, LegId::BR] {
        let leg = a.leg_mut(id);
        let (x, z) = (leg.x, leg.z);
        leg.x = x * cy - z * sy;
        leg.z = z * cy + x * sy;
    }
    a.fx.impact_l = if q < PAW_HIT {
        0.0
    } else {
        clamp(1.0 - (q - PAW_HIT) / 0.36, 0.0, 1.0).powf(1.4)
    };
    if q >= PAW_HIT {
        a.fx.phase = if q < 1.0 {
            clamp((q - PAW_HIT) / 0.36, 0.0, 1.0)
        } else {
            0.0
        };
    }
    if side > 0.0 {
        a
    } else {
        a.mirror()
    }
}

/// Evaluate any of the 16 clips at normalized phase `q` (0..1) and viewing `yaw`.
pub fn eval_clip(clip: ClipId, q: f32, yaw: f32) -> Pose {
    let b = bank();
    match clip {
        ClipId::Idle => eval_idle_raw(q),
        ClipId::Walk => {
            let mut v = stand_pose();
            const PHASES: [(LegId, f32); 4] = [
                (LegId::BL, 0.0),
                (LegId::FL, 0.25),
                (LegId::BR, 0.5),
                (LegId::FR, 0.75),
            ];
            for (id, ph) in PHASES {
                let lift = if id.is_front() { 10.5 } else { 9.0 };
                let (dz, y, curl, swing) = foot_cycle(q - ph, WALK_STRIDE, WALK_DUTY, lift);
                let leg = v.leg_mut(id);
                leg.z += dz;
                leg.y = y;
                leg.curl = 0.8 * curl;
                leg.x = id.side() * (8.6 - 1.4 * swing);
            }
            v.pelvis.y = 27.4 + 1.3 * cos_t(2.0 * q - 0.62);
            v.chest.y = 29.0 + 1.3 * cos_t(2.0 * q - 0.62 - 0.5);
            v.pelvis.x = 1.6 * cos_t(q - 0.31);
            v.chest.x = 1.4 * cos_t(q - 0.56);
            v.pelvis.roll = 6.0 * DEG * cos_t(q - 0.31);
            v.chest.roll = 5.0 * DEG * cos_t(q - 0.56);
            v.head.y = 52.0 + 1.2 * cos_t(2.0 * q - 1.28);
            v.head.z = 24.5 + 0.8 * cos_t(2.0 * q - 0.3);
            v.head.x = 1.0 * cos_t(q - 0.62);
            v.head.pitch = 3.0 * DEG + 2.2 * DEG * cos_t(2.0 * q - 0.2);
            v.head.roll = -2.0 * DEG * cos_t(q - 0.6);
            v.ear_l.pitch = 5.0 * DEG + 3.0 * DEG * cos_t(2.0 * q - 0.45);
            v.ear_r.pitch = v.ear_l.pitch;
            v.tail.lift = 48.0 * DEG + 4.0 * DEG * cos_t(2.0 * q - 0.8);
            v.tail.curl_up = 62.0 * DEG + 9.0 * DEG * cos_t(2.0 * q - 1.05);
            v.tail.side = 12.0 * DEG * cos_t(q - 0.45);
            v.tail.curl_side = 30.0 * DEG * cos_t(q - 0.68);
            v
        }
        ClipId::Run => {
            let mut v = stand_pose();
            let c = cos_t(q - 0.36);
            let a = 0.5 + 0.5 * cos_t(2.0 * q - 0.74);
            const PHASES: [(LegId, f32); 4] = [
                (LegId::BL, 0.0),
                (LegId::BR, 0.07),
                (LegId::FR, 0.43),
                (LegId::FL, 0.51),
            ];
            for (id, ph) in PHASES {
                let front = id.is_front();
                let (dz, y, curl, _) =
                    foot_cycle(q - ph, RUN_STRIDE, RUN_DUTY, if front { 13.0 } else { 12.0 });
                let leg = v.leg_mut(id);
                leg.z = (if front { 22.0 } else { -16.0 }) + dz;
                leg.y = y;
                leg.curl = 0.9 * curl;
                leg.x = id.side() * (if front { 7.5 } else { 9.0 });
            }
            v.pelvis.y = 26.0 + 4.0 * a + 4.5 * cos_t(q - 0.86);
            v.chest.y = 27.0 + 4.0 * a + 4.0 * cos_t(q - 0.3);
            v.pelvis.z = -16.0 - 4.5 * c;
            v.chest.z = 14.0 + 5.0 * c;
            v.head.y = 47.0 + 4.0 * a + 2.6 * cos_t(q - 0.36);
            v.head.z = 27.0 + 5.0 * c;
            v.head.pitch = 7.0 * DEG - 6.0 * DEG * cos_t(q - 0.42);
            v.ear_l.pitch = 18.0 * DEG + 7.0 * DEG * cos_t(q - 0.62);
            v.ear_r.pitch = v.ear_l.pitch;
            v.ear_l.splay = 6.0 * DEG;
            v.ear_r.splay = 6.0 * DEG;
            v.tail.lift = 20.0 * DEG + 13.0 * DEG * cos_t(q - 0.16);
            v.tail.curl_up = 12.0 * DEG + 28.0 * DEG * cos_t(q - 0.42);
            v.tail.side = 5.0 * DEG * sin_t(q);
            v.tail.curl_side = 10.0 * DEG * sin_t(q - 0.15);
            v.tail.wave = 0.1;
            v.tail.phase = -TAU * q;
            v.shadow.scale = 1.0 - 0.1 * a;
            v.shadow.alpha = 1.0 - 0.15 * a;
            v
        }
        ClipId::Sit => {
            let mut v = b.sit_base;
            let c = 0.5 - 0.5 * cos_t(2.0 * q);
            v.chest.y += 0.9 * c;
            v.head.y += 1.3 * (0.5 - 0.5 * cos_t(2.0 * q - 0.08));
            v.head.x += 0.5 * sin_t(q);
            v.head.roll += 3.0 * DEG * sin_t(q);
            v.tail.curl_side += 16.0 * DEG * sin_t(q - 0.1);
            v.tail.side += 4.0 * DEG * sin_t(q);
            v.tail.curl_up += 14.0 * DEG * bump(q, 0.55, 0.13);
            v.eyes.open = 1.0 - bump(q, 0.4, 0.035);
            let a = bump(q, 0.7, 0.025);
            v.ear_r.splay += 22.0 * DEG * a;
            v.ear_r.pitch += 12.0 * DEG * a;
            v
        }
        ClipId::Loading => {
            let mut v = b.sit_base;
            let c = 0.5 - 0.5 * cos_t(2.0 * q);
            v.chest.y += 0.8 * c;
            v.head.y += 1.3 * (0.5 - 0.5 * cos_t(2.0 * q - 0.08));
            let a = win(q, 0.12, 0.46, 0.09);
            let c2 = win(q, 0.58, 0.92, 0.09);
            v.head.roll += 9.0 * DEG * a - 8.0 * DEG * c2;
            v.head.x += 1.6 * a - 1.4 * c2;
            v.ear_l.splay += 5.0 * DEG * a;
            v.ear_r.splay += 5.0 * DEG * c2;
            v.eyes.look_x = 0.0;
            v.eyes.open = 1.0 - bump(q, 0.53, 0.03);
            v.tail.curl_side += 16.0 * DEG * sin_t(q - 0.1);
            v.tail.side += 4.0 * DEG * sin_t(q);
            v.spinner.alpha = 1.0;
            v.spinner.phase = frac(0.75 + 4.0 * q);
            v
        }
        ClipId::LieDown => {
            let mut v = b.lie_down_seq.eval(q);
            v.eyes.open *= 1.0 - bump(q, 0.33, 0.045);
            v.leg_bl.y += 3.5 * bump(q, 0.12, 0.07);
            v.leg_br.y += 3.5 * bump(q, 0.19, 0.07);
            v.leg_fl.y += 3.0 * bump(q, 0.43, 0.05);
            v.leg_fr.y += 3.0 * bump(q, 0.50, 0.05);
            v.fx.zzz = smoothstep(0.92, 1.0, q);
            v.fx.phase = 0.0;
            v
        }
        ClipId::Sleep => eval_sleep_raw(&b.sleep_base, q),
        ClipId::Wake => {
            let mut v = b.wake_seq.eval(q);
            v.fx.zzz = 1.0 - smoothstep(0.0, 0.09, q);
            v.fx.phase = 0.0;
            v.leg_fl.y +=
                4.0 * bump(q, 0.27, 0.05) + 3.0 * bump(q, 0.40, 0.05) + 5.0 * bump(q, 0.66, 0.05);
            v.leg_fr.y +=
                4.0 * bump(q, 0.31, 0.05) + 3.0 * bump(q, 0.43, 0.05) + 5.0 * bump(q, 0.70, 0.05);
            let quiver = win(q, 0.44, 0.62, 0.05) * (q * 230.0).sin();
            v.tail.curl_side += 8.0 * DEG * quiver;
            apply_head_shake(&mut v, q, 0.76, 0.93, 3.5);
            v.eyes.open *= 1.0 - bump(q, 0.17, 0.03);
            v
        }
        ClipId::PawLeft => eval_paw_one(q, yaw, 1.0),
        ClipId::PawRight => eval_paw_one(q, yaw, -1.0),
        ClipId::PawBoth => {
            let mut c = b.paw_both_seq.eval(q);
            let a =
                -38.0 * DEG * yaw.sin() * smoothstep(0.04, 0.24, q) * (1.0 - smoothstep(0.28, PAW_HIT, q));
            c.root.yaw += a;
            let ca = a.cos();
            let sa = a.sin();
            for id in [LegId::BL, LegId::BR] {
                let leg = c.leg_mut(id);
                let (x, z) = (leg.x, leg.z);
                leg.x = x * ca - z * sa;
                leg.z = z * ca + x * sa;
            }
            let imp = if q < PAW_HIT {
                0.0
            } else {
                clamp(1.0 - (q - PAW_HIT) / 0.36, 0.0, 1.0).powf(1.4)
            };
            c.fx.impact_l = imp;
            c.fx.impact_r = imp;
            if q >= PAW_HIT {
                c.fx.phase = if q < 1.0 {
                    clamp((q - PAW_HIT) / 0.36, 0.0, 1.0)
                } else {
                    0.0
                };
            }
            c
        }
        ClipId::Purr360 => {
            let mut v = b.purr_seq.eval(q);
            let c = win(q, 0.07, 0.95, 0.1);
            let a = clamp((q - 0.09) / 0.8, 0.0, 1.0);
            let ramp = 0.16;
            let yaw_val = TAU
                * (if a < ramp {
                    a * a / (2.0 * ramp)
                } else if a > 1.0 - ramp {
                    1.0 - ramp - (1.0 - a) * (1.0 - a) / (2.0 * ramp)
                } else {
                    a - ramp * 0.5
                })
                / (1.0 - ramp);
            v.root.yaw = if q >= 0.89 { TAU } else { yaw_val };
            let yaw_now = v.root.yaw;
            let steps = 6.0;
            let j = yaw_now / TAU * steps;
            apply_spin_steps(&mut v, yaw_now, TAU / steps, 0.56, 12.0, win(q, 0.08, 0.92, 0.07));
            let ea = 0.5 - 0.5 * cos_t(2.0 * j - 0.05);
            v.chest.y += 1.9 * c * ea;
            v.pelvis.y += 1.6 * c * (0.5 - 0.5 * cos_t(2.0 * j - 0.12));
            v.head.y += 2.0 * c * (0.5 - 0.5 * cos_t(2.0 * j - 0.16));
            v.head.roll += 7.0 * DEG * c * sin_t(j - 0.1);
            v.head.yaw += 14.0 * DEG * c;
            v.chest.roll += 4.0 * DEG * c * sin_t(j);
            v.pelvis.roll -= 4.0 * DEG * c * sin_t(j);
            v.tail.wave += 0.1 * c;
            v.tail.phase = -TAU * 9.0 * q;
            v.tail.curl_side += 9.0 * DEG * c * (TAU * 17.0 * q).sin()
                - 10.0 * DEG * c * win(q, 0.1, 0.9, 0.15);
            v.eyes.happy = smoothstep(0.09, 0.14, q) * (1.0 - smoothstep(0.9, 0.95, q));
            v.fx.purr = c;
            v.fx.hearts = win(q, 0.16, 0.97, 0.1);
            v.fx.phase = if q < 1.0 { frac(q * 2.0) } else { 0.0 };
            v
        }
        ClipId::SpinFall => {
            let mut v = b.spin_fall_seq.eval(q);
            bake_root_xz(&mut v);
            let c = clamp((q - 0.05) / 0.35, 0.0, 1.0);
            let lut_pos = c * 200.0;
            let idx = (lut_pos.floor() as usize).min(199);
            let a = 3.0 * TAU * mix(b.spin_turns_lut[idx], b.spin_turns_lut[idx + 1], lut_pos - idx as f32)
                / b.spin_turns_lut[200];
            let spin_w = win(q, 0.07, 0.43, 0.05);
            v.root.yaw += a;
            apply_spin_steps(&mut v, a, TAU * 0.42, 0.5, 12.0, spin_w);
            v.root.x += 3.5 * spin_w * sin_t(a / TAU);
            v.root.z += 3.5 * spin_w * cos_t(a / TAU);
            v.root.roll += 6.0 * DEG * spin_w * sin_t(c * 3.0);
            v.head.roll += 9.0 * DEG * spin_w * sin_t(c * 3.0 - 0.12);
            let kick_w = win(q, 0.64, 0.85, 0.05);
            let l = (q - 0.64) / 0.115;
            v.leg_fl.z += 3.5 * kick_w * sin_t(l);
            v.leg_bl.z += 3.0 * kick_w * sin_t(l - 0.3);
            v.leg_fr.z += 2.0 * kick_w * sin_t(l - 0.5);
            v.leg_br.y += 2.0 * kick_w * sin_t(l - 0.2);
            v.head.roll += 7.0 * DEG * kick_w * sin_t(l * 0.5);
            v.tail.curl_up += 40.0 * DEG * bump(q, 0.745, 0.05);
            v.eyes.dizzy = smoothstep(0.12, 0.2, q) * (1.0 - smoothstep(0.885, 0.9, q));
            apply_head_shake(&mut v, q, 0.885, 0.985, 3.0);
            v.eyes.phase = if q < 0.92 { 3.0 * q * TAU } else { 0.0 };
            v.fx.stars = smoothstep(0.52, 0.6, q) * (1.0 - smoothstep(0.85, 0.9, q));
            v.fx.phase = if q < 0.95 { frac(q * 3.0) } else { 0.0 };
            v
        }
        ClipId::Stretch => stretch_at(q, 0.0),
        ClipId::Meow => {
            let mut v = b.idle0;
            apply_scream(&mut v, meow_at(q), 1.0, q * 1.1);
            v
        }
        ClipId::Roll => {
            let mut v = b.roll_base;
            let c = TAU * q;
            v.root.pitch = c;
            let a = (0.5 + 0.5 * (c - 130.0 * DEG).cos()).powf(1.5);
            v.ear_l.pitch = (10.0 + 85.0 * a) * DEG;
            v.ear_r.pitch = v.ear_l.pitch;
            v.root.y = 2.0 * a;
            v.shadow.scale = 1.0 - 0.06 * a;
            v
        }
    }
}
