use std::f32::consts::{PI, TAU};

use crate::config::CursorMode;
use crate::rig::{
    build_tail_targets, lerp, lerp_angle, EyeStyle, FootTarget, ResolvedSkeleton, RigPose,
    TailPhysics, TailShape, Vec3,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatAnim {
    Idle,
    Walk,
    Run,
    Sit,
    LieDown,
    Sleep,
    WakeUp,
    Stretch,
    LeftPaw,
    RightPaw,
    BothPaws,
    Drag,
    Roll,
    Loading,
    Meow,
    Purr,
    Dizzy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    Meow,
    Purr,
    Dizzy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RippleKind {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy)]
pub struct ClickRipple {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub duration: f32,
    pub kind: RippleKind,
}

pub struct CatState {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    prev_cursor_x: f32,
    prev_cursor_y: f32,

    /// Continuous smooth 3D body yaw (0 = right, PI/2 = down/front, PI = left, -PI/2 = up/back).
    pub yaw: f32,
    angular_vel: f32,
    pub head_look_yaw: f32,
    pub head_look_pitch: f32,

    pub anim: CatAnim,
    pub anim_time: f32,
    pub state_duration: f32,
    pub total_time: f32,

    pub idle_time: f32,
    pub walk_cycle: f32,

    /// Continuous smooth sagittal somersault Roll state (ZERO twitching on repeated scroll ticks!).
    pub roll_angle: f32,
    roll_vel: f32,
    roll_hold: f32,
    pub roll_dir: f32,

    pub left_button_down: bool,
    drag_distance: f32,

    pub blink_amount: f32,
    next_blink: f32,
    blink_timer: f32,

    last_dx_sign: i8,
    shake_reversals: u32,
    shake_energy: f32,
    shake_decay_timer: f32,
    shake_cooldown: f32,

    pub current_pose: RigPose,
    pub tail_physics: TailPhysics,

    pub ripples: Vec<ClickRipple>,
    pub pending_sound: Option<SoundEvent>,

    pub swat_dx: f32,
    pub swat_dy: f32,
}

impl CatState {
    pub fn new(start_x: f32, start_y: f32) -> Self {
        let initial_pose = sample_pose(CatAnim::Idle, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut tail_physics = TailPhysics::new();
        tail_physics.snap_to(&initial_pose.tail_targets);
        Self {
            x: start_x + 16.0,
            y: start_y + 12.0,
            vx: 0.0,
            vy: 0.0,
            cursor_x: start_x,
            cursor_y: start_y,
            prev_cursor_x: start_x,
            prev_cursor_y: start_y,
            yaw: PI * 0.72,
            angular_vel: 0.0,
            head_look_yaw: 0.0,
            head_look_pitch: 0.0,
            anim: CatAnim::Idle,
            anim_time: 0.0,
            state_duration: 0.0,
            total_time: 0.0,
            idle_time: 0.0,
            walk_cycle: 0.0,
            roll_angle: 0.0,
            roll_vel: 0.0,
            roll_hold: 0.0,
            roll_dir: 1.0,
            left_button_down: false,
            drag_distance: 0.0,
            blink_amount: 0.0,
            next_blink: 3.1,
            blink_timer: 0.0,
            last_dx_sign: 0,
            shake_reversals: 0,
            shake_energy: 0.0,
            shake_decay_timer: 0.0,
            shake_cooldown: 0.0,
            current_pose: initial_pose,
            tail_physics,
            ripples: Vec::with_capacity(8),
            pending_sound: None,
            swat_dx: 0.0,
            swat_dy: 0.0,
        }
    }

    pub fn resolved_skeleton(&self) -> ResolvedSkeleton {
        ResolvedSkeleton::from_pose(&self.current_pose, &self.tail_physics.pos)
    }

    /// Snap pose immediately (used by static contact-sheet previews & unit tests).
    pub fn snap_pose_for_preview(&mut self) {
        let target = sample_pose(
            self.anim,
            self.anim_time,
            self.state_duration,
            self.total_time,
            self.walk_cycle,
            self.roll_angle,
            self.head_look_yaw,
            self.head_look_pitch,
            self.blink_amount,
        );
        self.current_pose = target;
        self.tail_physics.snap_to(&target.tail_targets);
    }

    pub fn on_left_down(&mut self, scale: f32) {
        self.left_button_down = true;
        self.drag_distance = 0.0;
        self.idle_time = 0.0;
        self.trigger_paw(CatAnim::LeftPaw, RippleKind::Left, 0.42, scale);
    }

    pub fn on_left_up(&mut self) {
        self.left_button_down = false;
        self.drag_distance = 0.0;
        if self.anim == CatAnim::Drag {
            self.set_anim(CatAnim::Idle, 0.0);
        }
    }

    pub fn on_right_down(&mut self, scale: f32) {
        self.idle_time = 0.0;
        self.trigger_paw(CatAnim::RightPaw, RippleKind::Right, 0.42, scale);
    }

    pub fn on_middle_down(&mut self, scale: f32) {
        self.idle_time = 0.0;
        self.trigger_paw(CatAnim::BothPaws, RippleKind::Middle, 0.46, scale);
    }

    /// Smooth continuous scroll handler: NEVER resets angle/animation on repeated wheel notches!
    /// Adds angular momentum and smoothly keeps rolling until scrolling stops and cat lands upright.
    pub fn on_wheel(&mut self, delta: i16) {
        self.idle_time = 0.0;
        if matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow) {
            return;
        }
        // Scroll down (delta < 0) rolls forward (+1); scroll up rolls backward (-1)
        let dir = if delta <= 0 { 1.0 } else { -1.0 };
        self.roll_dir = dir;
        self.roll_hold = 0.24;

        // Smoothly drive angular velocity (~1.45 - 1.75 revolutions/sec max; readable & smooth!)
        let target_vel = dir * 9.8;
        if self.anim != CatAnim::Roll {
            self.anim = CatAnim::Roll;
            self.anim_time = 0.0;
            self.state_duration = 0.0; // managed continuously by roll_angle/roll_hold
            self.roll_angle = 0.0;
            self.roll_vel = target_vel;
        } else {
            // Already rolling: smoothly steer/boost velocity without ANY reset or flicker!
            self.roll_vel = lerp(self.roll_vel, target_vel, 0.65).clamp(-11.2, 11.2);
        }
    }

    pub fn trigger_meow(&mut self) {
        self.idle_time = 0.0;
        self.set_anim(CatAnim::Meow, 1.15);
        self.pending_sound = Some(SoundEvent::Meow);
    }

    pub fn trigger_dizzy(&mut self) {
        self.idle_time = 0.0;
        self.set_anim(CatAnim::Dizzy, 1.70);
        self.pending_sound = Some(SoundEvent::Dizzy);
    }

    pub fn trigger_sleep(&mut self) {
        self.idle_time = 10.0;
        self.set_anim(CatAnim::Sleep, 0.0);
    }

    pub fn trigger_stretch(&mut self) {
        self.idle_time = 0.0;
        self.set_anim(CatAnim::Stretch, 0.78);
    }

    fn trigger_paw(&mut self, anim: CatAnim, kind: RippleKind, duration: f32, scale: f32) {
        let dx = self.cursor_x - self.x;
        let dy = self.cursor_y - self.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 2.0 {
            let max_reach = 10.0 * scale;
            let reach = dist.min(max_reach);
            self.swat_dx = (dx / dist) * reach;
            self.swat_dy = (dy / dist) * reach;
        } else {
            self.swat_dx = 0.0;
            self.swat_dy = 0.0;
        }

        if self.ripples.len() >= 8 {
            self.ripples.remove(0);
        }
        self.ripples.push(ClickRipple {
            x: self.cursor_x,
            y: self.cursor_y,
            age: 0.0,
            duration: 0.36,
            kind,
        });

        if self.anim != CatAnim::Dizzy {
            self.roll_angle = 0.0;
            self.roll_vel = 0.0;
            self.roll_hold = 0.0;
            self.set_anim(anim, duration);
        }
    }

    pub fn set_anim(&mut self, anim: CatAnim, duration: f32) {
        if self.anim == anim && duration == 0.0 {
            return;
        }
        self.anim = anim;
        self.anim_time = 0.0;
        self.state_duration = duration;
    }

    /// Advance spring physics, bounded feline gait cadence, continuous somersault Roll, and tail physics.
    pub fn update(
        &mut self,
        dt: f32,
        cursor_x: f32,
        cursor_y: f32,
        system_busy: bool,
        cursor_mode: CursorMode,
        scale: f32,
    ) {
        let dt = dt.clamp(0.001, 0.04);
        self.total_time += dt;
        self.anim_time += dt;
        self.pending_sound = None;

        self.cursor_x = cursor_x;
        self.cursor_y = cursor_y;

        let cdx = cursor_x - self.prev_cursor_x;
        let cdy = cursor_y - self.prev_cursor_y;
        let cursor_step = (cdx * cdx + cdy * cdy).sqrt();
        let cursor_speed = cursor_step / dt;
        self.prev_cursor_x = cursor_x;
        self.prev_cursor_y = cursor_y;

        // Ripples
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.duration);

        // Natural blinking
        self.blink_timer += dt;
        if self.blink_timer >= self.next_blink {
            let phase = self.blink_timer - self.next_blink;
            if phase < 0.14 {
                self.blink_amount = (phase / 0.14 * PI).sin();
            } else {
                self.blink_amount = 0.0;
                self.blink_timer = 0.0;
                let frac = (self.total_time * 1.73).sin().abs();
                self.next_blink = 2.7 + frac * 2.8;
            }
        } else {
            self.blink_amount = 0.0;
        }

        // Shake detection (gentle wiggle -> Purr; hard shake -> Dizzy)
        if self.shake_cooldown > 0.0 {
            self.shake_cooldown = (self.shake_cooldown - dt).max(0.0);
        }
        self.detect_shake(dt, cdx, cursor_speed, scale);

        // Drag detection
        if self.left_button_down {
            self.drag_distance += cursor_step;
            if self.drag_distance > 14.0 * scale
                && !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow | CatAnim::Drag)
            {
                self.set_anim(CatAnim::Drag, 0.0);
            }
        }

        // Natural standoff radius right beside cursor hotspot
        let standoff = match cursor_mode {
            CursorMode::HideCursor => 8.0 * scale,
            CursorMode::ReplaceDot => 15.0 * scale,
            CursorMode::Follow => 26.0 * scale,
        };
        let to_cur_x = cursor_x - self.x;
        let to_cur_y = cursor_y - self.y;
        let cur_dist = (to_cur_x * to_cur_x + to_cur_y * to_cur_y).sqrt();

        let (target_x, target_y) = if cur_dist > standoff {
            let ux = to_cur_x / cur_dist;
            let uy = to_cur_y / cur_dist;
            (cursor_x - ux * standoff, cursor_y - uy * standoff)
        } else {
            (self.x, self.y)
        };

        let to_tx = target_x - self.x;
        let to_ty = target_y - self.y;
        let dist = (to_tx * to_tx + to_ty * to_ty).sqrt();

        if cursor_step > 1.2 {
            self.idle_time = 0.0;
        } else {
            self.idle_time += dt;
        }

        // Continuous somersault Roll update: finishes cleanly at an upright 2*PI multiple!
        if self.anim == CatAnim::Roll {
            if self.roll_hold > 0.0 {
                self.roll_hold = (self.roll_hold - dt).max(0.0);
                self.roll_angle += self.roll_vel * dt;
            } else {
                // Smoothly finish the current somersault revolution and land upright on paws!
                let dir = if self.roll_vel >= 0.0 { 1.0 } else { -1.0 };
                let min_finish_vel: f32 = dir * 7.2;
                let step_vel = if self.roll_vel.abs() < min_finish_vel.abs() {
                    min_finish_vel
                } else {
                    self.roll_vel
                };
                let prev = self.roll_angle;
                let next = prev + step_vel * dt;

                // Check if we crossed (or reached) an upright 2*PI boundary
                let prev_turns = (prev / TAU).floor();
                let next_turns = (next / TAU).floor();
                let crossed = if dir > 0.0 {
                    next_turns > prev_turns && next.abs() >= PI
                } else {
                    next_turns < prev_turns && next.abs() >= PI
                };
                if crossed {
                    self.roll_angle = 0.0;
                    self.roll_vel = 0.0;
                    self.set_anim(CatAnim::Idle, 0.0);
                } else {
                    self.roll_angle = next;
                }
            }
        }

        // Finish standard timed animations
        let is_timed = matches!(
            self.anim,
            CatAnim::LeftPaw
                | CatAnim::RightPaw
                | CatAnim::BothPaws
                | CatAnim::Meow
                | CatAnim::Purr
                | CatAnim::Dizzy
                | CatAnim::WakeUp
                | CatAnim::Stretch
                | CatAnim::LieDown
        );
        if is_timed && self.state_duration > 0.0 && self.anim_time >= self.state_duration {
            match self.anim {
                CatAnim::LieDown => self.set_anim(CatAnim::Sleep, 0.0),
                _ => {
                    if self.left_button_down && self.drag_distance > 14.0 * scale {
                        self.set_anim(CatAnim::Drag, 0.0);
                    } else {
                        self.set_anim(CatAnim::Idle, 0.0);
                    }
                }
            }
        }

        // Wake up smoothly if sleeping and cursor moves away
        if matches!(self.anim, CatAnim::Sleep | CatAnim::LieDown) && cur_dist > (standoff + 28.0 * scale) {
            self.set_anim(CatAnim::WakeUp, 0.42);
        }

        // System loading cursor state
        if system_busy
            && !matches!(
                self.anim,
                CatAnim::Dizzy
                    | CatAnim::Meow
                    | CatAnim::Roll
                    | CatAnim::LeftPaw
                    | CatAnim::RightPaw
                    | CatAnim::BothPaws
            )
        {
            if self.anim != CatAnim::Loading {
                self.set_anim(CatAnim::Loading, 0.0);
            }
        } else if !system_busy && self.anim == CatAnim::Loading {
            self.set_anim(CatAnim::Idle, 0.0);
        }

        // =====================================================================
        // Critically-damped smooth pursuit physics (natural feline sprint cap!)
        // =====================================================================
        let can_chase = !matches!(
            self.anim,
            CatAnim::Dizzy
                | CatAnim::Sleep
                | CatAnim::LieDown
                | CatAnim::WakeUp
                | CatAnim::Stretch
                | CatAnim::Purr
                | CatAnim::Roll
        );

        let prev_vx = self.vx;
        let prev_vy = self.vy;
        let prev_yaw = self.yaw;

        if can_chase && dist > 0.35 {
            let stiffness: f32 = match cursor_mode {
                CursorMode::HideCursor => 64.0,
                CursorMode::ReplaceDot => 52.0,
                CursorMode::Follow => 38.0,
            };
            let damping = 2.0 * stiffness.sqrt() * 1.06; // smoothly overdamped -> zero bounce/jitter
            let ax = to_tx * stiffness - self.vx * damping;
            let ay = to_ty * stiffness - self.vy * damping;
            self.vx += ax * dt;
            self.vy += ay * dt;

            // Natural feline sprint speed cap so cat feels nimble & alive without hyper-warping
            let max_speed = match cursor_mode {
                CursorMode::HideCursor => 780.0 * scale,
                CursorMode::ReplaceDot => 680.0 * scale,
                CursorMode::Follow => 580.0 * scale,
            };
            let spd = (self.vx * self.vx + self.vy * self.vy).sqrt();
            if spd > max_speed {
                let k = max_speed / spd;
                self.vx *= k;
                self.vy *= k;
            }
            self.x += self.vx * dt;
            self.y += self.vy * dt;
        } else {
            let damp = (-16.0 * dt).exp();
            self.vx *= damp;
            self.vy *= damp;
            if self.vx * self.vx + self.vy * self.vy < 1.0 {
                self.vx = 0.0;
                self.vy = 0.0;
            }
            self.x += self.vx * dt;
            self.y += self.vy * dt;
        }

        let speed = (self.vx * self.vx + self.vy * self.vy).sqrt();

        // Smooth continuous 3D yaw (never snaps horizontally!)
        if speed > 18.0 * scale {
            let move_yaw = self.vy.atan2(self.vx);
            let turn_alpha = 1.0 - (-10.5 * dt).exp();
            self.yaw = lerp_angle(self.yaw, move_yaw, turn_alpha);
        } else if matches!(
            self.anim,
            CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws | CatAnim::Drag
        ) && cur_dist > 3.0
        {
            let click_yaw = to_cur_y.atan2(to_cur_x);
            let turn_alpha = 1.0 - (-15.0 * dt).exp();
            self.yaw = lerp_angle(self.yaw, click_yaw, turn_alpha);
        } else if matches!(self.anim, CatAnim::Sit | CatAnim::Loading | CatAnim::Meow | CatAnim::Purr) {
            let target_front = if self.yaw.cos() >= 0.0 {
                PI * 0.34
            } else {
                PI * 0.66
            };
            let turn_alpha = 1.0 - (-4.2 * dt).exp();
            self.yaw = lerp_angle(self.yaw, target_front, turn_alpha);
        }

        let mut dyaw = (self.yaw - prev_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.angular_vel = lerp(
            self.angular_vel,
            (dyaw / dt).clamp(-9.0, 9.0),
            1.0 - (-14.0 * dt).exp(),
        );

        let ax_world = (self.vx - prev_vx) / dt;
        let ay_world = (self.vy - prev_vy) / dt;
        let local_accel_x = (ax_world * self.yaw.cos() + ay_world * self.yaw.sin()).clamp(-2800.0, 2800.0);

        // =====================================================================
        // BIOLOGICALLY BOUNDED FELINE GAIT CADENCE (fixes unnatural fast legs!)
        // Matches reference timings: Walk = ~1.39 Hz (0.72s), Run = ~2.27 Hz (0.44s),
        // strictly capped <= 2.55 Hz even during ultra-fast mouse whips!
        // =====================================================================
        if speed > 8.0 * scale {
            let norm_speed = speed / scale.max(0.5);
            let cadence_hz = if self.anim == CatAnim::Run {
                // Smoothly ramps 2.05 Hz -> 2.55 Hz MAX (0.49s -> 0.39s per gallop cycle)
                lerp(2.05, 2.55, ((norm_speed - 220.0) / 420.0).clamp(0.0, 1.0))
            } else {
                // Smoothly ramps 1.15 Hz -> 1.65 Hz (0.87s -> 0.61s per walk cycle; ~1.39 Hz typical)
                lerp(1.15, 1.65, (norm_speed / 210.0).clamp(0.0, 1.0))
            };
            self.walk_cycle = (self.walk_cycle + cadence_hz * TAU * dt) % TAU;
        }

        // Hysteresis locomotion transitions (zero flicker between Idle / Walk / Run!)
        if matches!(self.anim, CatAnim::Idle | CatAnim::Sit | CatAnim::Walk | CatAnim::Run) {
            match self.anim {
                CatAnim::Idle | CatAnim::Sit => {
                    if speed > 290.0 * scale || dist > 155.0 * scale {
                        self.set_anim(CatAnim::Run, 0.0);
                    } else if speed > 26.0 * scale || dist > 11.0 * scale {
                        self.set_anim(CatAnim::Walk, 0.0);
                    }
                }
                CatAnim::Walk => {
                    if speed > 290.0 * scale || dist > 155.0 * scale {
                        self.set_anim(CatAnim::Run, 0.0);
                    } else if speed < 14.0 * scale && dist < 4.5 * scale {
                        self.set_anim(CatAnim::Idle, 0.0);
                    }
                }
                CatAnim::Run => {
                    if speed < 18.0 * scale && dist < 5.0 * scale {
                        self.set_anim(CatAnim::Idle, 0.0);
                    } else if speed < 200.0 * scale && dist < 95.0 * scale {
                        self.set_anim(CatAnim::Walk, 0.0);
                    }
                }
                _ => {}
            }
        }

        // Relaxed idle progression: Idle -> Sit -> LieDown -> Sleep
        if self.anim == CatAnim::Idle && self.idle_time > 2.2 {
            self.set_anim(CatAnim::Sit, 0.0);
        } else if self.anim == CatAnim::Sit && self.idle_time > 6.8 {
            self.set_anim(CatAnim::LieDown, 0.55);
        }

        // Smooth head gaze tracking toward cursor
        let desired_head_yaw = if cur_dist > 5.0 && self.anim != CatAnim::Roll {
            let cur_angle = to_cur_y.atan2(to_cur_x);
            let mut rel = (cur_angle - self.yaw) % TAU;
            if rel > PI {
                rel -= TAU;
            } else if rel < -PI {
                rel += TAU;
            }
            rel.clamp(-0.55, 0.55)
        } else {
            0.0
        };
        let desired_head_pitch = if self.anim == CatAnim::Roll {
            0.0
        } else {
            (-to_cur_y / (125.0 * scale)).clamp(-0.22, 0.24)
        };
        let head_alpha = 1.0 - (-9.0 * dt).exp();
        self.head_look_yaw = lerp(self.head_look_yaw, desired_head_yaw, head_alpha);
        self.head_look_pitch = lerp(self.head_look_pitch, desired_head_pitch, head_alpha);

        // =====================================================================
        // Sample target 3D skeletal pose + smooth exponential pose blending!
        // =====================================================================
        let target_pose = sample_pose(
            self.anim,
            self.anim_time,
            self.state_duration,
            self.total_time,
            self.walk_cycle,
            self.roll_angle,
            self.head_look_yaw,
            self.head_look_pitch,
            self.blink_amount,
        );

        let blend_rate = match self.anim {
            CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws => 28.0,
            CatAnim::Roll => 22.0,
            CatAnim::Dizzy => 18.0,
            CatAnim::Walk | CatAnim::Run => 14.5,
            CatAnim::LieDown | CatAnim::Sleep | CatAnim::Sit => 8.5,
            _ => 12.0,
        };
        let blend_t = 1.0 - (-blend_rate * dt).exp();
        self.current_pose = RigPose::blend(&self.current_pose, &target_pose, blend_t);
        // During active Roll, keep body_pitch locked 1:1 to continuous roll_angle (zero angle-wrap snap!)
        if self.anim == CatAnim::Roll {
            self.current_pose.body_pitch = self.roll_angle;
        }

        self.tail_physics.step(
            &self.current_pose.tail_targets,
            dt,
            local_accel_x,
            self.angular_vel,
            self.anim == CatAnim::Roll,
        );
    }

    fn detect_shake(&mut self, dt: f32, cdx: f32, cursor_speed: f32, scale: f32) {
        self.shake_decay_timer += dt;
        if self.shake_decay_timer > 0.55 {
            self.shake_reversals = self.shake_reversals.saturating_sub(1);
            self.shake_energy *= 0.6;
            self.shake_decay_timer = 0.0;
        }

        let sign = if cdx > 4.0 * scale {
            1
        } else if cdx < -4.0 * scale {
            -1
        } else {
            0
        };

        if sign != 0 && self.last_dx_sign != 0 && sign != self.last_dx_sign {
            self.shake_reversals += 1;
            self.shake_energy += cursor_speed / (1000.0 * scale.max(0.5));
            self.shake_decay_timer = 0.0;

            if self.shake_cooldown <= 0.0
                && !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow | CatAnim::Roll)
            {
                if self.shake_reversals >= 6 && self.shake_energy > 9.5 {
                    self.shake_reversals = 0;
                    self.shake_energy = 0.0;
                    self.shake_cooldown = 2.4;
                    self.trigger_dizzy();
                } else if self.shake_reversals >= 4
                    && self.shake_energy > 1.8
                    && self.shake_energy < 6.5
                {
                    let dx = self.cursor_x - self.x;
                    let dy = self.cursor_y - self.y;
                    if dx * dx + dy * dy < (145.0 * scale).powi(2) {
                        self.shake_reversals = 0;
                        self.shake_energy = 0.0;
                        self.shake_cooldown = 2.0;
                        self.set_anim(CatAnim::Purr, 1.30);
                        self.pending_sound = Some(SoundEvent::Purr);
                    }
                }
            }
        }

        if sign != 0 {
            self.last_dx_sign = sign;
        }
    }
}

/// Evaluates the ideal 3D anatomical feline skeletal pose for any animation state.
#[allow(clippy::too_many_arguments)]
pub fn sample_pose(
    anim: CatAnim,
    at: f32,
    duration: f32,
    t: f32,
    walk_cycle: f32,
    roll_angle: f32,
    look_yaw: f32,
    look_pitch: f32,
    blink_amount: f32,
) -> RigPose {
    let breathe = (t * 2.6).sin();

    // Compact chibi-sculptural feline proportions calibrated to reference Idle/Walk/Run:
    // - Short adorable 3-segment digitigrade legs (~30% of height)
    // - Plump compact torso with smooth belly arch
    // - Large expressive head + tall pointed ears (~50% of height)
    let front_ankle_rest = Vec3::new(-3.8, 0.0, 2.0);
    let hind_hock_rest = Vec3::new(-5.2, 0.0, 5.2);

    let mut pose = RigPose {
        pelvis: Vec3::new(-9.0, 0.0, 15.2),
        waist: Vec3::new(-1.0, 0.0, 15.8 + breathe * 0.22),
        chest: Vec3::new(7.2, 0.0, 17.0 + breathe * 0.30),
        neck: Vec3::new(9.8, 0.0, 21.8 + breathe * 0.28),
        head: Vec3::new(11.0, 0.0, 27.2 + breathe * 0.32),
        r_pelvis: 8.2,
        r_waist: 6.6,
        r_chest: 8.2,
        head_pitch: look_pitch,
        head_yaw: look_yaw,
        head_roll: 0.0,
        body_roll: 0.0,
        body_pitch: 0.0,
        pivot_z: 16.0,
        ear_fold: 0.0,
        feet: [
            FootTarget::new(Vec3::new(11.2, -4.3, 0.4), front_ankle_rest), // FL
            FootTarget::new(Vec3::new(11.2, 4.3, 0.4), front_ankle_rest),  // FR
            FootTarget::new(Vec3::new(-6.6, -4.6, 0.4), hind_hock_rest),   // BL
            FootTarget::new(Vec3::new(-6.6, 4.6, 0.4), hind_hock_rest),    // BR
        ],
        paw_swat: [0.0, 0.0],
        tail_targets: build_tail_targets(Vec3::new(-13.8, 0.0, 17.6), TailShape::UprightJ, t, 0.0),
        eye_style: EyeStyle::Normal,
        eye_open: (1.0 - blink_amount).clamp(0.0, 1.0),
        mouth_open: 0.0,
        shadow_scale: 1.0,
    };

    match anim {
        CatAnim::Idle => {
            pose.head_roll = (t * 1.1).sin() * 0.035;
        }
        CatAnim::Walk => {
            // Contralateral 4-beat feline walking gait (FL+BR vs FR+BL slightly offset)
            let p_fl = walk_cycle;
            let p_br = walk_cycle + 0.45;
            let p_fr = walk_cycle + PI;
            let p_bl = walk_cycle + PI + 0.45;

            let bob = (walk_cycle * 2.0).sin() * 1.1;
            let sway = walk_cycle.sin() * 0.85;
            pose.pelvis.z += bob * 0.8;
            pose.waist.z += bob;
            pose.chest.z += bob * 0.85;
            pose.neck.z += bob * 0.65;
            pose.head.z += bob * 0.55;
            pose.pelvis.y += sway;
            pose.chest.y -= sway * 0.5;
            pose.head_roll = -sway * 0.035;

            pose.feet[0] = walk_forefoot(10.8, -4.3, p_fl, 7.2, 4.6);
            pose.feet[1] = walk_forefoot(10.8, 4.3, p_fr, 7.2, 4.6);
            pose.feet[2] = walk_hindfoot(-6.8, -4.6, p_bl, 6.8, 4.4);
            pose.feet[3] = walk_hindfoot(-6.8, 4.6, p_br, 6.8, 4.4);
        }
        CatAnim::Run => {
            // Reference bounding rotary gallop (0.44s cadence):
            // sin(g) > 0 => EXTENDED REACH/FLIGHT (long horizontal spine, forelimbs reach ahead of nose, hindlegs push back)
            // sin(g) < 0 => COMPRESSED TUCK (short arched spine, chest dips low, all 4 paws gather tight under belly!)
            let g = walk_cycle;
            let ext = g.sin(); // +1 extended flight, -1 compressed tuck
            let lift = (g - 0.35).sin().max(0.0) * 3.2;

            let stretch_x = ext * 3.4;
            let chest_drop = (-ext).max(0.0) * 1.9; // chest dips naturally while keeping tucked paws legible!
            let rump_lift = (-ext).max(0.0) * 1.4;

            pose.pelvis = Vec3::new(-9.8 - stretch_x * 0.8, 0.0, 15.4 + lift + rump_lift);
            pose.waist = Vec3::new(-0.8, 0.0, 16.0 + lift + (-ext) * 0.9);
            pose.chest = Vec3::new(7.8 + stretch_x * 0.8, 0.0, 16.8 + lift - chest_drop);
            pose.neck = Vec3::new(11.2 + stretch_x * 0.85, 0.0, 21.2 + lift - chest_drop * 0.9);
            pose.head = Vec3::new(12.8 + stretch_x * 0.9, 0.0, 26.0 + lift - chest_drop * 0.85);
            pose.r_waist = 6.3;
            pose.head_pitch = -0.10 + ext * 0.10;
            pose.ear_fold = -0.32; // sleek ears swept back!

            // Paired-with-slight-stagger bounding gallop legs
            pose.feet[0] = run_forefoot(10.5, -4.2, g);
            pose.feet[1] = run_forefoot(10.5, 4.2, g + 0.42);
            pose.feet[2] = run_hindfoot(-7.2, -4.5, g + PI);
            pose.feet[3] = run_hindfoot(-7.2, 4.5, g + PI + 0.42);

            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-4.5, 0.0, 1.5)),
                TailShape::SprintDiagonal,
                t,
                g,
            );
            pose.shadow_scale = 1.06 - lift * 0.03;
        }
        CatAnim::Sit | CatAnim::Loading => {
            pose.pelvis = Vec3::new(-5.4, 0.0, 8.6);
            pose.waist = Vec3::new(-1.6, 0.0, 13.8);
            pose.chest = Vec3::new(3.2, 0.0, 19.6 + breathe * 0.30);
            pose.neck = Vec3::new(5.0, 0.0, 25.0 + breathe * 0.30);
            pose.head = Vec3::new(6.0, 0.0, 30.6 + breathe * 0.35);
            pose.r_pelvis = 10.2;
            pose.r_waist = 9.0;
            pose.r_chest = 8.2;

            pose.feet[0] = FootTarget::new(Vec3::new(9.2, -3.4, 0.4), Vec3::new(-3.6, 0.0, 1.8));
            pose.feet[1] = FootTarget::new(Vec3::new(9.2, 3.4, 0.4), Vec3::new(-3.6, 0.0, 1.8));
            pose.feet[2] = FootTarget::new(Vec3::new(-1.5, -6.4, 0.5), Vec3::new(-5.8, 0.0, 4.2));
            pose.feet[3] = FootTarget::new(Vec3::new(-1.5, 6.4, 0.5), Vec3::new(-5.8, 0.0, 4.2));

            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-5.2, 0.0, -1.8)),
                TailShape::SitCurl,
                t,
                0.0,
            );
            pose.shadow_scale = 0.90;
        }
        CatAnim::LieDown | CatAnim::Sleep => {
            let slow_b = (t * 1.75).sin();
            pose.pelvis = Vec3::new(-8.2, 0.0, 7.6 + slow_b * 0.32);
            pose.waist = Vec3::new(-0.8, 0.0, 8.2 + slow_b * 0.45);
            pose.chest = Vec3::new(6.0, 0.0, 8.0 + slow_b * 0.36);
            pose.neck = Vec3::new(9.4, 1.0, 9.6 + slow_b * 0.28);
            pose.head = Vec3::new(11.4, 2.0, 11.8 + slow_b * 0.22);
            pose.r_pelvis = 9.8 + slow_b * 0.3;
            pose.r_waist = 10.0 + slow_b * 0.35;
            pose.r_chest = 9.2;
            pose.head_pitch = -0.20;
            pose.head_yaw = 0.35;
            pose.head_roll = 0.14;
            pose.ear_fold = -0.14;

            pose.feet[0] = FootTarget::new(Vec3::new(10.8, -4.0, 0.5), Vec3::new(-3.5, 0.0, 1.6));
            pose.feet[1] = FootTarget::new(Vec3::new(10.8, 4.0, 0.5), Vec3::new(-3.5, 0.0, 1.6));
            pose.feet[2] = FootTarget::new(Vec3::new(-5.5, -5.8, 0.5), Vec3::new(-4.5, 0.0, 3.5));
            pose.feet[3] = FootTarget::new(Vec3::new(-5.5, 5.8, 0.5), Vec3::new(-4.5, 0.0, 3.5));

            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-5.8, 0.0, -2.2)),
                TailShape::SleepWrap,
                t,
                0.0,
            );
            pose.eye_style = EyeStyle::Sleepy;
            pose.eye_open = 0.0;
            pose.shadow_scale = 1.12;
        }
        CatAnim::WakeUp | CatAnim::Stretch => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let s = (u * PI).sin();
            pose.pelvis = Vec3::new(-10.5, 0.0, 14.0 + s * 6.0);
            pose.waist = Vec3::new(-1.5, 0.0, 13.6 + s * 1.8);
            pose.chest = Vec3::new(7.5 + s * 2.4, 0.0, 14.5 - s * 6.8);
            pose.neck = Vec3::new(11.2 + s * 3.0, 0.0, 18.8 - s * 5.6);
            pose.head = Vec3::new(13.2 + s * 3.5, 0.0, 23.6 - s * 4.4);
            pose.head_pitch = s * 0.34;
            pose.ear_fold = s * 0.16;

            pose.feet[0] = FootTarget::new(Vec3::new(11.0 + s * 10.0, -4.2, 0.4), Vec3::new(-4.0, 0.0, 1.8));
            pose.feet[1] = FootTarget::new(Vec3::new(11.0 + s * 10.0, 4.2, 0.4), Vec3::new(-4.0, 0.0, 1.8));
            pose.feet[2] = FootTarget::new(Vec3::new(-8.5, -4.6, 0.4), Vec3::new(-5.0, 0.0, 5.4 + s * 2.0));
            pose.feet[3] = FootTarget::new(Vec3::new(-8.5, 4.6, 0.4), Vec3::new(-5.0, 0.0, 5.4 + s * 2.0));

            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-4.5, 0.0, 2.2)),
                TailShape::UprightJ,
                t,
                0.0,
            );
            pose.shadow_scale = 1.0 + s * 0.20;
        }
        CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws => {
            // Exact 3-phase reference paw swat:
            // Phase 1 (0.00..0.32): Wind-up -> weight shifts back, paw raises high & bends tightly at wrist
            // Phase 2 (0.32..0.58): Strike  -> chest dips nose-down, paw snaps straight forward-down flat onto ground!
            // Phase 3 (0.58..1.00): Recover -> smoothly pulls back to neutral stance
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let (windup, strike, impact) = if u < 0.32 {
                let p = (u / 0.32 * PI * 0.5).sin();
                (p, 0.0, 0.0)
            } else if u < 0.58 {
                let p = ((u - 0.32) / 0.26).clamp(0.0, 1.0);
                let snap = 1.0 - (1.0 - p) * (1.0 - p);
                (1.0 - snap, snap, (p * PI).sin().max(0.0))
            } else {
                let p = ((u - 0.58) / 0.42).clamp(0.0, 1.0);
                let rec = 1.0 - (p * PI * 0.5).sin();
                (0.0, rec, rec * 0.35)
            };

            // Torso leans back on windup, then lunges chest-low on swat!
            pose.pelvis = Vec3::new(-8.6 - windup * 1.2, 0.0, 15.0);
            pose.chest = Vec3::new(7.2 - windup * 1.5 + strike * 2.6, 0.0, 17.0 + windup * 2.6 - strike * 2.8);
            pose.neck = Vec3::new(9.8 - windup * 1.2 + strike * 2.8, 0.0, 21.8 + windup * 2.4 - strike * 2.4);
            pose.head = Vec3::new(11.0 - windup * 1.0 + strike * 3.0, 0.0, 27.2 + windup * 2.0 - strike * 2.2);
            pose.head_pitch = windup * 0.18 - strike * 0.16;

            let swat_foot = |side: f32| -> FootTarget {
                // Windup paw: raised high in front of chest & slightly outward laterally
                let up_paw = Vec3::new(11.8, side * 7.8, 15.2);
                let up_ankle = Vec3::new(-2.2, -side * 1.0, 2.8);
                // Slap paw: snapped straight forward-down flat onto ground well ahead of face!
                let slap_paw = Vec3::new(20.5, side * 3.2, 0.5);
                let slap_ankle = Vec3::new(-4.5, 0.0, 1.6);
                let rest_paw = Vec3::new(11.2, side * 4.3, 0.4);
                let rest_ankle = front_ankle_rest;

                let paw = rest_paw
                    .lerp(up_paw, windup)
                    .lerp(slap_paw, strike);
                let ankle = rest_ankle
                    .lerp(up_ankle, windup)
                    .lerp(slap_ankle, strike);
                FootTarget::new(paw, ankle)
            };

            match anim {
                CatAnim::LeftPaw => {
                    pose.feet[0] = swat_foot(-1.0);
                    pose.paw_swat[0] = impact;
                    pose.head_roll = -0.10 * (windup + strike * 0.5);
                }
                CatAnim::RightPaw => {
                    pose.feet[1] = swat_foot(1.0);
                    pose.paw_swat[1] = impact;
                    pose.head_roll = 0.10 * (windup + strike * 0.5);
                }
                CatAnim::BothPaws => {
                    pose.chest.z += windup * 2.5;
                    pose.feet[0] = swat_foot(-1.0);
                    pose.feet[1] = swat_foot(1.0);
                    pose.paw_swat = [impact, impact];
                    pose.eye_style = EyeStyle::Wide;
                }
                _ => {}
            }
        }
        CatAnim::Drag => {
            let tug = (t * 11.0).sin() * 1.2;
            pose.pelvis = Vec3::new(-10.5 - tug, 0.0, 11.2);
            pose.waist = Vec3::new(-2.5 - tug * 0.6, 0.0, 12.0);
            pose.chest = Vec3::new(5.4, 0.0, 13.0);
            pose.neck = Vec3::new(9.0, 0.0, 17.8);
            pose.head = Vec3::new(11.2, 0.0, 22.8);
            pose.ear_fold = -0.22;
            pose.feet[0] = FootTarget::new(Vec3::new(16.5, -3.8, 4.5 + tug * 0.5), Vec3::new(-3.8, 0.0, 1.5));
            pose.feet[1] = FootTarget::new(Vec3::new(16.5, 3.8, 4.5 - tug * 0.5), Vec3::new(-3.8, 0.0, 1.5));
            pose.paw_swat = [0.35, 0.35];
        }
        CatAnim::Roll => {
            // Unified 3D forward sagittal somersault!
            // Head tucks nose-down into chest, spine curls into a C-ball, all 4 legs fold inside torso,
            // tail wraps cleanly around outer back perimeter, whole skeleton pitches continuously by `roll_angle`!
            pose.pivot_z = 16.5;
            pose.body_pitch = roll_angle;
            pose.pelvis = Vec3::new(-5.8, 0.0, 18.2);
            pose.waist = Vec3::new(0.0, 0.0, 21.8);
            pose.chest = Vec3::new(5.8, 0.0, 18.2);
            pose.neck = Vec3::new(6.8, 0.0, 13.2);
            pose.head = Vec3::new(5.2, 0.0, 9.8);
            pose.r_pelvis = 9.2;
            pose.r_waist = 9.4;
            pose.r_chest = 9.2;
            pose.head_pitch = -0.78; // chin tucked tightly into chest!
            pose.head_yaw = 0.0;
            pose.ear_fold = -0.35;

            // Tuck all 4 paws tightly inside the curled ball silhouette
            pose.feet[0] = FootTarget::new(Vec3::new(2.0, -3.2, 13.5), Vec3::new(-1.5, 0.0, 1.5));
            pose.feet[1] = FootTarget::new(Vec3::new(2.0, 3.2, 13.5), Vec3::new(-1.5, 0.0, 1.5));
            pose.feet[2] = FootTarget::new(Vec3::new(-2.0, -3.4, 13.5), Vec3::new(-1.5, 0.0, 2.0));
            pose.feet[3] = FootTarget::new(Vec3::new(-2.0, 3.4, 13.5), Vec3::new(-1.5, 0.0, 2.0));

            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-3.0, 0.0, -1.5)),
                TailShape::RollWrap,
                t,
                0.0,
            );
            pose.eye_style = EyeStyle::Purr;
            pose.shadow_scale = 0.88;
        }
        CatAnim::Meow => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let mouth = (u * PI).sin().max(0.0).powf(0.55);
            pose.pelvis = Vec3::new(-6.6, 0.0, 10.6);
            pose.waist = Vec3::new(-1.2, 0.0, 15.0);
            pose.chest = Vec3::new(4.6, 0.0, 19.2 + mouth * 1.6);
            pose.neck = Vec3::new(7.0, 0.0, 24.8 + mouth * 2.0);
            pose.head = Vec3::new(8.2, 0.0, 30.8 + mouth * 2.2);
            pose.head_pitch = 0.26 * mouth;
            pose.ear_fold = 0.18 * mouth;
            pose.eye_style = EyeStyle::Wide;
            pose.mouth_open = mouth;
            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-4.8, 0.0, 1.8)),
                TailShape::HappyWag,
                t,
                0.0,
            );
        }
        CatAnim::Purr => {
            let vib = (t * 40.0).sin() * 0.85;
            let sway = (t * 5.0).sin() * 0.14;
            pose.pelvis.y += vib;
            pose.chest.y += vib;
            pose.head.y += vib;
            pose.head_roll = sway;
            pose.head_pitch = 0.14;
            pose.eye_style = EyeStyle::Purr;
            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-4.5, 0.0, 2.2)),
                TailShape::HappyWag,
                t,
                0.0,
            );
        }
        CatAnim::Dizzy => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let flip = if u < 0.18 {
                (u / 0.18 * PI * 0.5).sin()
            } else if u > 0.82 {
                ((1.0 - u) / 0.18 * PI * 0.5).sin()
            } else {
                1.0
            };
            let wobble = (t * 11.0).sin() * 0.12;
            pose.pivot_z = 14.5;
            pose.body_roll = PI * flip + wobble * flip;
            pose.pelvis = Vec3::new(-8.8, 0.0, 18.5);
            pose.waist = Vec3::new(-1.0, 0.0, 19.0);
            pose.chest = Vec3::new(6.8, 0.0, 18.5);
            pose.neck = Vec3::new(10.0, 0.0, 16.5);
            pose.head = Vec3::new(12.0, 0.0, 14.8);
            let kick = (t * 16.0).sin() * 3.8 * flip;
            pose.feet[0] = FootTarget::new(Vec3::new(9.5 + kick * 0.5, -4.6, 4.5 + kick), Vec3::new(-3.0, 0.0, 2.5));
            pose.feet[1] = FootTarget::new(Vec3::new(9.5 - kick * 0.5, 4.6, 4.5 - kick), Vec3::new(-3.0, 0.0, 2.5));
            pose.feet[2] = FootTarget::new(Vec3::new(-7.5 - kick * 0.5, -4.8, 4.5 - kick), Vec3::new(-4.2, 0.0, 4.2));
            pose.feet[3] = FootTarget::new(Vec3::new(-7.5 + kick * 0.5, 4.8, 4.5 + kick), Vec3::new(-4.2, 0.0, 4.2));
            pose.tail_targets = build_tail_targets(
                pose.pelvis.add(Vec3::new(-4.0, 0.0, 1.0)),
                TailShape::SleepWrap,
                t,
                0.0,
            );
            pose.eye_style = EyeStyle::Spiral;
            pose.shadow_scale = 1.15;
        }
    }

    pose
}

/// 3-segment Walk forelimb trajectory: flat planted paw during stance, clean flexed wrist lift during swing!
fn walk_forefoot(base_x: f32, base_y: f32, phase: f32, stride: f32, lift: f32) -> FootTarget {
    let p = phase.rem_euclid(TAU);
    if p < PI {
        // Swing phase: paw lifts cleanly with bent feline wrist, then reaches forward to plant
        let u = p / PI;
        let dx = -stride * (u * PI).cos();
        let dz = (u * PI).sin() * lift;
        let flex = (u * PI).sin();
        FootTarget::new(
            Vec3::new(base_x + dx, base_y, 0.4 + dz),
            Vec3::new(lerp(-3.8, -1.6, flex), 0.0, lerp(2.0, 3.8, flex)),
        )
    } else {
        // Stance phase: flat horizontal paw glides cleanly back on ground
        let u = (p - PI) / PI;
        let dx = lerp(stride, -stride, u);
        FootTarget::new(
            Vec3::new(base_x + dx, base_y, 0.4),
            Vec3::new(-3.8, 0.0, 2.0),
        )
    }
}

/// 3-segment Walk hindlimb trajectory: preserves the unmistakable feline Z-bend (forward knee, back hock, flat paw)!
fn walk_hindfoot(base_x: f32, base_y: f32, phase: f32, stride: f32, lift: f32) -> FootTarget {
    let p = phase.rem_euclid(TAU);
    if p < PI {
        // Forward pass: knee lifts forward, hock/paw tuck cleanly under belly
        let u = p / PI;
        let dx = -stride * (u * PI).cos();
        let dz = (u * PI).sin() * lift;
        let tuck = (u * PI).sin();
        FootTarget::new(
            Vec3::new(base_x + dx, base_y, 0.4 + dz),
            Vec3::new(lerp(-5.2, -4.4, tuck), 0.0, lerp(5.2, 4.4, tuck)),
        )
    } else {
        // Stance & push-off: hock extends crisply behind rump as paw pushes back
        let u = (p - PI) / PI;
        let dx = lerp(stride, -stride, u);
        let push = u;
        FootTarget::new(
            Vec3::new(base_x + dx, base_y, 0.4),
            Vec3::new(lerp(-4.8, -6.0, push), 0.0, lerp(4.8, 5.8, push)),
        )
    }
}

/// Bounding Run forelimb trajectory (matches reference Run frames 2..6 reach & frames 10..12 tight tuck!).
fn run_forefoot(base_x: f32, base_y: f32, phase: f32) -> FootTarget {
    let ext = phase.sin(); // +1 = reach far forward-down ahead of nose; -1 = tuck tight under chest
    let lift = (phase - 0.5).cos().max(0.0) * 4.4;
    let dx = ext * 8.6;
    let dz = 0.5 + lift * 0.72 + (-ext).max(0.0) * 1.6;
    let tuck = (-ext).max(0.0);
    FootTarget::new(
        Vec3::new(base_x + dx, base_y, dz),
        Vec3::new(lerp(-4.0, -2.2, tuck), 0.0, lerp(1.8, 3.4, tuck)),
    )
}

/// Bounding Run hindlimb trajectory (matches reference Run extended push & compressed core tuck!).
fn run_hindfoot(base_x: f32, base_y: f32, phase: f32) -> FootTarget {
    // Note: phase is shifted +PI relative to forelimbs so when forelimbs extend (sin=+1),
    // hindlimbs trail back (sin=-1) and when forelimbs tuck (sin=-1), hindlimbs drive forward under belly (sin=+1)!
    let drv = phase.sin(); // +1 = drive forward under belly; -1 = extend back behind rump
    let lift = (phase + 0.4).cos().max(0.0) * 4.0;
    let dx = drv * 8.2;
    let dz = 0.5 + lift * 0.75;
    let back = (-drv).max(0.0);
    FootTarget::new(
        Vec3::new(base_x + dx, base_y, dz),
        Vec3::new(lerp(-4.8, -6.2, back), 0.0, lerp(4.8, 5.8, back)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cat_chases_cursor_smoothly_and_sleeps_when_idle() {
        let mut cat = CatState::new(100.0, 100.0);
        for _ in 0..45 {
            cat.update(1.0 / 60.0, 520.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        }
        assert!(cat.x > 200.0, "cat should chase smoothly toward cursor");
        assert!(matches!(cat.anim, CatAnim::Walk | CatAnim::Run));

        for _ in 0..700 {
            cat.update(1.0 / 60.0, 520.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        }
        assert_eq!(cat.anim, CatAnim::Sleep);
    }

    #[test]
    fn fast_mouse_stride_cadence_stays_biologically_bounded() {
        let mut cat = CatState::new(0.0, 0.0);
        let mut total_phase = 0.0f32;
        let mut prev = cat.walk_cycle;
        // Whip mouse 4000px away for 1 full second
        for _ in 0..60 {
            cat.update(1.0 / 60.0, 4000.0, 0.0, false, CursorMode::ReplaceDot, 1.0);
            let mut d = cat.walk_cycle - prev;
            if d < 0.0 {
                d += TAU;
            }
            total_phase += d;
            prev = cat.walk_cycle;
        }
        let hz = total_phase / TAU;
        assert!(hz <= 2.7, "gallop cadence must stay natural <= 2.7 Hz, got {hz}");
        assert!(hz >= 1.5, "gallop cadence should be active >= 1.5 Hz, got {hz}");
    }

    #[test]
    fn repeated_scroll_rolls_continuously_without_resetting() {
        let mut cat = CatState::new(100.0, 100.0);
        cat.on_wheel(-120);
        assert_eq!(cat.anim, CatAnim::Roll);
        for _ in 0..10 {
            cat.update(1.0 / 60.0, 100.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        }
        let angle_before = cat.roll_angle;
        assert!(angle_before > 0.5);
        // Trigger another scroll tick mid-roll -> MUST NOT reset angle back to 0!
        cat.on_wheel(-120);
        assert_eq!(cat.anim, CatAnim::Roll);
        assert!(
            (cat.roll_angle - angle_before).abs() < 1e-4,
            "repeated wheel notch must keep continuous roll_angle without reset"
        );
        // Let roll finish cleanly back upright
        for _ in 0..90 {
            cat.update(1.0 / 60.0, 100.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        }
        assert_eq!(cat.anim, CatAnim::Idle);
        assert!(cat.roll_angle.abs() < 1e-4);
    }

    #[test]
    fn clicks_drag_and_volume_meow_work() {
        let mut cat = CatState::new(100.0, 100.0);
        cat.on_left_down(1.0);
        assert_eq!(cat.anim, CatAnim::LeftPaw);
        assert_eq!(cat.ripples.len(), 1);

        cat.update(1.0 / 60.0, 130.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        assert_eq!(cat.anim, CatAnim::Drag);
        cat.on_left_up();
        assert_eq!(cat.anim, CatAnim::Idle);

        cat.on_right_down(1.0);
        assert_eq!(cat.anim, CatAnim::RightPaw);

        cat.on_middle_down(1.0);
        assert_eq!(cat.anim, CatAnim::BothPaws);

        cat.trigger_meow();
        assert_eq!(cat.anim, CatAnim::Meow);
        assert_eq!(cat.pending_sound, Some(SoundEvent::Meow));
    }

    #[test]
    fn all_states_and_8_directions_render_without_panic() {
        use crate::render::{render_cat, render_tray_icon};
        use tiny_skia::Pixmap;

        let all_anims = [
            CatAnim::Idle,
            CatAnim::Walk,
            CatAnim::Run,
            CatAnim::Sit,
            CatAnim::LieDown,
            CatAnim::Sleep,
            CatAnim::WakeUp,
            CatAnim::Stretch,
            CatAnim::LeftPaw,
            CatAnim::RightPaw,
            CatAnim::BothPaws,
            CatAnim::Drag,
            CatAnim::Roll,
            CatAnim::Loading,
            CatAnim::Meow,
            CatAnim::Purr,
            CatAnim::Dizzy,
        ];
        let mut pm = Pixmap::new(160, 160).unwrap();
        let icon = render_tray_icon(32);
        assert_eq!(icon.width(), 32);

        for &anim in &all_anims {
            for i in 0..8 {
                let yaw = i as f32 * (PI * 0.25);
                for &u in &[0.0f32, 0.5, 1.0] {
                    let mut st = CatState::new(0.0, 0.0);
                    st.x = 0.0;
                    st.y = 0.0;
                    st.yaw = yaw;
                    st.anim = anim;
                    st.anim_time = u * 0.45;
                    st.state_duration = 0.45;
                    st.total_time = 0.9;
                    st.walk_cycle = u * TAU;
                    st.roll_angle = u * PI;
                    st.snap_pose_for_preview();
                    render_cat(&mut pm, &st, 1.0, 0.35, 0.65, true, false);
                }
            }
        }
    }

    #[test]
    fn sound_bank_produces_valid_wav_headers() {
        let bank = crate::sound::SoundBank::generate();
        for wav in [&bank.meow, &bank.purr, &bank.dizzy] {
            assert!(wav.len() > 44);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[36..40], b"data");
        }
    }
}
