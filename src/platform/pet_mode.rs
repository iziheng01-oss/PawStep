//! Desktop Pet runtime coordinator wiring AG-01 (`Brain`), AG-02 (`Body`),
//! and AG-03 (`Overlay`) with `CatController` and direct hit-tested mouse input.

use crate::animation::Overlay;
use crate::clips::ClipId;
use crate::config::AppConfig;
use crate::contracts::{
    Animator, Behavior, Dynamics, Gesture, Input, Intent, Layer, Motion, Point, Stage, Stimulus,
    World,
};
use crate::controller::CatController;
use crate::pet::Brain;
use crate::physics::Body;
use crate::pose::Pose;
use tiny_skia::Pixmap;

const BRAIN_DECIDE_PERIOD_S: f32 = 0.20;
const GRAB_DRAG_DIP: f32 = 5.0;
const PET_HOLD_S: f64 = 0.350;
const PET_BREAK_DIP: f32 = 28.0;
const DOUBLE_CLICK_S: f64 = 0.320;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PetInput {
    LeftDown(Point),
    LeftMove(Point),
    LeftUp(Point),
    Wheel(i32),
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PetStepOut {
    pub x: f32,
    pub y: f32,
    pub pose: Pose,
    pub state: ClipId,
    pub purring: bool,
    pub landed_impact: Option<f32>,
    pub meow_loud: Option<f32>,
    pub capturing: bool,
    pub in_flight: bool,
}

pub(super) struct PetRuntime {
    brain: Brain,
    body: Body,
    decide_accum: f32,
    intent: Intent,
    motion: Motion,
    pos: Point,
    vel: Point,

    pressed: bool,
    press_origin: Point,
    press_time: f64,
    petting: bool,
    grabbing: bool,
    last_click_t: f64,

    hang_elapsed: f32,
    flight_elapsed: f32,
    flight_est_dur: f32,
    land_elapsed: f32,
    land_dur: f32,
    land_impact: f32,
    pet_elapsed: f32,
    blink_elapsed: f32,
    blink_active: bool,
    ambient_timer: f32,

    last_pointer: Point,
    pointer_move_speed: f32,
    pending_stimulus: Option<Stimulus>,
    pending_meow: Option<f32>,
}

impl PetRuntime {
    pub fn new(start: Point, seed: u64) -> Self {
        Self {
            brain: Brain::new(seed),
            body: Body::new(),
            decide_accum: BRAIN_DECIDE_PERIOD_S,
            intent: Intent {
                target: start,
                clip: ClipId::Idle,
                hold_s: 0.0,
                gaze: None,
            },
            motion: Motion {
                stage: Stage::Ground,
                ground: start,
                height: 0.0,
                tilt_rad: 0.0,
                velocity: Point::default(),
                vz: 0.0,
                impact: 0.0,
                dizzy: false,
            },
            pos: start,
            vel: Point::default(),
            pressed: false,
            press_origin: start,
            press_time: -1e9,
            petting: false,
            grabbing: false,
            last_click_t: -1e9,
            hang_elapsed: 0.0,
            flight_elapsed: 0.0,
            flight_est_dur: 0.5,
            land_elapsed: 0.0,
            land_dur: 0.0,
            land_impact: 0.0,
            pet_elapsed: 0.0,
            blink_elapsed: 0.0,
            blink_active: false,
            ambient_timer: 4.0,
            last_pointer: start,
            pointer_move_speed: 0.0,
            pending_stimulus: None,
            pending_meow: None,
        }
    }

    pub fn is_capturing(&self) -> bool {
        self.pressed || self.grabbing || self.petting
    }

    pub fn is_busy_physics(&self) -> bool {
        self.grabbing || self.motion.stage == Stage::Flight || self.motion.stage == Stage::Held
    }

    pub fn sync_position(&mut self, p: Point) {
        self.pos = p;
        self.intent.target = p;
        self.motion.ground = p;
        self.motion.height = 0.0;
    }

    pub fn cancel(&mut self, world: World<'_>, cfg: &AppConfig) {
        self.pressed = false;
        self.petting = false;
        self.grabbing = false;
        self.hang_elapsed = 0.0;
        self.flight_elapsed = 0.0;
        self.land_dur = 0.0;
        self.motion = self.body.step(world, Input::Cancel, cfg.pet_tuning());
        self.pos = self.motion.ground;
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
        dpi_scale: f32,
        now_ms: f64,
    ) {
        let tuning = cfg.pet_tuning();
        match ev {
            PetInput::Cancel => {
                self.cancel(world, cfg);
            }
            PetInput::LeftDown(pt) => {
                if cfg.pet_interact < 2 {
                    return;
                }
                self.pressed = true;
                self.press_origin = pt;
                self.press_time = world.now;
                self.petting = false;
                self.grabbing = false;
                self.pet_elapsed = 0.0;
                self.land_dur = 0.0;
            }
            PetInput::LeftMove(pt) => {
                if !self.pressed {
                    return;
                }
                let drag_dist = dist(pt, self.press_origin);
                let grab_thresh = GRAB_DRAG_DIP * dpi_scale.max(0.75);
                let pet_break = PET_BREAK_DIP * dpi_scale.max(0.75);

                if self.grabbing {
                    let w = World { pointer: pt, ..world };
                    self.motion = self.body.step(w, Input::Move, tuning);
                    self.pos = Point {
                        x: self.motion.ground.x,
                        y: self.motion.ground.y - self.motion.height,
                    };
                } else if self.petting {
                    // Petting allows gentle back-and-forth strokes; large excursion escalates to grab.
                    if drag_dist > pet_break {
                        self.petting = false;
                        self.start_grab(World { pointer: pt, ..world }, cfg);
                    }
                } else if drag_dist >= grab_thresh {
                    self.start_grab(World { pointer: pt, ..world }, cfg);
                }
            }
            PetInput::LeftUp(pt) => {
                if !self.pressed {
                    return;
                }
                self.pressed = false;
                if self.grabbing {
                    self.grabbing = false;
                    let w = World { pointer: pt, ..world };
                    let was_dizzy = self.motion.dizzy;
                    self.motion = self.body.step(w, Input::Release, tuning);
                    self.flight_elapsed = 0.0;
                    // Estimate flight duration cleanly for Righting progress [0..1].
                    let g = 2400.0 * world.scale.max(0.25);
                    let vz = self.motion.vz.max(0.0);
                    let h = self.motion.height.max(1.0);
                    self.flight_est_dur = ((vz + (vz * vz + 2.0 * g * h).sqrt()) / g).clamp(0.18, 2.2);
                    if was_dizzy {
                        self.pending_stimulus = Some(Stimulus::Shaken);
                    }
                } else if self.petting {
                    self.petting = false;
                    self.pending_stimulus = Some(Stimulus::Pet);
                } else {
                    // Quick tap or double-click on cat body.
                    let is_dbl = (world.now - self.last_click_t) <= DOUBLE_CLICK_S;
                    self.last_click_t = world.now;
                    if is_dbl {
                        controller.trigger(ClipId::Roll);
                        self.pending_stimulus = Some(Stimulus::Tap);
                    } else {
                        self.blink_active = true;
                        self.blink_elapsed = 0.0;
                        self.pending_meow = Some(0.25);
                        self.pending_stimulus = Some(Stimulus::Tap);
                        let paw = if pt.x >= self.pos.x {
                            ClipId::PawRight
                        } else {
                            ClipId::PawLeft
                        };
                        controller.sync_cursor_silent(self.pos.x, self.pos.y, now_ms);
                        controller.trigger(paw);
                    }
                }
            }
            PetInput::Wheel(delta) => {
                if cfg.pet_interact < 2 || self.grabbing {
                    return;
                }
                controller.scroll(0.0, -(delta as f32), Some(now_ms));
            }
        }
    }

    fn start_grab(&mut self, world: World<'_>, cfg: &AppConfig) {
        self.grabbing = true;
        self.hang_elapsed = 0.0;
        self.motion = self.body.step(world, Input::Grab, cfg.pet_tuning());
        self.pos = Point {
            x: self.motion.ground.x,
            y: self.motion.ground.y - self.motion.height,
        };
        self.vel = Point::default();
        self.intent = self
            .brain
            .decide(world, cfg.pet_character(), Stimulus::Interrupted);
    }

    #[allow(clippy::too_many_arguments)]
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
        let tuning = cfg.pet_tuning();
        let prefs = cfg.pet_character();

        // Track pointer speed for Working stimulus detection.
        if dt > 1e-4 {
            let spd = dist(world.pointer, self.last_pointer) / dt;
            self.pointer_move_speed = self.pointer_move_speed * 0.75 + spd * 0.25;
        }
        self.last_pointer = world.pointer;

        // Escalate stationary press held >= 350ms into petting.
        if self.pressed && !self.grabbing && !self.petting {
            if (world.now - self.press_time) >= PET_HOLD_S {
                self.petting = true;
                self.pet_elapsed = 0.0;
                self.pending_stimulus = Some(Stimulus::Pet);
            }
        }

        // Advance physics body on every frame.
        let w_body = World {
            center: self.pos,
            ..world
        };
        let mut landed_impact: Option<f32> = None;
        if self.grabbing {
            self.hang_elapsed += dt;
            self.motion = self.body.step(w_body, Input::Tick, tuning);
            self.pos = Point {
                x: self.motion.ground.x,
                y: self.motion.ground.y - self.motion.height,
            };
        } else if self.motion.stage == Stage::Flight || self.motion.stage == Stage::Landed {
            self.flight_elapsed += dt;
            self.motion = self.body.step(w_body, Input::Tick, tuning);
            self.pos = Point {
                x: self.motion.ground.x,
                y: self.motion.ground.y - self.motion.height,
            };
            if self.motion.stage == Stage::Landed {
                let imp = self.motion.impact;
                landed_impact = Some(imp);
                self.land_impact = imp;
                self.land_elapsed = 0.0;
                self.land_dur = if imp >= 0.80 {
                    1.15
                } else if imp >= 0.55 {
                    0.78
                } else {
                    0.42
                };
                let stim = if imp < 0.25 {
                    Stimulus::Placed
                } else {
                    Stimulus::Tossed
                };
                self.pending_stimulus = Some(stim);
                controller.sync_cursor_silent(self.pos.x, self.pos.y, now_ms);
            }
        } else {
            self.motion = self.body.step(w_body, Input::Tick, tuning);
        }

        // Autonomous Brain decision (paused during Held/Flight).
        if !self.is_busy_physics() {
            self.decide_accum += dt;
            let event = if let Some(s) = self.pending_stimulus.take() {
                Some(s)
            } else if self.decide_accum >= BRAIN_DECIDE_PERIOD_S {
                if self.petting {
                    Some(Stimulus::Pet)
                } else if hovering_cat && cfg.pet_interact > 0 {
                    Some(Stimulus::Hover)
                } else if self.pointer_move_speed > 180.0 * scale {
                    Some(Stimulus::Working)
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
                if self.intent.clip != prev_clip {
                    match self.intent.clip {
                        ClipId::LieDown => controller.nap(),
                        ClipId::Wake
                        | ClipId::Stretch
                        | ClipId::Roll
                        | ClipId::PawLeft
                        | ClipId::PawRight
                        | ClipId::Meow
                        | ClipId::Purr360
                        | ClipId::SpinFall => {
                            controller.trigger(self.intent.clip);
                        }
                        _ => {}
                    }
                }
            }

            // Smooth locomotion steering toward Brain's target.
            let target = self.intent.target;
            let d = dist(self.pos, target);
            let moving = matches!(self.intent.clip, ClipId::Walk | ClipId::Run);
            if moving && d > 4.0 * scale && !self.petting {
                let speed = if self.intent.clip == ClipId::Run {
                    310.0 * scale
                } else {
                    135.0 * scale
                };
                let step = (speed * dt).min(d);
                let nx = (target.x - self.pos.x) / d.max(1e-4);
                let ny = (target.y - self.pos.y) / d.max(1e-4);
                self.pos.x += nx * step;
                self.pos.y += ny * step;
                self.vel = Point { x: nx * speed, y: ny * speed };
            } else {
                self.vel = Point::default();
            }

            controller.lazy_input = true;
            controller.rest_schedule = None;
            controller.gaze = self.intent.gaze.map(|p| (p.x, p.y));
            controller.pointer_move(self.pos.x, self.pos.y, Some(now_ms));
        } else {
            // While held or airborne, anchor controller cleanly at body display position.
            controller.sync_cursor_silent(self.pos.x, self.pos.y, now_ms);
        }

        let out = controller.update(dt, Some(now_ms));
        let mut pose = out.pose;

        // Apply AG-03 procedural Pose overlays on top of base controller pose.
        if self.grabbing {
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Hang,
                    elapsed: self.hang_elapsed,
                    progress: (self.hang_elapsed / 10.0).clamp(0.0, 1.0),
                    weight: 1.0,
                    motion: self.motion,
                },
            );
        } else if self.motion.stage == Stage::Flight {
            let prog = (self.flight_elapsed / self.flight_est_dur.max(0.18)).clamp(0.0, 1.0);
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Right,
                    elapsed: self.flight_elapsed,
                    progress: prog,
                    weight: 1.0,
                    motion: self.motion,
                },
            );
        } else if self.land_dur > 0.0 {
            self.land_elapsed += dt;
            let prog = (self.land_elapsed / self.land_dur).clamp(0.0, 1.0);
            let m = Motion {
                stage: Stage::Landed,
                impact: self.land_impact,
                ..self.motion
            };
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Land,
                    elapsed: self.land_elapsed,
                    progress: prog,
                    weight: 1.0,
                    motion: m,
                },
            );
            if self.land_elapsed >= self.land_dur {
                self.land_dur = 0.0;
            }
        } else if self.petting {
            self.pet_elapsed += dt;
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Pet,
                    elapsed: self.pet_elapsed,
                    progress: (self.pet_elapsed / 1.0).clamp(0.0, 1.0),
                    weight: (self.pet_elapsed / 0.18).clamp(0.0, 1.0),
                    motion: self.motion,
                },
            );
        } else {
            // Subtle living overlays (breathe / blink / dream).
            self.ambient_timer += dt;
            pose = Overlay::apply(
                pose,
                Layer {
                    gesture: Gesture::Breathe,
                    elapsed: self.ambient_timer,
                    progress: (self.ambient_timer * 0.35).fract(),
                    weight: 0.45,
                    motion: self.motion,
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
                        motion: self.motion,
                    },
                );
                if self.blink_elapsed >= 0.18 {
                    self.blink_active = false;
                }
            }
        }

        let (draw_x, draw_y) = if self.is_busy_physics() {
            (self.pos.x, self.pos.y)
        } else {
            (out.x, out.y)
        };

        PetStepOut {
            x: draw_x,
            y: draw_y,
            pose,
            state: out.state,
            purring: self.petting || out.state == ClipId::Purr360,
            landed_impact,
            meow_loud: self.pending_meow.take(),
            capturing: self.is_capturing(),
            in_flight: self.motion.stage == Stage::Flight,
        }
    }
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
    // Solid body pixels have high alpha (> 165); soft ground shadow is much lower alpha.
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
    fn hold_pets_drag_grabs_and_release_lands_once() {
        let areas = screen();
        let cfg = AppConfig::default();
        let start = Point { x: 500.0, y: 500.0 };
        let mut rt = PetRuntime::new(start, 77);
        let mut cat = CatController::new(start.x, start.y, 1.0);
        cat.set_bounds_rect(0.0, 0.0, 1920.0, 1040.0);

        // 1. Press and hold 400ms stationary -> enters petting with purring.
        rt.handle_input(
            PetInput::LeftDown(start),
            world(0.0, 0.016, start, start, &areas),
            &cfg,
            &mut cat,
            1.0,
            0.0,
        );
        let pet_out = rt.step(world(0.40, 0.016, start, start, &areas), &cfg, &mut cat, true, 0.016, 400.0);
        assert!(pet_out.purring, "holding stationary >= 350ms should enter petting");

        // 2. Large drag escalates cleanly from petting -> grab, then swipe & release -> flight -> single land.
        for k in 1..=6 {
            let p = Point { x: start.x + k as f32 * 22.0, y: start.y - k as f32 * 6.0 };
            let t = 0.40 + k as f64 * 0.016;
            rt.handle_input(
                PetInput::LeftMove(p),
                world(t, 0.016, start, p, &areas),
                &cfg,
                &mut cat,
                1.0,
                t * 1000.0,
            );
        }
        let rel_p = Point { x: start.x + 132.0, y: start.y - 36.0 };
        rt.handle_input(
            PetInput::LeftUp(rel_p),
            world(0.512, 0.016, start, rel_p, &areas),
            &cfg,
            &mut cat,
            1.0,
            512.0,
        );

        let mut landings = 0usize;
        let mut saw_flight = false;
        for i in 1..=180 {
            let t = 0.512 + i as f64 * (1.0 / 60.0);
            let out = rt.step(world(t, 1.0 / 60.0, start, rel_p, &areas), &cfg, &mut cat, false, 1.0 / 60.0, t * 1000.0);
            saw_flight |= out.in_flight;
            if out.landed_impact.is_some() {
                landings += 1;
            }
        }
        assert!(saw_flight, "toss should enter flight");
        assert_eq!(landings, 1, "toss should emit landing impact exactly once");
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
        // Corner is transparent -> pass-through.
        assert!(!hit_test_pixmap(&pm, (100, 100), (105.0, 105.0), 1.0));
        // Torso near anchor -> solid hit.
        assert!(hit_test_pixmap(&pm, (100, 100), (100.0 + ANCHOR_X, 100.0 + ANCHOR_Y - 25.0), 1.0));
    }
}
