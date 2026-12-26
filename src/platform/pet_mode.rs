//! Desktop Pet runtime coordinator wiring AG-01 (`Brain`) and AG-03 (`Overlay`)
//! with `CatController`, an attention mechanism for nearby cursor play, and
//! immediate non-repeating random tap animations (no grab/drag/toss).

use crate::animation::Overlay;
use crate::clips::ClipId;
use crate::config::AppConfig;
use crate::contracts::{
    Animator, Behavior, Gesture, Intent, Layer, Motion, Point, Stage, Stimulus, World,
};
use crate::controller::CatController;
use crate::pet::Brain;
use crate::pose::Pose;
use tiny_skia::Pixmap;

const BRAIN_DECIDE_PERIOD_S: f32 = 0.20;
const ATTENTION_RADIUS_LOGICAL: f32 = 260.0;
const ATTENTION_TRIGGER_S: f32 = 1.0;
const ATTENTION_PAW_DIST_LOGICAL: f32 = 62.0;
const ATTENTION_COOLDOWN_LO_S: f32 = 10.0;
const ATTENTION_COOLDOWN_HI_S: f32 = 15.0;
const ORBIT_DURATION_S: f32 = 2.6;

const TAP_CLIPS: [ClipId; 7] = [
    ClipId::Roll,
    ClipId::Meow,
    ClipId::Purr360,
    ClipId::Stretch,
    ClipId::PawLeft,
    ClipId::PawRight,
    ClipId::PawBoth,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PetInput {
    Tap(Point),
    Wheel(i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AttentionState {
    Idle,
    Approach { timer: f32 },
    Orbit { timer: f32, angle: f32, dir: f32 },
    Play { timer: f32, clip: ClipId },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PetStepOut {
    pub x: f32,
    pub y: f32,
    pub pose: Pose,
    pub state: ClipId,
    pub purring: bool,
    pub meow_loud: Option<f32>,
    pub pat_both: Option<bool>,
}

pub(super) struct PetRuntime {
    brain: Brain,
    rng: u64,
    decide_accum: f32,
    intent: Intent,
    pos: Point,
    vel: Point,

    attention: AttentionState,
    attention_dwell_s: f32,
    attention_cooldown_s: f32,
    last_attention_idx: usize,
    last_tap_idx: usize,
    tap_hold_s: f32,

    blink_elapsed: f32,
    blink_active: bool,
    ambient_timer: f32,
    last_pointer: Point,
    pending_stimulus: Option<Stimulus>,
    pending_meow: Option<f32>,
    pending_pat: Option<bool>,
}

impl PetRuntime {
    pub fn new(start: Point, seed: u64) -> Self {
        Self {
            brain: Brain::new(seed),
            rng: seed ^ 0x517C_C1B7_2722_0A95 | 1,
            decide_accum: BRAIN_DECIDE_PERIOD_S,
            intent: Intent {
                target: start,
                clip: ClipId::Idle,
                hold_s: 0.0,
                gaze: None,
            },
            pos: start,
            vel: Point::default(),
            attention: AttentionState::Idle,
            attention_dwell_s: 0.0,
            attention_cooldown_s: 0.0,
            last_attention_idx: usize::MAX,
            last_tap_idx: usize::MAX,
            tap_hold_s: 0.0,
            blink_elapsed: 0.0,
            blink_active: false,
            ambient_timer: 0.0,
            last_pointer: start,
            pending_stimulus: None,
            pending_meow: None,
            pending_pat: None,
        }
    }

    fn next_rand(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn pick_non_repeating(&mut self, len: usize, last: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        let mut idx = (self.next_rand() as usize) % len;
        if idx == last {
            idx = (idx + 1 + ((self.next_rand() as usize) % (len - 1))) % len;
        }
        idx
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        let u = ((self.next_rand() >> 40) as f32) / ((1u32 << 24) as f32);
        lo + (hi - lo) * u
    }

    pub fn sync_position(&mut self, p: Point) {
        self.pos = p;
        self.intent.target = p;
        self.vel = Point::default();
        self.attention = AttentionState::Idle;
        self.attention_dwell_s = 0.0;
        self.tap_hold_s = 0.0;
    }

    pub fn cancel(&mut self, world: World<'_>, cfg: &AppConfig) {
        self.attention = AttentionState::Idle;
        self.attention_dwell_s = 0.0;
        self.tap_hold_s = 0.0;
        self.vel = Point::default();
        self.intent = self
            .brain
            .decide(world, cfg.pet_character(), Stimulus::Interrupted);
        self.decide_accum = 0.0;
    }

    pub fn handle_input(
        &mut self,
        ev: PetInput,
        world: World<'_>,
        cfg: &AppConfig,
        controller: &mut CatController,
        now_ms: f64,
    ) {
        match ev {
            PetInput::Tap(_pt) => {
                if cfg.pet_click_through {
                    return;
                }
                // Cancel ongoing attention approach/orbit so tap feels instant.
                self.attention = AttentionState::Idle;
                self.attention_dwell_s = 0.0;

                // Wake immediately if sleeping, otherwise pick a non-repeating random tap clip.
                let clip = if matches!(controller.state(), ClipId::Sleep | ClipId::LieDown) {
                    ClipId::Wake
                } else {
                    let idx = self.pick_non_repeating(TAP_CLIPS.len(), self.last_tap_idx);
                    self.last_tap_idx = idx;
                    TAP_CLIPS[idx]
                };

                self.blink_active = true;
                self.blink_elapsed = 0.0;
                self.tap_hold_s = match clip {
                    ClipId::Roll => 1.35,
                    ClipId::Stretch => 1.85,
                    ClipId::Purr360 => clip.duration().min(2.4),
                    _ => clip.duration().max(0.75),
                };

                controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
                controller.sync_cursor_silent(self.pos.x, self.pos.y, now_ms);
                controller.trigger(clip);
                match clip {
                    ClipId::Meow => self.pending_meow = Some(0.65),
                    ClipId::PawLeft | ClipId::PawRight => self.pending_pat = Some(false),
                    ClipId::PawBoth => self.pending_pat = Some(true),
                    _ => {}
                }
                self.pending_stimulus = Some(Stimulus::Tap);
            }
            PetInput::Wheel(delta) => {
                if cfg.pet_click_through {
                    return;
                }
                controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
                controller.scroll(0.0, -(delta as f32), Some(now_ms));
                self.tap_hold_s = self.tap_hold_s.max(0.9);
            }
        }
    }

    pub fn step(
        &mut self,
        world: World<'_>,
        cfg: &AppConfig,
        controller: &mut CatController,
        hovering_cat: bool,
        dt: f32,
        now_ms: f64,
    ) -> PetStepOut {
        let scale = world.scale.max(0.25);
        let prefs = cfg.pet_character();
        let ptr_dist = dist(self.pos, world.pointer);
        let ptr_moved = dist(world.pointer, self.last_pointer);
        self.last_pointer = world.pointer;

        self.attention_cooldown_s = (self.attention_cooldown_s - dt).max(0.0);
        self.tap_hold_s = (self.tap_hold_s - dt).max(0.0);

        // Keep CatController from auto-sleeping after 2.2s of stillness!
        let brain_sleeping = matches!(self.intent.clip, ClipId::LieDown | ClipId::Sleep);
        if !brain_sleeping {
            controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
        }

        // 1. Attention Mechanism: if cursor lingers or wiggles within ~260px for ~1s, go play!
        let can_notice = cfg.pet_attention
            && self.tap_hold_s <= 0.0
            && self.attention == AttentionState::Idle
            && self.attention_cooldown_s <= 0.0
            && !brain_sleeping;

        if can_notice && ptr_dist <= ATTENTION_RADIUS_LOGICAL * scale {
            // Wiggling near the cat builds attention slightly faster than still hovering.
            let boost = if ptr_moved > 2.5 * scale { 1.35 } else { 1.0 };
            self.attention_dwell_s += dt * boost;
            if self.attention_dwell_s >= ATTENTION_TRIGGER_S {
                self.attention_dwell_s = 0.0;
                self.attention = AttentionState::Approach { timer: 3.2 };
                controller.alert();
            }
        } else if self.attention == AttentionState::Idle {
            self.attention_dwell_s = (self.attention_dwell_s - dt * 1.5).max(0.0);
        }

        // 2. Drive either Attention interaction, Tap hold, or autonomous Brain!
        let mut active_gaze = self.intent.gaze;
        match self.attention {
            AttentionState::Approach { mut timer } => {
                timer -= dt;
                let paw_dist = ATTENTION_PAW_DIST_LOGICAL * scale;
                active_gaze = Some(world.pointer);
                if ptr_dist > ATTENTION_RADIUS_LOGICAL * 2.2 * scale || timer <= 0.0 {
                    self.finish_attention();
                } else if ptr_dist <= paw_dist {
                    self.start_attention_play(world.pointer, controller, now_ms);
                } else {
                    let speed = 240.0 * scale;
                    let step = (speed * dt).min((ptr_dist - paw_dist * 0.7).max(0.0));
                    let nx = (world.pointer.x - self.pos.x) / ptr_dist.max(1e-4);
                    let ny = (world.pointer.y - self.pos.y) / ptr_dist.max(1e-4);
                    let next = Point {
                        x: self.pos.x + nx * step,
                        y: self.pos.y + ny * step,
                    };
                    self.pos = clamp_to_areas(next, world.areas, world.footprint);
                    self.attention = AttentionState::Approach { timer };
                }
                controller.lazy_input = true;
                controller.gaze = active_gaze.map(|p| (p.x, p.y));
                controller.pointer_move(self.pos.x, self.pos.y, Some(now_ms));
            }
            AttentionState::Orbit {
                mut timer,
                mut angle,
                dir,
            } => {
                timer -= dt;
                angle += dir * 2.4 * dt;
                let orbit_r = 68.0 * scale;
                let desired = Point {
                    x: world.pointer.x + angle.cos() * orbit_r,
                    y: world.pointer.y + angle.sin() * orbit_r,
                };
                let safe = clamp_to_areas(desired, world.areas, world.footprint);
                let d = dist(self.pos, safe);
                let step = (230.0 * scale * dt).min(d);
                if d > 1e-3 {
                    self.pos.x += (safe.x - self.pos.x) / d * step;
                    self.pos.y += (safe.y - self.pos.y) / d * step;
                }
                active_gaze = Some(world.pointer);
                if timer <= 0.0 {
                    self.finish_attention();
                } else {
                    self.attention = AttentionState::Orbit { timer, angle, dir };
                }
                controller.lazy_input = true;
                controller.gaze = active_gaze.map(|p| (p.x, p.y));
                controller.pointer_move(self.pos.x, self.pos.y, Some(now_ms));
            }
            AttentionState::Play { mut timer, clip: _ } => {
                timer -= dt;
                active_gaze = Some(world.pointer);
                if timer <= 0.0 {
                    self.finish_attention();
                } else {
                    self.attention = AttentionState::Play {
                        timer,
                        clip: ClipId::Idle,
                    };
                }
                controller.lazy_input = true;
                controller.gaze = active_gaze.map(|p| (p.x, p.y));
                controller.pointer_move(self.pos.x, self.pos.y, Some(now_ms));
            }
            AttentionState::Idle => {
                // Autonomous Brain decision cadence (~5 Hz or on stimulus).
                self.decide_accum += dt;
                let event = if let Some(s) = self.pending_stimulus.take() {
                    Some(s)
                } else if self.decide_accum >= BRAIN_DECIDE_PERIOD_S {
                    if hovering_cat && !cfg.pet_click_through {
                        Some(Stimulus::Hover)
                    } else {
                        Some(Stimulus::None)
                    }
                } else {
                    None
                };

                if let Some(ev) = event {
                    self.decide_accum = 0.0;
                    let w_brain = World {
                        center: self.pos,
                        ..world
                    };
                    let prev_clip = self.intent.clip;
                    self.intent = self.brain.decide(w_brain, prefs, ev);

                    // Enforce sleepy=0 safety guard at runtime boundary as well.
                    if cfg.pet_sleepy == 0
                        && matches!(self.intent.clip, ClipId::LieDown | ClipId::Sleep)
                    {
                        self.intent.clip = ClipId::Idle;
                    }

                    if self.tap_hold_s <= 0.0 && self.intent.clip != prev_clip {
                        match self.intent.clip {
                            ClipId::LieDown => controller.nap(),
                            ClipId::Wake
                            | ClipId::Stretch
                            | ClipId::Roll
                            | ClipId::PawLeft
                            | ClipId::PawRight
                            | ClipId::Meow
                            | ClipId::Purr360 => {
                                controller.trigger(self.intent.clip);
                            }
                            _ => {}
                        }
                    }
                }

                // Clamp position inside currently selected monitor areas (e.g. if screen mode changed).
                let safe_pos = clamp_to_areas(self.pos, world.areas, world.footprint);
                if dist(self.pos, safe_pos) > 1.0 {
                    self.pos = safe_pos;
                }

                // Smooth locomotion toward Brain's target (paused while tap animation plays).
                let target = clamp_to_areas(self.intent.target, world.areas, world.footprint);
                let d = dist(self.pos, target);
                let moving = self.tap_hold_s <= 0.0
                    && matches!(self.intent.clip, ClipId::Walk | ClipId::Run);
                if moving && d > 4.0 * scale {
                    let speed = if self.intent.clip == ClipId::Run {
                        300.0 * scale
                    } else {
                        135.0 * scale
                    };
                    let step = (speed * dt).min(d);
                    let nx = (target.x - self.pos.x) / d.max(1e-4);
                    let ny = (target.y - self.pos.y) / d.max(1e-4);
                    self.pos.x += nx * step;
                    self.pos.y += ny * step;
                    self.vel = Point {
                        x: nx * speed,
                        y: ny * speed,
                    };
                } else {
                    self.vel = Point::default();
                }

                // Curious gaze when cursor is within attention neighborhood.
                if cfg.pet_attention && ptr_dist <= ATTENTION_RADIUS_LOGICAL * scale {
                    active_gaze = Some(world.pointer);
                }

                controller.lazy_input = true;
                controller.gaze = active_gaze.map(|p| (p.x, p.y));
                controller.pointer_move(self.pos.x, self.pos.y, Some(now_ms));
            }
        }

        let out = controller.update(dt, Some(now_ms));
        let mut pose = out.pose;
        let calm_motion = Motion {
            stage: Stage::Ground,
            ground: self.pos,
            height: 0.0,
            tilt_rad: 0.0,
            velocity: self.vel,
            vz: 0.0,
            impact: 0.0,
            dizzy: false,
        };

        // Subtle living AG-03 overlays (breathe + tap blink).
        self.ambient_timer += dt;
        pose = Overlay::apply(
            pose,
            Layer {
                gesture: Gesture::Breathe,
                elapsed: self.ambient_timer,
                progress: (self.ambient_timer * 0.35).fract(),
                weight: 0.42,
                motion: calm_motion,
            },
        );
        if self.blink_active {
            self.blink_elapsed += dt;
            let prog = (self.blink_elapsed / 0.18).clamp(0.0, 1.0);
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Blink,
                    elapsed: self.blink_elapsed,
                    progress: prog,
                    weight: 1.0,
                    motion: calm_motion,
                },
            );
            if self.blink_elapsed >= 0.18 {
                self.blink_active = false;
            }
        }

        PetStepOut {
            x: out.x,
            y: out.y,
            pose,
            state: out.state,
            purring: out.state == ClipId::Purr360,
            meow_loud: self.pending_meow.take(),
            pat_both: self.pending_pat.take(),
        }
    }

    fn start_attention_play(
        &mut self,
        pointer: Point,
        controller: &mut CatController,
        now_ms: f64,
    ) {
        // 7 lively attention interactions: PawLeft, PawRight, PawBoth, Meow, Purr360, Roll, Orbit!
        let choice = self.pick_non_repeating(7, self.last_attention_idx);
        self.last_attention_idx = choice;
        if choice == 6 {
            let angle = (self.pos.y - pointer.y).atan2(self.pos.x - pointer.x);
            let dir = if (self.next_rand() & 1) == 0 { 1.0 } else { -1.0 };
            self.attention = AttentionState::Orbit {
                timer: ORBIT_DURATION_S,
                angle,
                dir,
            };
            return;
        }
        let clip = match choice {
            0 => ClipId::PawLeft,
            1 => ClipId::PawRight,
            2 => ClipId::PawBoth,
            3 => ClipId::Meow,
            4 => ClipId::Purr360,
            _ => ClipId::Roll,
        };
        let dur = match clip {
            ClipId::Roll => 1.35,
            ClipId::Purr360 => 2.2,
            _ => clip.duration().max(0.75),
        };
        controller.sync_cursor_silent(self.pos.x, self.pos.y, now_ms);
        controller.trigger(clip);
        match clip {
            ClipId::Meow => self.pending_meow = Some(0.55),
            ClipId::PawLeft | ClipId::PawRight => self.pending_pat = Some(false),
            ClipId::PawBoth => self.pending_pat = Some(true),
            _ => {}
        }
        self.attention = AttentionState::Play { timer: dur, clip };
    }

    fn finish_attention(&mut self) {
        self.attention = AttentionState::Idle;
        self.attention_dwell_s = 0.0;
        self.attention_cooldown_s =
            self.rand_range(ATTENTION_COOLDOWN_LO_S, ATTENTION_COOLDOWN_HI_S);
    }
}

fn clamp_to_areas(p: Point, areas: &[crate::contracts::Area], fp: Point) -> Point {
    if areas.is_empty() {
        return p;
    }
    let fx = fp.x.max(0.0);
    let fy = fp.y.max(0.0);
    let mut best = p;
    let mut best_d = f32::INFINITY;
    for a in areas {
        let lo_x = a.min.x + fx;
        let hi_x = (a.max.x - 1.0 - fx).max(lo_x);
        let lo_y = a.min.y + fy;
        let hi_y = (a.max.y - 1.0 - fy).max(lo_y);
        let cand = Point {
            x: p.x.clamp(lo_x, hi_x),
            y: p.y.clamp(lo_y, hi_y),
        };
        let d = dist(p, cand);
        if d < best_d {
            best_d = d;
            best = cand;
        }
    }
    best
}

/// Checks if a screen-space cursor `(cx, cy)` hits the cat's solid body silhouette in `pixmap`
/// (with a small 3px tolerance), ignoring transparent regions and soft semi-transparent ground shadow.
pub(super) fn hit_test_pixmap(
    pixmap: &Pixmap,
    win_origin: (i32, i32),
    cursor: (f32, f32),
    scale: f32,
) -> bool {
    let lx = (cursor.0 - win_origin.0 as f32).round() as i32;
    let ly = (cursor.1 - win_origin.1 as f32).round() as i32;
    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    if lx < 0 || ly < 0 || lx >= w || ly >= h {
        return false;
    }
    let tol = (3.0 * scale).round().clamp(2.0, 6.0) as i32;
    let data = pixmap.data();
    for dy in (-tol..=tol).step_by(2) {
        let py = ly + dy;
        if py < 0 || py >= h {
            continue;
        }
        for dx in (-tol..=tol).step_by(2) {
            let px = lx + dx;
            if px < 0 || px >= w {
                continue;
            }
            let alpha = data[((py * w + px) * 4 + 3) as usize];
            if alpha >= 165 {
                return true;
            }
        }
    }
    false
}

#[inline]
fn dist(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::Area;
    use crate::render::{CatRenderer, DrawOpts, ANCHOR_X, ANCHOR_Y, CANVAS_H, CANVAS_W};
    use crate::rig::CoatKind;
    use tiny_skia::Transform;

    fn screen() -> [Area; 1] {
        [Area {
            min: Point { x: 0.0, y: 0.0 },
            max: Point { x: 1920.0, y: 1040.0 },
        }]
    }

    fn world<'a>(now: f64, dt: f32, center: Point, pointer: Point, areas: &'a [Area]) -> World<'a> {
        World {
            now,
            dt,
            scale: 1.0,
            center,
            pointer,
            areas,
            footprint: Point { x: 40.0, y: 40.0 },
            rest: Point { x: 1840.0, y: 960.0 },
        }
    }

    #[test]
    fn tap_plays_non_repeating_random_animations() {
        let areas = screen();
        let cfg = AppConfig::default();
        let start = Point { x: 500.0, y: 500.0 };
        let mut rt = PetRuntime::new(start, 42);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        let mut seen = Vec::new();
        for i in 0..10 {
            let t = i as f64 * 2.0;
            rt.handle_input(
                PetInput::Tap(start),
                world(t, 0.016, start, start, &areas),
                &cfg,
                &mut cat,
                t * 1000.0,
            );
            let out = rt.step(
                world(t + 0.016, 0.016, start, start, &areas),
                &cfg,
                &mut cat,
                true,
                0.016,
                (t + 0.016) * 1000.0,
            );
            seen.push(out.state);
        }
        // Consecutive taps must never repeat the same clip, and multiple distinct clips appear.
        for pair in seen.windows(2) {
            assert_ne!(pair[0], pair[1], "consecutive taps should not repeat: {seen:?}");
        }
        let unique: std::collections::HashSet<_> = seen.iter().copied().collect();
        assert!(unique.len() >= 3, "tap pool should vary across animations: {seen:?}");
    }

    #[test]
    fn attention_mechanism_engages_nearby_cursor_and_cools_down() {
        let areas = screen();
        let cfg = AppConfig::default();
        let start = Point { x: 500.0, y: 500.0 };
        let mut rt = PetRuntime::new(start, 99);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        // Hover/wiggle cursor ~180px away from cat for >1s -> triggers Attention Approach -> Play/Orbit.
        let mut engaged = false;
        let mut interacted = false;
        for i in 0..240 {
            let t = i as f64 * (1.0 / 30.0);
            let ptr = Point {
                x: 680.0 + ((i % 6) as f32 - 2.5) * 6.0,
                y: 500.0,
            };
            let _ = rt.step(
                world(t, 1.0 / 30.0, rt.pos, ptr, &areas),
                &cfg,
                &mut cat,
                false,
                1.0 / 30.0,
                t * 1000.0,
            );
            if rt.attention != AttentionState::Idle {
                engaged = true;
            }
            if matches!(rt.attention, AttentionState::Play { .. } | AttentionState::Orbit { .. }) {
                interacted = true;
            }
        }
        assert!(engaged && interacted, "nearby cursor should attract pet to approach and interact");
    }

    #[test]
    fn sleepy_zero_stays_awake_with_cat_controller() {
        let areas = screen();
        let mut cfg = AppConfig::default();
        cfg.pet_sleepy = 0;
        cfg.pet_attention = false;
        let start = Point { x: 600.0, y: 500.0 };
        let mut rt = PetRuntime::new(start, 7);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        for i in 0..600 {
            // 30 seconds of stillness (far longer than CatController's 2.2s default auto-sleep)
            let t = i as f64 * 0.05;
            let out = rt.step(
                world(t, 0.05, rt.pos, Point { x: 50.0, y: 50.0 }, &areas),
                &cfg,
                &mut cat,
                false,
                0.05,
                t * 1000.0,
            );
            assert!(
                !matches!(out.state, ClipId::LieDown | ClipId::Sleep),
                "sleepy=0 pet fell asleep at t={t:.2}s with state {:?}",
                out.state
            );
        }
    }

    #[test]
    fn hit_test_distinguishes_solid_body_from_transparent_background() {
        let mut renderer = CatRenderer::new();
        let w = CANVAS_W.ceil() as u32;
        let h = CANVAS_H.ceil() as u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        renderer.draw(
            &mut pm,
            &Pose::rest(),
            DrawOpts {
                x: ANCHOR_X,
                y: ANCHOR_Y,
                scale: 1.0,
                coat: CoatKind::Black,
                ..DrawOpts::default()
            },
            Transform::identity(),
        );
        assert!(!hit_test_pixmap(&pm, (100, 100), (105.0, 105.0), 1.0));
        assert!(hit_test_pixmap(&pm, (100, 100), (100.0 + ANCHOR_X, 100.0 + ANCHOR_Y - 25.0), 1.0));
    }
}
