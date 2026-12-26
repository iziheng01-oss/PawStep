//! AG-03: Pure procedural pose overlay (`Overlay` implementing `contracts::Animator`).
#![allow(dead_code)]

use std::f32::consts::PI;

use crate::contracts::{Animator, Gesture, Layer, Motion};
use crate::pose::{clamp, mix, smoothstep, Pose, DEG, FULL_DIM, TAU};

const MAX_SPEED_CLAMP: f32 = 4000.0;
const MAX_TILT_CLAMP: f32 = 35.0 * DEG;

/// Pure, side-effect-free skeletal pose overlay implementing `contracts::Animator`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overlay;

impl Animator for Overlay {
    fn apply(base: Pose, layer: Layer) -> Pose {
        // Strict contract: weight == 0 (or non-positive / non-finite) returns base untouched.
        if !layer.weight.is_finite() || layer.weight <= 0.0 {
            return base;
        }
        let w = clamp(layer.weight, 0.0, 1.0);
        let progress = sanitize_unit(layer.progress);
        let elapsed = sanitize_non_neg(layer.elapsed);
        let motion = sanitize_motion(layer.motion);

        let target = match layer.gesture {
            Gesture::Breathe => apply_breathe(base, elapsed, progress),
            Gesture::Blink => apply_blink(base, progress),
            Gesture::Twitch => apply_twitch(base, elapsed, progress),
            Gesture::Wag => apply_wag(base, elapsed, progress),
            Gesture::Look => apply_look(base, elapsed, progress),
            Gesture::Sniff => apply_sniff(base, elapsed, progress),
            Gesture::Groom => apply_groom(base, elapsed, progress),
            Gesture::Shake => apply_shake(base, elapsed, progress),
            Gesture::Relax => apply_relax(base, elapsed, progress),
            Gesture::Dream => apply_dream(base, elapsed, progress),
            Gesture::Pet => apply_pet(base, elapsed, progress),
            Gesture::Hang => apply_hang(base, elapsed, progress, motion),
            Gesture::Right => apply_right(base, elapsed, progress, motion),
            Gesture::Land => apply_land(base, progress, motion),
        };

        let mut blended = Pose::lerp(&base, &target, w);
        // Preserve base ground heading exactly for airborne righting/landing overlays.
        if matches!(layer.gesture, Gesture::Right | Gesture::Land) {
            blended.root.yaw = base.root.yaw;
        }
        sanitize_pose(blended, base)
    }
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        clamp(v, 0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.min(1.0e6)
    } else {
        0.0
    }
}

#[inline]
fn bell(p: f32) -> f32 {
    (p * PI).sin().max(0.0)
}

#[inline]
fn env_window(p: f32, edge: f32) -> f32 {
    smoothstep(0.0, edge, p) * (1.0 - smoothstep(1.0 - edge, 1.0, p))
}

fn sanitize_motion(mut m: Motion) -> Motion {
    if !m.ground.x.is_finite() {
        m.ground.x = 0.0;
    }
    if !m.ground.y.is_finite() {
        m.ground.y = 0.0;
    }
    m.height = if m.height.is_finite() {
        m.height.clamp(0.0, 4000.0)
    } else {
        0.0
    };
    m.tilt_rad = if m.tilt_rad.is_finite() {
        m.tilt_rad.clamp(-MAX_TILT_CLAMP, MAX_TILT_CLAMP)
    } else {
        0.0
    };
    m.velocity.x = if m.velocity.x.is_finite() {
        m.velocity.x.clamp(-MAX_SPEED_CLAMP, MAX_SPEED_CLAMP)
    } else {
        0.0
    };
    m.velocity.y = if m.velocity.y.is_finite() {
        m.velocity.y.clamp(-MAX_SPEED_CLAMP, MAX_SPEED_CLAMP)
    } else {
        0.0
    };
    m.vz = if m.vz.is_finite() {
        m.vz.clamp(-MAX_SPEED_CLAMP, MAX_SPEED_CLAMP)
    } else {
        0.0
    };
    m.impact = sanitize_unit(m.impact);
    m
}

fn sanitize_pose(pose: Pose, fallback: Pose) -> Pose {
    let mut vals = pose.to_full_vec();
    let fb = fallback.to_full_vec();
    for i in 0..FULL_DIM {
        if !vals[i].is_finite() {
            vals[i] = if fb[i].is_finite() { fb[i] } else { 0.0 };
        }
    }
    let mut out = Pose::from_full_vec(&vals);
    out.root.squash = clamp(out.root.squash, 0.65, 1.45);
    out.eyes.open = clamp(out.eyes.open, 0.0, 1.25);
    out.eyes.happy = clamp(out.eyes.happy, 0.0, 1.0);
    out.eyes.dizzy = clamp(out.eyes.dizzy, 0.0, 1.0);
    out.mouth.open = clamp(out.mouth.open, 0.0, 1.0);
    out.shadow.alpha = clamp(out.shadow.alpha, 0.08, 1.0);
    out.shadow.scale = clamp(out.shadow.scale, 0.35, 1.35);
    out
}

fn apply_height_shadow(p: &mut Pose, height: f32) {
    if height <= 0.0 {
        return;
    }
    let h_norm = clamp(height / 260.0, 0.0, 1.0);
    p.shadow.alpha *= mix(1.0, 0.22, h_norm);
    p.shadow.scale *= mix(1.0, 0.62, h_norm);
}

fn apply_breathe(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let phase = if elapsed > 0.0 { elapsed * 0.45 } else { progress };
    let c = 0.5 - 0.5 * (phase * TAU).cos();
    p.chest.y += 1.4 * c;
    p.pelvis.y += 0.8 * c;
    p.head.y += 1.1 * (0.5 - 0.5 * ((phase - 0.06) * TAU).cos());
    p.root.squash *= 1.0 + 0.025 * c;
    p
}

fn apply_blink(mut p: Pose, progress: f32) -> Pose {
    let shut = bell(progress).powf(1.4);
    p.eyes.open *= 1.0 - shut;
    p
}

fn apply_twitch(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.2);
    let pulse = ((progress * 2.0 + elapsed * 0.5) * TAU).sin().abs() * env;
    p.ear_l.splay += 22.0 * DEG * pulse;
    p.ear_l.pitch += 14.0 * DEG * pulse;
    p.ear_r.splay += 8.0 * DEG * pulse;
    p.tail.curl_side += 12.0 * DEG * env * (progress * TAU).sin();
    p
}

fn apply_wag(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.15).max(0.35);
    let cyc = if elapsed > 0.0 { elapsed * 1.4 } else { progress * 2.0 };
    p.tail.side += 24.0 * DEG * env * (cyc * TAU).sin();
    p.tail.curl_side += 32.0 * DEG * env * ((cyc - 0.12) * TAU).sin();
    p.tail.lift += 8.0 * DEG * env;
    p
}

fn apply_look(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.2);
    let dir = if (elapsed * 0.5).sin() >= 0.0 { 1.0 } else { -1.0 };
    p.head.roll += 16.0 * DEG * env * dir;
    p.head.yaw += 14.0 * DEG * env * dir;
    p.head.pitch -= 5.0 * DEG * env;
    p.ear_l.pitch -= 6.0 * DEG * env;
    p.ear_r.pitch -= 6.0 * DEG * env;
    p.eyes.look_x = clamp(p.eyes.look_x + 0.35 * env * dir, -1.0, 1.0);
    p.eyes.open = (p.eyes.open + 0.08 * env).min(1.15);
    p
}

fn apply_sniff(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.18);
    let bob = ((progress * 5.0 + elapsed * 2.0) * TAU).sin();
    p.chest.y -= 5.5 * env;
    p.chest.z += 3.0 * env;
    p.head.y -= 17.0 * env + 1.6 * env * bob;
    p.head.z += 7.5 * env;
    p.head.pitch += (22.0 * DEG + 4.0 * DEG * bob) * env;
    p.ear_l.pitch += 10.0 * DEG * env;
    p.ear_r.pitch += 10.0 * DEG * env;
    p.tail.lift += 14.0 * DEG * env;
    p
}

fn apply_groom(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.16);
    let lick = 0.5 - 0.5 * ((progress * 3.0 + elapsed * 1.2) * TAU).cos();
    p.pelvis.y = mix(p.pelvis.y, 16.0, 0.7 * env);
    p.chest.y = mix(p.chest.y, 31.0, 0.5 * env);
    p.head.y -= (6.0 + 4.0 * lick) * env;
    p.head.pitch += (14.0 + 8.0 * lick) * DEG * env;
    p.head.yaw += 12.0 * DEG * env;
    p.head.roll -= 10.0 * DEG * env;
    // Raise front-left paw smoothly near face for licking.
    p.leg_fl.x = mix(p.leg_fl.x, 8.0, env);
    p.leg_fl.y = mix(p.leg_fl.y, 34.0 + 6.0 * lick, env);
    p.leg_fl.z = mix(p.leg_fl.z, 24.0, env);
    p.leg_fl.curl = mix(p.leg_fl.curl, 0.75, env);
    p.eyes.open = mix(p.eyes.open, 0.25, env);
    p.eyes.happy = p.eyes.happy.max(0.55 * env);
    p
}

fn apply_shake(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.18);
    let w = ((progress * 6.0 + elapsed * 4.0) * TAU).sin() * env;
    let w_head = ((progress * 6.0 + elapsed * 4.0 - 0.08) * TAU).sin() * env;
    p.root.roll += 16.0 * DEG * w;
    p.chest.roll += 22.0 * DEG * w;
    p.pelvis.roll -= 12.0 * DEG * w;
    p.head.roll += 30.0 * DEG * w_head;
    p.ear_l.splay += 26.0 * DEG * env;
    p.ear_r.splay += 26.0 * DEG * env;
    p.ear_l.pitch += 16.0 * DEG * env;
    p.ear_r.pitch += 16.0 * DEG * env;
    p.eyes.open = mix(p.eyes.open, 0.15, env);
    p.tail.side -= 22.0 * DEG * w;
    p
}

fn apply_relax(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.15).max(0.6);
    let breath = 0.5 - 0.5 * ((elapsed * 0.35 + progress) * TAU).cos();
    p.pelvis.y = mix(p.pelvis.y, 13.0 + breath, env);
    p.chest.y = mix(p.chest.y, 14.0 + 1.2 * breath, env);
    p.head.y = mix(p.head.y, 20.0 + 0.6 * breath, env);
    p.head.roll += 14.0 * DEG * env;
    p.leg_fl.curl = mix(p.leg_fl.curl, 0.85, env);
    p.leg_fr.curl = mix(p.leg_fr.curl, 0.85, env);
    p.leg_bl.curl = mix(p.leg_bl.curl, 0.70, env);
    p.leg_br.curl = mix(p.leg_br.curl, 0.70, env);
    p.eyes.open = mix(p.eyes.open, 0.18, env);
    p.eyes.happy = p.eyes.happy.max(0.65 * env);
    p.tail.lift = mix(p.tail.lift, -5.0 * DEG, env);
    p
}

fn apply_dream(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.2);
    let twitch = ((progress * 3.0 + elapsed * 2.5) * TAU).sin() * env;
    p.eyes.open = 0.0;
    p.leg_fl.y += 3.5 * twitch.max(0.0);
    p.leg_fl.z += 3.0 * twitch;
    p.leg_fr.y += 2.5 * (-twitch).max(0.0);
    p.ear_l.splay += 14.0 * DEG * twitch.abs();
    p.tail.curl_side += 10.0 * DEG * twitch;
    p.fx.zzz = p.fx.zzz.max(0.8 * env);
    p
}

fn apply_pet(mut p: Pose, elapsed: f32, progress: f32) -> Pose {
    let env = env_window(progress, 0.12).max(0.5);
    let purr_wave = 0.5 - 0.5 * ((elapsed * 1.1 + progress) * TAU).cos();
    // Squint happily, lean subtly into hand, sink softly.
    p.pelvis.y -= 4.0 * env;
    p.chest.y -= 5.0 * env - 0.8 * purr_wave;
    p.head.y -= 3.0 * env;
    p.head.pitch -= 7.0 * DEG * env;
    p.head.roll += 8.0 * DEG * env * (elapsed * 0.6).sin();
    p.ear_l.splay += 10.0 * DEG * env;
    p.ear_r.splay += 10.0 * DEG * env;
    p.ear_l.pitch += 8.0 * DEG * env;
    p.ear_r.pitch += 8.0 * DEG * env;
    p.eyes.open = mix(p.eyes.open, 0.12, env);
    p.eyes.happy = p.eyes.happy.max(0.92 * env);
    p.fx.purr = p.fx.purr.max(0.85 * env);
    p.fx.hearts = p.fx.hearts.max(0.45 * env);
    p.tail.lift += 16.0 * DEG * env;
    p.tail.curl_up += 12.0 * DEG * env;
    p
}

fn apply_hang(mut p: Pose, elapsed: f32, progress: f32, motion: Motion) -> Pose {
    // Scruff-held dangle: body slightly elongated, limbs hang down, tail lags behind sway.
    p.root.roll += motion.tilt_rad;
    p.root.squash *= 0.88;
    p.pelvis.y -= 9.0;
    p.pelvis.z -= 4.0;
    p.chest.y += 3.0;
    p.head.y += 6.0;
    p.head.pitch += 8.0 * DEG;

    // Dangling legs below body.
    p.leg_fl.y = -14.0;
    p.leg_fr.y = -14.0;
    p.leg_bl.y = -18.0;
    p.leg_br.y = -18.0;
    p.leg_fl.z = 11.0;
    p.leg_fr.z = 11.0;
    p.leg_bl.z = -12.0;
    p.leg_br.z = -12.0;
    p.leg_fl.curl = 0.25;
    p.leg_fr.curl = 0.25;
    p.leg_bl.curl = 0.20;
    p.leg_br.curl = 0.20;

    // Tail hangs down and lags opposite to body tilt.
    p.tail.lift = -38.0 * DEG;
    p.tail.side = clamp(-motion.tilt_rad * 1.45, -55.0 * DEG, 55.0 * DEG);
    p.tail.curl_side = clamp(-motion.tilt_rad * 1.8, -65.0 * DEG, 65.0 * DEG);
    p.tail.ground = 0.0;

    // Time-staged scruff reactions from ANIMATION_SPEC.md:
    // 0-2s wide eyes, 2-5s kicking legs, 5-10s occasional paw wave & meow plea, >10s relaxed.
    if elapsed < 2.0 {
        p.eyes.open = 1.15;
        p.ear_l.pitch -= 6.0 * DEG;
        p.ear_r.pitch -= 6.0 * DEG;
    } else if elapsed < 5.0 {
        let kick_env = smoothstep(2.0, 2.3, elapsed) * (1.0 - smoothstep(4.6, 5.0, elapsed));
        let k = ((elapsed - 2.0) * 5.2 * TAU).sin() * kick_env;
        p.leg_fl.z += 9.0 * k;
        p.leg_fr.z -= 9.0 * k;
        p.leg_bl.z -= 11.0 * k;
        p.leg_br.z += 11.0 * k;
        p.leg_bl.y += 6.0 * k.abs();
        p.leg_br.y += 6.0 * (-k).max(0.0);
        p.eyes.open = 1.05;
    } else if elapsed < 10.0 {
        let phase = (elapsed - 5.0) % 2.5;
        let wave = env_window(clamp(phase / 1.2, 0.0, 1.0), 0.2);
        let sway = (elapsed * 3.0 * TAU).sin() * wave;
        p.leg_fl.y = mix(p.leg_fl.y, 12.0, wave);
        p.leg_fl.z = mix(p.leg_fl.z, 25.0 + 4.0 * sway, wave);
        p.mouth.open = p.mouth.open.max(0.65 * bell(clamp(phase / 0.8, 0.0, 1.0)));
        p.fx.meow = p.fx.meow.max(0.8 * bell(clamp(phase / 0.8, 0.0, 1.0)));
        p.eyes.open = 0.92;
    } else {
        // Relaxed dangle after 10s.
        let settle = smoothstep(10.0, 11.0, elapsed);
        p.eyes.open = mix(0.92, 0.55, settle);
        p.leg_fl.curl = mix(0.25, 0.45, settle);
        p.leg_fr.curl = mix(0.25, 0.45, settle);
    }

    if motion.dizzy {
        p.ear_l.pitch += 32.0 * DEG;
        p.ear_r.pitch += 32.0 * DEG;
        p.ear_l.splay += 28.0 * DEG;
        p.ear_r.splay += 28.0 * DEG;
        p.eyes.dizzy = 1.0;
        p.eyes.phase = (elapsed + progress) * 2.0;
        p.fx.stars = p.fx.stars.max(0.9);
    }

    apply_height_shadow(&mut p, motion.height);
    p
}

fn apply_right(mut p: Pose, elapsed: f32, progress: f32, motion: Motion) -> Pose {
    let speed = (motion.velocity.x * motion.velocity.x + motion.velocity.y * motion.velocity.y).sqrt();
    let speed_norm = clamp(speed / 2200.0, 0.0, 1.0);
    // Landing readiness ramps up cleanly over the final 30% of flight so feet point down before contact.
    let land_ready = smoothstep(0.68, 0.96, progress);
    let mid_air = env_window(progress, 0.12) * (1.0 - land_ready);

    // Base stretch in air + subtle bank from tilt.
    p.root.squash *= mix(0.93, 1.0, land_ready);
    p.tail.ground = 0.0;
    p.tail.lift = mix(20.0 * DEG, 50.0 * DEG, mid_air);

    if speed_norm < 0.25 {
        // Low speed: gentle aerial stretch.
        p.root.pitch += 6.0 * DEG * mid_air;
        p.leg_fl.y = mix(p.leg_fl.y, -10.0, mid_air);
        p.leg_fr.y = mix(p.leg_fr.y, -10.0, mid_air);
        p.leg_bl.y = mix(p.leg_bl.y, -12.0, mid_air);
        p.leg_br.y = mix(p.leg_br.y, -12.0, mid_air);
    } else if speed_norm < 0.58 {
        // Medium speed: forward lean and streamlined paws.
        p.root.pitch += 22.0 * DEG * mid_air;
        p.root.roll += motion.tilt_rad * 0.7 * (1.0 - land_ready);
        p.leg_fl.z += 12.0 * mid_air;
        p.leg_fr.z += 12.0 * mid_air;
        p.leg_bl.z -= 12.0 * mid_air;
        p.leg_br.z -= 12.0 * mid_air;
        p.ear_l.pitch += 14.0 * DEG * mid_air;
        p.ear_r.pitch += 14.0 * DEG * mid_air;
    } else if speed_norm < 0.85 {
        // Strong throw: righting-reflex spine twist before aligning feet down.
        let twist_dir = if motion.velocity.x >= 0.0 { 1.0 } else { -1.0 };
        let twist = bell(clamp(progress / 0.85, 0.0, 1.0));
        p.chest.roll += 34.0 * DEG * twist * twist_dir;
        p.pelvis.roll -= 26.0 * DEG * twist * twist_dir;
        p.root.pitch += 28.0 * DEG * mid_air;
        p.leg_fl.y = mix(p.leg_fl.y, -8.0, mid_air);
        p.leg_fr.y = mix(p.leg_fr.y, -8.0, mid_air);
        p.leg_bl.y = mix(p.leg_bl.y, -12.0, mid_air);
        p.leg_br.y = mix(p.leg_br.y, -12.0, mid_air);
        p.ear_l.pitch += 22.0 * DEG * mid_air;
        p.ear_r.pitch += 22.0 * DEG * mid_air;
    } else {
        // Extreme speed: single clean 360° mid-air flip that completes before touchdown.
        let flip_u = smoothstep(0.06, 0.82, progress);
        let flip_angle = flip_u * TAU;
        p.root.pitch += flip_angle;
        p.chest.roll += 20.0 * DEG * bell(flip_u);
        p.leg_fl.curl = mix(p.leg_fl.curl, 0.65, bell(flip_u));
        p.leg_fr.curl = mix(p.leg_fr.curl, 0.65, bell(flip_u));
        p.leg_bl.curl = mix(p.leg_bl.curl, 0.65, bell(flip_u));
        p.leg_br.curl = mix(p.leg_br.curl, 0.65, bell(flip_u));
        p.ear_l.pitch += 26.0 * DEG * mid_air;
        p.ear_r.pitch += 26.0 * DEG * mid_air;
    }

    // Touchdown anticipation: paws reach downward, torso levels out upright.
    if land_ready > 0.0 {
        p.root.pitch = mix(p.root.pitch, 0.0, land_ready);
        p.root.roll = mix(p.root.roll, 0.0, land_ready);
        p.chest.roll = mix(p.chest.roll, 0.0, land_ready);
        p.pelvis.roll = mix(p.pelvis.roll, 0.0, land_ready);
        p.leg_fl.y = mix(p.leg_fl.y, -6.0, land_ready);
        p.leg_fr.y = mix(p.leg_fr.y, -6.0, land_ready);
        p.leg_bl.y = mix(p.leg_bl.y, -6.0, land_ready);
        p.leg_br.y = mix(p.leg_br.y, -6.0, land_ready);
        p.leg_fl.curl = mix(p.leg_fl.curl, 0.05, land_ready);
        p.leg_fr.curl = mix(p.leg_fr.curl, 0.05, land_ready);
        p.leg_bl.curl = mix(p.leg_bl.curl, 0.05, land_ready);
        p.leg_br.curl = mix(p.leg_br.curl, 0.05, land_ready);
    }

    if motion.dizzy {
        p.eyes.dizzy = 1.0;
        p.eyes.phase = (elapsed + progress) * 2.0;
    }

    apply_height_shadow(&mut p, motion.height);
    p
}

fn apply_land(mut p: Pose, progress: f32, motion: Motion) -> Pose {
    let impact = motion.impact;
    let recover = smoothstep(0.0, 1.0, progress);
    let hit_bell = bell(clamp(progress / 0.55, 0.0, 1.0));

    if impact < 0.25 {
        // Gentle knee bend & quick recovery.
        p.pelvis.y -= 4.5 * hit_bell;
        p.chest.y -= 5.0 * hit_bell;
        p.head.y -= 4.0 * hit_bell;
        p.root.squash *= 1.0 + 0.06 * hit_bell;
    } else if impact < 0.55 {
        // Normal squash & spring rebound.
        let squash = (progress * 1.4 * PI).sin() * (1.0 - recover);
        p.pelvis.y -= 9.5 * hit_bell;
        p.chest.y -= 10.5 * hit_bell;
        p.head.y -= 9.0 * hit_bell;
        p.root.squash *= 1.0 + 0.16 * squash;
        p.tail.lift += 16.0 * DEG * hit_bell;
    } else if impact < 0.80 {
        // Heavier landing: cushioned tuck roll finishing upright by progress=1.0.
        let roll_u = smoothstep(0.05, 0.78, progress);
        p.root.pitch += roll_u * TAU;
        let crouch = bell(clamp(progress / 0.75, 0.0, 1.0));
        p.pelvis.y -= 12.0 * crouch;
        p.chest.y -= 12.0 * crouch;
        p.head.y -= 14.0 * crouch;
        p.root.squash *= 1.0 + 0.14 * hit_bell;
        p.ear_l.pitch += 18.0 * DEG * crouch;
        p.ear_r.pitch += 18.0 * DEG * crouch;
    } else {
        // Very heavy landing: flatten -> shake head -> stand up cleanly by progress=1.0.
        let flat = 1.0 - smoothstep(0.55, 0.96, progress);
        let shake_win = smoothstep(0.22, 0.35, progress) * (1.0 - smoothstep(0.75, 0.92, progress));
        let shake = ((progress - 0.22) * 8.0 * TAU).sin() * shake_win;
        p.pelvis.y -= 15.0 * flat;
        p.chest.y -= 15.5 * flat;
        p.head.y -= 18.0 * flat;
        p.root.squash *= 1.0 + 0.24 * flat;
        p.head.roll += 26.0 * DEG * shake;
        p.ear_l.pitch += 28.0 * DEG * flat;
        p.ear_r.pitch += 28.0 * DEG * flat;
        p.ear_l.splay += 22.0 * DEG * flat;
        p.ear_r.splay += 22.0 * DEG * flat;
        p.eyes.dizzy = p.eyes.dizzy.max(0.85 * flat);
        p.fx.stars = p.fx.stars.max(0.8 * flat);
    }

    if motion.dizzy {
        p.eyes.dizzy = p.eyes.dizzy.max(1.0 - smoothstep(0.6, 1.0, progress));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{Point, Stage};
    use crate::render::{CatRenderer, DrawOpts, ANCHOR_X, ANCHOR_Y, CANVAS_H, CANVAS_W};
    use crate::rig::CoatKind;
    use tiny_skia::{Pixmap, Transform};

    const ALL_GESTURES: [Gesture; 14] = [
        Gesture::Breathe,
        Gesture::Blink,
        Gesture::Twitch,
        Gesture::Wag,
        Gesture::Look,
        Gesture::Sniff,
        Gesture::Groom,
        Gesture::Shake,
        Gesture::Relax,
        Gesture::Dream,
        Gesture::Pet,
        Gesture::Hang,
        Gesture::Right,
        Gesture::Land,
    ];

    fn calm_motion() -> Motion {
        Motion {
            stage: Stage::Ground,
            ground: Point { x: 400.0, y: 400.0 },
            height: 0.0,
            tilt_rad: 0.0,
            velocity: Point::default(),
            vz: 0.0,
            impact: 0.0,
            dizzy: false,
        }
    }

    fn assert_pose_finite(p: Pose) {
        for (idx, v) in p.to_full_vec().iter().enumerate() {
            assert!(v.is_finite(), "pose channel {idx} was non-finite: {v}");
        }
    }

    #[test]
    fn weight_zero_is_bit_identical_for_all_gestures() {
        let base = Pose::rest();
        for gesture in ALL_GESTURES {
            for &bad_w in &[0.0f32, -0.5, f32::NAN] {
                let layer = Layer {
                    gesture,
                    elapsed: 3.7,
                    progress: 0.5,
                    weight: bad_w,
                    motion: Motion {
                        stage: Stage::Flight,
                        ground: Point { x: 100.0, y: 200.0 },
                        height: 180.0,
                        tilt_rad: 0.4,
                        velocity: Point { x: 2500.0, y: -900.0 },
                        vz: -600.0,
                        impact: 0.9,
                        dizzy: true,
                    },
                };
                let out = Overlay::apply(base, layer);
                assert_eq!(out, base, "weight={bad_w} must preserve base Pose identically for {gesture:?}");
            }
        }
    }

    #[test]
    fn boundary_phases_and_extreme_values_stay_finite() {
        let base = Pose::rest();
        let extreme_motion = Motion {
            stage: Stage::Flight,
            ground: Point { x: f32::NAN, y: f32::INFINITY },
            height: 1.0e9,
            tilt_rad: 99.0,
            velocity: Point { x: -1.0e8, y: f32::INFINITY },
            vz: f32::NEG_INFINITY,
            impact: 5.0,
            dizzy: true,
        };
        for gesture in ALL_GESTURES {
            for &progress in &[0.0f32, 0.25, 0.5, 0.75, 1.0, -2.0, 3.0, f32::NAN] {
                for &elapsed in &[0.0f32, 1.0, 3.5, 7.5, 12.0, -5.0, f32::INFINITY] {
                    let out = Overlay::apply(
                        base,
                        Layer {
                            gesture,
                            elapsed,
                            progress,
                            weight: 1.0,
                            motion: extreme_motion,
                        },
                    );
                    assert_pose_finite(out);
                }
            }
        }
    }

    #[test]
    fn hang_time_phases_and_dizzy_expression() {
        let base = Pose::rest();
        let held = Motion {
            stage: Stage::Held,
            height: 28.0,
            tilt_rad: 20.0 * DEG,
            ..calm_motion()
        };

        let p_wide = Overlay::apply(
            base,
            Layer { gesture: Gesture::Hang, elapsed: 1.0, progress: 0.2, weight: 1.0, motion: held },
        );
        assert!(p_wide.eyes.open > 1.05, "0-2s hang should widen eyes");
        assert!(p_wide.tail.side < 0.0, "tail should lag opposite positive tilt");

        let p_kick = Overlay::apply(
            base,
            Layer { gesture: Gesture::Hang, elapsed: 3.05, progress: 0.5, weight: 1.0, motion: held },
        );
        assert!((p_kick.leg_fl.z - p_kick.leg_fr.z).abs() > 1.0, "2-5s hang should alternate leg kicks");

        let p_plea = Overlay::apply(
            base,
            Layer { gesture: Gesture::Hang, elapsed: 5.4, progress: 0.7, weight: 1.0, motion: held },
        );
        assert!(p_plea.mouth.open > 0.2 && p_plea.fx.meow > 0.2, "5-10s hang should include meow plea");

        let p_relax = Overlay::apply(
            base,
            Layer { gesture: Gesture::Hang, elapsed: 12.0, progress: 1.0, weight: 1.0, motion: held },
        );
        assert!(p_relax.eyes.open < 0.7, ">10s hang should relax");

        let p_dizzy = Overlay::apply(
            base,
            Layer {
                gesture: Gesture::Hang,
                elapsed: 1.5,
                progress: 0.5,
                weight: 1.0,
                motion: Motion { dizzy: true, ..held },
            },
        );
        assert_eq!(p_dizzy.eyes.dizzy, 1.0);
        assert!(p_dizzy.ear_l.pitch > p_wide.ear_l.pitch + 20.0 * DEG);
    }

    #[test]
    fn flight_speed_tiers_preserve_heading_fade_shadow_and_right_before_landing() {
        let mut base = Pose::rest();
        base.root.yaw = 1.23;

        for &vx in &[120.0f32, 850.0, 1550.0, 2400.0] {
            let m = Motion {
                stage: Stage::Flight,
                height: 220.0,
                velocity: Point { x: vx, y: -150.0 },
                vz: -200.0,
                ..calm_motion()
            };
            let mid = Overlay::apply(
                base,
                Layer { gesture: Gesture::Right, elapsed: 0.3, progress: 0.5, weight: 1.0, motion: m },
            );
            let end = Overlay::apply(
                base,
                Layer { gesture: Gesture::Right, elapsed: 0.6, progress: 1.0, weight: 1.0, motion: m },
            );
            assert_pose_finite(mid);
            assert_pose_finite(end);
            assert_eq!(mid.root.yaw, base.root.yaw, "flight height must not alter ground heading");
            assert_eq!(end.root.yaw, base.root.yaw);
            assert!(mid.shadow.alpha < base.shadow.alpha, "height should fade ground shadow");
            assert!(mid.shadow.scale < base.shadow.scale, "height should soften ground shadow");
            assert!(end.root.pitch.sin().abs() < 0.05 && end.root.roll.abs() < 0.05, "must right feet-down before touchdown");
        }
    }

    #[test]
    fn landing_impact_tiers_scale_smoothly_and_recover() {
        let base = Pose::rest();
        let light = Overlay::apply(
            base,
            Layer {
                gesture: Gesture::Land,
                elapsed: 0.1,
                progress: 0.25,
                weight: 1.0,
                motion: Motion { stage: Stage::Landed, impact: 0.15, ..calm_motion() },
            },
        );
        let heavy = Overlay::apply(
            base,
            Layer {
                gesture: Gesture::Land,
                elapsed: 0.1,
                progress: 0.25,
                weight: 1.0,
                motion: Motion { stage: Stage::Landed, impact: 0.92, ..calm_motion() },
            },
        );
        let heavy_end = Overlay::apply(
            base,
            Layer {
                gesture: Gesture::Land,
                elapsed: 0.6,
                progress: 1.0,
                weight: 1.0,
                motion: Motion { stage: Stage::Landed, impact: 0.92, ..calm_motion() },
            },
        );
        assert!(heavy.chest.y < light.chest.y, "heavy landing should compress deeper than light");
        assert!(heavy.eyes.dizzy > 0.5, "very heavy landing should show dazed shake");
        assert!((heavy_end.chest.y - base.chest.y).abs() < 1.0, "heavy landing should stand back up at progress=1");
    }

    #[test]
    fn both_coats_eight_directions_render_cleanly_at_start_mid_end() {
        let mut renderer = CatRenderer::new();
        let w = CANVAS_W.ceil() as u32;
        let h = CANVAS_H.ceil() as u32;
        let mut pm = Pixmap::new(w, h).unwrap();

        for coat in [CoatKind::Black, CoatKind::Orange] {
            for dir in 0..8 {
                let mut base = Pose::rest();
                base.root.yaw = (dir as f32) * (TAU / 8.0) - PI;
                for gesture in [Gesture::Pet, Gesture::Hang, Gesture::Right, Gesture::Land] {
                    for &progress in &[0.0f32, 0.5, 1.0] {
                        let motion = Motion {
                            stage: Stage::Flight,
                            height: 120.0 * (1.0 - progress),
                            tilt_rad: 22.0 * DEG,
                            velocity: Point { x: 1800.0, y: -300.0 },
                            vz: 200.0 - 500.0 * progress,
                            impact: 0.7,
                            dizzy: gesture as u8 == Gesture::Hang as u8,
                            ..calm_motion()
                        };
                        let pose = Overlay::apply(
                            base,
                            Layer { gesture, elapsed: 3.0, progress, weight: 1.0, motion },
                        );
                        assert_pose_finite(pose);
                        pm.fill(tiny_skia::Color::TRANSPARENT);
                        renderer.draw(
                            &mut pm,
                            &pose,
                            DrawOpts {
                                x: ANCHOR_X,
                                y: ANCHOR_Y,
                                scale: 1.0,
                                coat,
                                shadow: true,
                                outline: true,
                                rim: true,
                                fx: true,
                                debug: false,
                                view: None,
                            },
                            Transform::identity(),
                        );
                        let non_empty = pm.data().chunks_exact(4).any(|px| px[3] > 20);
                        assert!(non_empty, "rendered frame was blank for {coat:?} dir={dir} {gesture:?} p={progress}");
                    }
                }
            }
        }
    }
}
