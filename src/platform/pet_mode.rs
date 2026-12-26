//! Lean Desktop Pet runtime coordinator:
//! - Autonomous roaming, running, random demo animations & natural napping via `PetBrain`
//! - Left-click tap: non-repeating random pick from `[Meow, Loading, Purr360]`
//! - Left-button press & drag: pure direct displacement (zero hang/sway/toss/land bloat)

use crate::clips::ClipId;
use crate::config::AppConfig;
use crate::controller::CatController;
use crate::pet::{clamp_point_to_areas, Area, Intent, PetBrain, Point};
use crate::pose::Pose;
use tiny_skia::Pixmap;

const DRAG_THRESH_DIP: f32 = 5.0;
const TAP_CLIPS: [ClipId; 3] = [ClipId::Meow, ClipId::Loading, ClipId::Purr360];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PetInput {
    LeftDown(Point),
    LeftMove(Point),
    LeftUp(Point),
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PetStepOut {
    pub x: f32,
    pub y: f32,
    pub pose: Pose,
    pub state: ClipId,
    pub purring: bool,
    pub meow_loud: Option<f32>,
    pub dragging: bool,
}

pub(super) struct PetRuntime {
    brain: PetBrain,
    rng: u64,
    intent: Intent,
    pos: Point,
    leash: Point,

    pressed: bool,
    dragging: bool,
    press_ptr: Point,
    press_cat: Point,

    last_tap_idx: usize,
    tap_hold_s: f32,
    pending_meow: Option<f32>,
}

impl PetRuntime {
    pub fn new(start: Point, seed: u64) -> Self {
        Self {
            brain: PetBrain::new(seed),
            rng: seed ^ 0x517C_C1B7_2722_0A95 | 1,
            intent: Intent {
                target: start,
                clip: ClipId::Idle,
            },
            pos: start,
            leash: start,
            pressed: false,
            dragging: false,
            press_ptr: start,
            press_cat: start,
            last_tap_idx: usize::MAX,
            tap_hold_s: 0.0,
            pending_meow: None,
        }
    }

    pub fn is_capturing(&self) -> bool {
        self.pressed || self.dragging
    }

    pub fn sync_position(&mut self, p: Point) {
        self.pos = p;
        self.leash = p;
        self.intent.target = p;
        self.pressed = false;
        self.dragging = false;
        self.tap_hold_s = 0.0;
        self.brain.interrupt(p);
    }

    pub fn cancel(&mut self) {
        self.pressed = false;
        self.dragging = false;
        self.tap_hold_s = 0.0;
        self.brain.interrupt(self.pos);
    }

    fn next_tap_clip(&mut self) -> ClipId {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let mut idx = ((z ^ (z >> 31)) as usize) % TAP_CLIPS.len();
        if idx == self.last_tap_idx {
            idx = (idx + 1) % TAP_CLIPS.len();
        }
        self.last_tap_idx = idx;
        TAP_CLIPS[idx]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_input(
        &mut self,
        ev: PetInput,
        areas: &[Area],
        footprint: Point,
        dpi_scale: f32,
        cfg: &AppConfig,
        controller: &mut CatController,
        now_ms: f64,
    ) {
        match ev {
            PetInput::Cancel => {
                self.cancel();
            }
            PetInput::LeftDown(pt) => {
                if cfg.pet_click_through {
                    return;
                }
                self.pressed = true;
                self.dragging = false;
                self.press_ptr = pt;
                self.press_cat = self.pos;
            }
            PetInput::LeftMove(pt) => {
                if !self.pressed {
                    return;
                }
                let moved = dist(pt, self.press_ptr);
                if !self.dragging && moved >= DRAG_THRESH_DIP * dpi_scale.max(0.75) {
                    self.dragging = true;
                    self.tap_hold_s = 0.0;
                    self.brain.interrupt(self.pos);
                    controller.reset_for_trip();
                    controller.clear_modal_frozen_action(ClipId::Idle);
                    controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
                }
                if self.dragging {
                    // Pure direct move: follow cursor delta cleanly with zero extra animation!
                    let raw = Point {
                        x: self.press_cat.x + (pt.x - self.press_ptr.x),
                        y: self.press_cat.y + (pt.y - self.press_ptr.y),
                    };
                    self.pos = clamp_point_to_areas(raw, areas, footprint);
                    controller.teleport(self.pos.x, self.pos.y, now_ms);
                }
            }
            PetInput::LeftUp(_pt) => {
                if !self.pressed {
                    return;
                }
                let was_dragging = self.dragging;
                self.pressed = false;
                self.dragging = false;
                if was_dragging {
                    // Stop cleanly right where the user placed the cat.
                    self.brain.interrupt(self.pos);
                    self.intent.target = self.pos;
                    controller.teleport(self.pos.x, self.pos.y, now_ms);
                    let (ax, ay) = controller.aim();
                    self.leash = Point { x: ax, y: ay };
                } else {
                    // Click tap: wake if sleeping, else random [Meow, Loading, Purr360].
                    if self.brain.wake_if_sleeping(self.pos) {
                        controller.reset_for_trip();
                        controller.clear_modal_frozen_action(ClipId::Wake);
                        controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
                        controller.trigger(ClipId::Wake);
                        self.tap_hold_s = ClipId::Wake.duration();
                    } else {
                        let clip = self.next_tap_clip();
                        self.tap_hold_s = match clip {
                            ClipId::Loading => 2.6,
                            ClipId::Purr360 => 2.4,
                            _ => clip.duration().max(0.95),
                        };
                        controller.reset_for_trip();
                        controller.clear_modal_frozen_action(clip);
                        controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
                        controller.trigger(clip);
                        if clip == ClipId::Meow {
                            self.pending_meow = Some(0.65);
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        areas: &[Area],
        footprint: Point,
        scale: f32,
        cfg: &AppConfig,
        controller: &mut CatController,
        dt: f32,
        now_ms: f64,
    ) -> PetStepOut {
        let scale = scale.max(0.25);

        if self.dragging {
            controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
            controller.teleport(self.pos.x, self.pos.y, now_ms);
            let out = controller.update(dt, Some(now_ms));
            return PetStepOut {
                x: self.pos.x,
                y: self.pos.y,
                pose: out.pose,
                state: out.state,
                purring: false,
                meow_loud: None,
                dragging: true,
            };
        }

        self.tap_hold_s = (self.tap_hold_s - dt).max(0.0);

        let prev_clip = self.intent.clip;
        self.intent = self
            .brain
            .step(self.pos, areas, footprint, scale, dt, cfg.pet_nap);

        let brain_sleeping = matches!(self.intent.clip, ClipId::LieDown | ClipId::Sleep);
        if !brain_sleeping {
            controller.rest_schedule = Some([1.0e9, 1.0e9, 1.0e9]);
        }

        if self.tap_hold_s <= 0.0 && self.intent.clip != prev_clip {
            match self.intent.clip {
                ClipId::LieDown => controller.nap(),
                ClipId::Wake
                | ClipId::Stretch
                | ClipId::Roll
                | ClipId::Purr360
                | ClipId::Meow
                | ClipId::PawLeft
                | ClipId::PawRight
                | ClipId::PawBoth
                | ClipId::Sit => {
                    controller.trigger(self.intent.clip);
                }
                _ => {}
            }
        }

        let safe_pos = clamp_point_to_areas(self.pos, areas, footprint);
        if dist(self.pos, safe_pos) > 1.0 {
            self.pos = safe_pos;
            controller.teleport(self.pos.x, self.pos.y, now_ms);
            let (ax, ay) = controller.aim();
            self.leash = Point { x: ax, y: ay };
        }

        let target = clamp_point_to_areas(self.intent.target, areas, footprint);
        let moving =
            self.tap_hold_s <= 0.0 && matches!(self.intent.clip, ClipId::Walk | ClipId::Run);

        controller.lazy_input = true;
        controller.gaze = None;

        if moving {
            let d = dist(self.leash, target);
            if d > 4.0 * scale {
                let speed = if self.intent.clip == ClipId::Run {
                    300.0 * scale
                } else {
                    145.0 * scale
                };
                let step = (speed * dt).min(d);
                self.leash.x += (target.x - self.leash.x) / d.max(1e-4) * step;
                self.leash.y += (target.y - self.leash.y) / d.max(1e-4) * step;
            }
            controller.pointer_move(self.leash.x, self.leash.y, Some(now_ms));
        } else {
            let (ax, ay) = controller.aim();
            self.leash = Point { x: ax, y: ay };
        }

        let out = controller.update(dt, Some(now_ms));
        self.pos = Point { x: out.x, y: out.y };
        PetStepOut {
            x: out.x,
            y: out.y,
            pose: out.pose,
            state: out.state,
            purring: out.state == ClipId::Purr360,
            meow_loud: self.pending_meow.take(),
            dragging: false,
        }
    }
}

/// Checks if a screen-space cursor `(cx, cy)` hits the cat's solid body silhouette in `pixmap`.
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
    use crate::render::{CatRenderer, DrawOpts, ANCHOR_X, ANCHOR_Y, CANVAS_H, CANVAS_W};
    use crate::rig::CoatKind;
    use tiny_skia::Transform;

    fn screen() -> [Area; 1] {
        [Area {
            min: Point { x: 0.0, y: 0.0 },
            max: Point { x: 1920.0, y: 1040.0 },
        }]
    }

    #[test]
    fn tap_only_plays_meow_loading_or_purr360_non_repeating() {
        let areas = screen();
        let fp = Point { x: 40.0, y: 40.0 };
        let cfg = AppConfig::default();
        let start = Point { x: 500.0, y: 500.0 };
        let mut rt = PetRuntime::new(start, 42);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        let mut seen = Vec::new();
        for i in 0..9 {
            let ms = i as f64 * 3000.0;
            rt.handle_input(PetInput::LeftDown(start), &areas, fp, 1.0, &cfg, &mut cat, ms);
            rt.handle_input(PetInput::LeftUp(start), &areas, fp, 1.0, &cfg, &mut cat, ms + 40.0);
            let out = rt.step(&areas, fp, 1.0, &cfg, &mut cat, 0.016, ms + 56.0);
            assert!(
                matches!(out.state, ClipId::Meow | ClipId::Loading | ClipId::Purr360),
                "tap must only play Meow/Loading/Purr360, got {:?}",
                out.state
            );
            seen.push(out.state);
        }
        for pair in seen.windows(2) {
            assert_ne!(pair[0], pair[1], "consecutive taps should not repeat");
        }
    }

    #[test]
    fn left_drag_is_pure_direct_move_without_extra_animation() {
        let areas = screen();
        let fp = Point { x: 40.0, y: 40.0 };
        let cfg = AppConfig::default();
        let start = Point { x: 400.0, y: 400.0 };
        let mut rt = PetRuntime::new(start, 11);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        rt.handle_input(PetInput::LeftDown(start), &areas, fp, 1.0, &cfg, &mut cat, 0.0);
        let dest = Point { x: 750.0, y: 620.0 };
        rt.handle_input(PetInput::LeftMove(dest), &areas, fp, 1.0, &cfg, &mut cat, 16.0);
        let mid = rt.step(&areas, fp, 1.0, &cfg, &mut cat, 0.016, 32.0);
        assert!(mid.dragging);
        assert!((mid.x - dest.x).abs() < 1.0 && (mid.y - dest.y).abs() < 1.0);
        assert_eq!(mid.state, ClipId::Idle, "drag must be pure displacement with no extra animation");

        rt.handle_input(PetInput::LeftUp(dest), &areas, fp, 1.0, &cfg, &mut cat, 48.0);
        let after = rt.step(&areas, fp, 1.0, &cfg, &mut cat, 0.016, 64.0);
        assert!(!after.dragging);
        assert!((after.x - dest.x).abs() < 1.0 && (after.y - dest.y).abs() < 1.0);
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
