use std::f32::consts::{PI, TAU};

use crate::config::CursorMode;
use crate::rig::{
    build_tail_targets, lerp, lerp_angle, EyeStyle, ResolvedSkeleton, RigPose, TailPhysics,
    TailShape, Vec3,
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
    /// Smooth subpixel screen position of the cat's ground center.
    pub x: f32,
    pub y: f32,
    /// Smooth velocity (px/s) for critically-damped pursuit & inertia.
    pub vx: f32,
    pub vy: f32,
    /// Last known cursor screen position.
    pub cursor_x: f32,
    pub cursor_y: f32,
    prev_cursor_x: f32,
    prev_cursor_y: f32,

    /// Continuous smooth 3D body yaw (radians: 0 = right, PI/2 = toward camera/down, PI = left, -PI/2 = away/up).
    pub yaw: f32,
    angular_vel: f32,
    /// Smooth relative head turn toward cursor (radians).
    pub head_look_yaw: f32,
    pub head_look_pitch: f32,

    pub anim: CatAnim,
    pub anim_time: f32,
    pub state_duration: f32,
    pub total_time: f32,

    pub idle_time: f32,
    pub walk_cycle: f32,
    pub roll_dir: f32,
    pub left_button_down: bool,
    drag_distance: f32,

    /// Smooth continuous blinking (0 = open, 1 = closed).
    pub blink_amount: f32,
    next_blink: f32,
    blink_timer: f32,

    /// Shake detector for Purr (gentle wiggle) & Dizzy (hard shake).
    last_dx_sign: i8,
    shake_reversals: u32,
    shake_energy: f32,
    shake_decay_timer: f32,
    shake_cooldown: f32,

    /// Blended skeletal pose & 10-joint spring-physics tail.
    pub current_pose: RigPose,
    pub tail_physics: TailPhysics,

    /// Active click ripples.
    pub ripples: Vec<ClickRipple>,
    pub pending_sound: Option<SoundEvent>,

    /// Target lunge offset for paw swat.
    pub swat_dx: f32,
    pub swat_dy: f32,
}

impl CatState {
    pub fn new(start_x: f32, start_y: f32) -> Self {
        let initial_pose = sample_pose(CatAnim::Idle, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0);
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
            yaw: PI * 0.72, // cute 3/4 left-front resting angle
            angular_vel: 0.0,
            head_look_yaw: 0.0,
            head_look_pitch: 0.0,
            anim: CatAnim::Idle,
            anim_time: 0.0,
            state_duration: 0.0,
            total_time: 0.0,
            idle_time: 0.0,
            walk_cycle: 0.0,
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
            self.roll_dir,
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
        self.trigger_paw(CatAnim::LeftPaw, RippleKind::Left, 0.30, scale);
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
        self.trigger_paw(CatAnim::RightPaw, RippleKind::Right, 0.30, scale);
    }

    pub fn on_middle_down(&mut self, scale: f32) {
        self.idle_time = 0.0;
        self.trigger_paw(CatAnim::BothPaws, RippleKind::Middle, 0.36, scale);
    }

    pub fn on_wheel(&mut self, delta: i16) {
        self.idle_time = 0.0;
        self.roll_dir = if delta >= 0 { 1.0 } else { -1.0 };
        if !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow) {
            self.set_anim(CatAnim::Roll, 0.56);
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

    /// Advance spring physics, state machine, skeletal pose blending, and whip-tail physics.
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

        // Click ripples
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.duration);

        // Smooth periodic blinking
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

        // Shake detection (gentle wiggle -> Purr; rapid hard shake -> Dizzy)
        if self.shake_cooldown > 0.0 {
            self.shake_cooldown = (self.shake_cooldown - dt).max(0.0);
        }
        self.detect_shake(dt, cdx, cursor_speed, scale);

        // Drag detection while holding left mouse button
        if self.left_button_down {
            self.drag_distance += cursor_step;
            if self.drag_distance > 14.0 * scale
                && !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow | CatAnim::Drag)
            {
                self.set_anim(CatAnim::Drag, 0.0);
            }
        }

        // Compute natural standoff target: stops neatly RIGHT BESIDE cursor along approach angle
        // (zero awkward sideways drift or jitter when stopping!)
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

        // Finish timed animations cleanly
        let is_timed = matches!(
            self.anim,
            CatAnim::LeftPaw
                | CatAnim::RightPaw
                | CatAnim::BothPaws
                | CatAnim::Roll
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

        // Wake smoothly if sleeping/lying and cursor moves away
        if matches!(self.anim, CatAnim::Sleep | CatAnim::LieDown) && cur_dist > (standoff + 28.0 * scale) {
            self.set_anim(CatAnim::WakeUp, 0.42);
        }

        // System loading cursor state
        if system_busy
            && !matches!(
                self.anim,
                CatAnim::Dizzy | CatAnim::Meow | CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws
            )
        {
            if self.anim != CatAnim::Loading {
                self.set_anim(CatAnim::Loading, 0.0);
            }
        } else if !system_busy && self.anim == CatAnim::Loading {
            self.set_anim(CatAnim::Idle, 0.0);
        }

        // =====================================================================
        // Critically-damped silky pursuit physics (ZERO jitter, ZERO snapping!)
        // =====================================================================
        let can_chase = !matches!(
            self.anim,
            CatAnim::Dizzy | CatAnim::Sleep | CatAnim::LieDown | CatAnim::WakeUp | CatAnim::Stretch | CatAnim::Purr
        );

        let prev_vx = self.vx;
        let prev_vy = self.vy;
        let prev_yaw = self.yaw;

        if can_chase && dist > 0.35 {
            // Smooth spring-damper pursuit with speed cap tailored to cursor mode
            let stiffness: f32 = match cursor_mode {
                CursorMode::HideCursor => 92.0,
                CursorMode::ReplaceDot => 68.0,
                CursorMode::Follow => 46.0,
            };
            let damping = 2.0 * stiffness.sqrt() * 1.04; // slightly overdamped -> zero overshoot!
            let ax = to_tx * stiffness - self.vx * damping;
            let ay = to_ty * stiffness - self.vy * damping;
            self.vx += ax * dt;
            self.vy += ay * dt;

            let max_speed = match cursor_mode {
                CursorMode::HideCursor => 1350.0 * scale,
                CursorMode::ReplaceDot => 1050.0 * scale,
                CursorMode::Follow => 820.0 * scale,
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
            // Smooth exponential settle to zero velocity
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

        // Smooth continuous yaw rotation (ZERO 180° horizontal flip jitter!)
        if speed > 18.0 * scale {
            let move_yaw = self.vy.atan2(self.vx);
            let turn_alpha = 1.0 - (-11.5 * dt).exp();
            self.yaw = lerp_angle(self.yaw, move_yaw, turn_alpha);
        } else if matches!(
            self.anim,
            CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws | CatAnim::Drag
        ) && cur_dist > 3.0
        {
            // Aim smoothly toward click point when swatting
            let click_yaw = to_cur_y.atan2(to_cur_x);
            let turn_alpha = 1.0 - (-16.0 * dt).exp();
            self.yaw = lerp_angle(self.yaw, click_yaw, turn_alpha);
        } else if matches!(self.anim, CatAnim::Sit | CatAnim::Loading | CatAnim::Meow | CatAnim::Purr) {
            // Gently turn slightly toward front 3/4 so the user sees its glowing eyes
            let target_front = if self.yaw.cos() >= 0.0 {
                PI * 0.34
            } else {
                PI * 0.66
            };
            let turn_alpha = 1.0 - (-4.2 * dt).exp();
            self.yaw = lerp_angle(self.yaw, target_front, turn_alpha);
        }

        // Compute angular velocity & local forward acceleration for spring-tail inertia
        let mut dyaw = (self.yaw - prev_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.angular_vel = lerp(self.angular_vel, (dyaw / dt).clamp(-10.0, 10.0), 1.0 - (-14.0 * dt).exp());

        let ax_world = (self.vx - prev_vx) / dt;
        let ay_world = (self.vy - prev_vy) / dt;
        let local_accel_x = (ax_world * self.yaw.cos() + ay_world * self.yaw.sin()).clamp(-3500.0, 3500.0);

        // Advance gait cycle smoothly proportional to speed (zero foot sliding!)
        if speed > 8.0 * scale {
            let stride_len = if self.anim == CatAnim::Run {
                48.0 * scale
            } else {
                32.0 * scale
            };
            self.walk_cycle = (self.walk_cycle + (speed * dt / stride_len) * TAU) % TAU;
        }

        // Locomotion state transitions WITH HYSTERESIS (zero flicker between Idle / Walk / Run!)
        if matches!(self.anim, CatAnim::Idle | CatAnim::Sit | CatAnim::Walk | CatAnim::Run) {
            match self.anim {
                CatAnim::Idle | CatAnim::Sit => {
                    if speed > 360.0 * scale || dist > 160.0 * scale {
                        self.set_anim(CatAnim::Run, 0.0);
                    } else if speed > 28.0 * scale || dist > 11.0 * scale {
                        self.set_anim(CatAnim::Walk, 0.0);
                    }
                }
                CatAnim::Walk => {
                    if speed > 360.0 * scale || dist > 165.0 * scale {
                        self.set_anim(CatAnim::Run, 0.0);
                    } else if speed < 14.0 * scale && dist < 4.5 * scale {
                        self.set_anim(CatAnim::Idle, 0.0);
                    }
                }
                CatAnim::Run => {
                    if speed < 18.0 * scale && dist < 5.0 * scale {
                        self.set_anim(CatAnim::Idle, 0.0);
                    } else if speed < 240.0 * scale && dist < 110.0 * scale {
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

        // Smooth relative head tracking toward cursor
        let desired_head_yaw = if cur_dist > 5.0 {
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
        let desired_head_pitch = (-to_cur_y / (120.0 * scale)).clamp(-0.22, 0.25);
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
            self.roll_dir,
            self.head_look_yaw,
            self.head_look_pitch,
            self.blink_amount,
        );

        let blend_rate = match self.anim {
            CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws => 26.0, // snappy responsive paw swat!
            CatAnim::Roll | CatAnim::Dizzy => 18.0,
            CatAnim::Walk | CatAnim::Run => 15.0,
            CatAnim::LieDown | CatAnim::Sleep | CatAnim::Sit => 8.5, // soft cozy settle
            _ => 12.0,
        };
        let blend_t = 1.0 - (-blend_rate * dt).exp();
        self.current_pose = RigPose::blend(&self.current_pose, &target_pose, blend_t);

        // Step 10-segment spring-physics tail!
        self.tail_physics
            .step(&self.current_pose.tail_targets, dt, local_accel_x, self.angular_vel);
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

            if self.shake_cooldown <= 0.0 && !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow) {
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

/// Evaluates the ideal 3D feline skeletal pose for any animation state at the given phase.
#[allow(clippy::too_many_arguments)]
pub fn sample_pose(
    anim: CatAnim,
    at: f32,
    duration: f32,
    t: f32,
    walk_cycle: f32,
    roll_dir: f32,
    look_yaw: f32,
    look_pitch: f32,
    blink_amount: f32,
) -> RigPose {
    let breathe = (t * 2.7).sin();

    // Base standing feline skeleton matching @bitan_builds's compact sculptural proportions!
    let mut pose = RigPose {
        pelvis: Vec3::new(-9.5, 0.0, 14.5),
        waist: Vec3::new(-1.5, 0.0, 15.2 + breathe * 0.25),
        chest: Vec3::new(6.8, 0.0, 16.5 + breathe * 0.35),
        neck: Vec3::new(10.8, 0.0, 22.8 + breathe * 0.3),
        head: Vec3::new(12.2, 0.0, 29.5 + breathe * 0.35),
        r_pelvis: 8.2,
        r_waist: 7.4,
        r_chest: 8.6,
        head_pitch: look_pitch,
        head_yaw: look_yaw,
        head_roll: 0.0,
        body_roll: 0.0,
        body_pitch: 0.0,
        ear_fold: 0.0,
        feet: [
            Vec3::new(9.2, -5.0, 0.0),  // FL
            Vec3::new(9.2, 5.0, 0.0),   // FR
            Vec3::new(-9.5, -5.2, 0.0), // BL
            Vec3::new(-9.5, 5.2, 0.0),  // BR
        ],
        paw_swat: [0.0, 0.0],
        tail_targets: build_tail_targets(Vec3::new(-14.0, 0.0, 17.5), TailShape::UprightS, t),
        eye_style: EyeStyle::Normal,
        eye_open: (1.0 - blink_amount).clamp(0.0, 1.0),
        mouth_open: 0.0,
        ball_curl: 0.0,
        roll_spin: 0.0,
        shadow_scale: 1.0,
    };

    match anim {
        CatAnim::Idle => {
            // Subtle alert micro-breathing & occasional ear curiosity
            pose.head_roll = (t * 1.1).sin() * 0.04;
        }
        CatAnim::Walk => {
            // Classic smooth 4-beat feline walking gait (diagonal legs paired slightly offset)
            let p_fl = walk_cycle;
            let p_br = walk_cycle + 0.35;
            let p_fr = walk_cycle + PI;
            let p_bl = walk_cycle + PI + 0.35;

            let bob = (walk_cycle * 2.0).sin() * 1.4;
            let sway = walk_cycle.sin() * 1.1;
            pose.pelvis.z += bob * 0.8;
            pose.waist.z += bob;
            pose.chest.z += bob * 0.85;
            pose.neck.z += bob * 0.65;
            pose.head.z += bob * 0.55;
            pose.pelvis.y += sway;
            pose.chest.y -= sway * 0.6;
            pose.head_roll = -sway * 0.04;

            pose.feet[0] = stride_foot(9.5, -5.0, p_fl, 8.2, 5.2);
            pose.feet[1] = stride_foot(9.5, 5.0, p_fr, 8.2, 5.2);
            pose.feet[2] = stride_foot(-9.5, -5.2, p_bl, 8.2, 5.0);
            pose.feet[3] = stride_foot(-9.5, 5.2, p_br, 8.2, 5.0);
        }
        CatAnim::Run => {
            // Energetic feline rotary gallop: front pair stretches forward while hind pair drives!
            let g = walk_cycle;
            let bounce = g.sin() * 3.8;
            let pitch = g.cos() * 0.16;
            let stretch = g.sin() * 3.2;

            pose.pelvis = Vec3::new(-11.5 - stretch * 0.6, 0.0, 15.0 + bounce);
            pose.waist = Vec3::new(-1.5, 0.0, 15.8 + bounce * 1.15 - stretch * 0.3);
            pose.chest = Vec3::new(8.2 + stretch * 0.6, 0.0, 16.5 + bounce * 0.9);
            pose.neck = Vec3::new(13.2 + stretch * 0.7, 0.0, 21.8 + bounce * 0.7);
            pose.head = Vec3::new(15.5 + stretch * 0.7, 0.0, 27.5 + bounce * 0.6);
            pose.body_pitch = pitch;
            pose.ear_fold = -0.35; // sleek swept-back ears!

            pose.feet[0] = stride_foot(11.5, -4.8, g, 12.0, 8.5);
            pose.feet[1] = stride_foot(11.5, 4.8, g + 0.55, 12.0, 8.5);
            pose.feet[2] = stride_foot(-10.5, -5.2, g + PI, 12.0, 8.2);
            pose.feet[3] = stride_foot(-10.5, 5.2, g + PI + 0.55, 12.0, 8.2);

            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-4.5, 0.0, 2.5)), TailShape::SprintStream, t);
            pose.shadow_scale = 1.08 - (bounce.max(0.0) * 0.025);
        }
        CatAnim::Sit | CatAnim::Loading => {
            // Plump graceful seated cat posture (back legs tucked, chest raised tall!)
            pose.pelvis = Vec3::new(-5.8, 0.0, 8.8);
            pose.waist = Vec3::new(-2.0, 0.0, 14.8);
            pose.chest = Vec3::new(3.2, 0.0, 21.2 + breathe * 0.35);
            pose.neck = Vec3::new(5.2, 0.0, 27.5 + breathe * 0.35);
            pose.head = Vec3::new(6.2, 0.0, 34.2 + breathe * 0.4);
            pose.r_pelvis = 10.6;
            pose.r_waist = 9.4;
            pose.r_chest = 8.4;

            pose.feet[0] = Vec3::new(7.5, -3.6, 0.0);
            pose.feet[1] = Vec3::new(7.5, 3.6, 0.0);
            pose.feet[2] = Vec3::new(-4.0, -7.2, 0.4);
            pose.feet[3] = Vec3::new(-4.0, 7.2, 0.4);

            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-5.5, 0.0, -2.0)), TailShape::SitCurl, t);
            pose.shadow_scale = 0.92;
        }
        CatAnim::LieDown | CatAnim::Sleep => {
            let slow_b = (t * 1.75).sin();
            pose.pelvis = Vec3::new(-8.5, 0.0, 7.8 + slow_b * 0.35);
            pose.waist = Vec3::new(-1.0, 0.0, 8.6 + slow_b * 0.5);
            pose.chest = Vec3::new(6.2, 0.0, 8.4 + slow_b * 0.4);
            pose.neck = Vec3::new(10.0, 1.2, 10.2 + slow_b * 0.3);
            pose.head = Vec3::new(12.2, 2.4, 12.6 + slow_b * 0.25);
            pose.r_pelvis = 10.2 + slow_b * 0.3;
            pose.r_waist = 10.4 + slow_b * 0.4;
            pose.r_chest = 9.6;
            pose.head_pitch = -0.22;
            pose.head_yaw = 0.38;
            pose.head_roll = 0.14;
            pose.ear_fold = -0.14;

            pose.feet[0] = Vec3::new(11.0, -4.5, 0.5);
            pose.feet[1] = Vec3::new(11.0, 4.5, 0.5);
            pose.feet[2] = Vec3::new(-7.5, -6.5, 0.5);
            pose.feet[3] = Vec3::new(-7.5, 6.5, 0.5);

            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-6.0, 0.0, -2.5)), TailShape::SleepWrap, t);
            pose.eye_style = EyeStyle::Sleepy;
            pose.eye_open = 0.0;
            pose.shadow_scale = 1.15;
        }
        CatAnim::WakeUp | CatAnim::Stretch => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let s = (u * PI).sin();
            // Classic adorable feline bow stretch (chest dips low, rump rises high, front paws reach out!)
            pose.pelvis = Vec3::new(-11.5, 0.0, 15.0 + s * 6.5);
            pose.waist = Vec3::new(-2.0, 0.0, 14.5 + s * 2.0);
            pose.chest = Vec3::new(7.5 + s * 2.5, 0.0, 15.5 - s * 7.2);
            pose.neck = Vec3::new(12.2 + s * 3.0, 0.0, 20.5 - s * 6.0);
            pose.head = Vec3::new(14.5 + s * 3.5, 0.0, 26.5 - s * 4.5);
            pose.head_pitch = s * 0.35;
            pose.ear_fold = s * 0.18;

            pose.feet[0] = Vec3::new(9.5 + s * 11.0, -4.6, 0.0);
            pose.feet[1] = Vec3::new(9.5 + s * 11.0, 4.6, 0.0);
            pose.feet[2] = Vec3::new(-11.0, -5.2, 0.0);
            pose.feet[3] = Vec3::new(-11.0, 5.2, 0.0);

            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-4.5, 0.0, 2.5)), TailShape::UprightS, t);
            pose.shadow_scale = 1.0 + s * 0.22;
        }
        CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            // Crisp quick strike curve: fast windup -> snap forward -> smooth settle
            let strike = if u < 0.35 {
                (u / 0.35 * PI * 0.5).sin()
            } else {
                (((1.0 - u) / 0.65) * PI * 0.5).sin()
            };

            pose.pelvis = Vec3::new(-8.5, 0.0, 13.5);
            pose.chest = Vec3::new(6.8 + strike * 2.2, 0.0, 18.0 + strike * 3.2);
            pose.neck = Vec3::new(10.5 + strike * 2.0, 0.0, 24.5 + strike * 3.0);
            pose.head = Vec3::new(12.5 + strike * 2.2, 0.0, 31.2 + strike * 2.6);
            pose.head_pitch = -0.12 * strike;

            match anim {
                CatAnim::LeftPaw => {
                    pose.feet[0] = Vec3::new(9.5 + strike * 12.5, -4.5 - strike * 1.5, strike * 12.5);
                    pose.paw_swat[0] = strike;
                    pose.head_roll = -0.10 * strike;
                }
                CatAnim::RightPaw => {
                    pose.feet[1] = Vec3::new(9.5 + strike * 12.5, 4.5 + strike * 1.5, strike * 12.5);
                    pose.paw_swat[1] = strike;
                    pose.head_roll = 0.10 * strike;
                }
                CatAnim::BothPaws => {
                    pose.chest.z += strike * 2.8;
                    pose.head.z += strike * 3.0;
                    pose.feet[0] = Vec3::new(9.5 + strike * 12.5, -5.8, strike * 15.5);
                    pose.feet[1] = Vec3::new(9.5 + strike * 12.5, 5.8, strike * 15.5);
                    pose.paw_swat = [strike, strike];
                    pose.eye_style = EyeStyle::Wide;
                }
                _ => {}
            }
        }
        CatAnim::Drag => {
            let tug = (t * 12.0).sin() * 1.4;
            pose.pelvis = Vec3::new(-11.0 - tug, 0.0, 11.5);
            pose.waist = Vec3::new(-3.0 - tug * 0.6, 0.0, 12.5);
            pose.chest = Vec3::new(5.0, 0.0, 13.8);
            pose.neck = Vec3::new(9.5, 0.0, 19.5);
            pose.head = Vec3::new(12.2, 0.0, 25.2);
            pose.ear_fold = -0.22;
            pose.feet[0] = Vec3::new(15.5, -4.0, 5.5 + tug * 0.6);
            pose.feet[1] = Vec3::new(15.5, 4.0, 5.5 - tug * 0.6);
            pose.paw_swat = [0.45, 0.45];
        }
        CatAnim::Roll => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let env = (u * PI).sin().max(0.0).powf(0.45);
            pose.ball_curl = env;
            pose.roll_spin = at * 11.5 * roll_dir;
            pose.eye_style = EyeStyle::Purr;
            pose.shadow_scale = 0.88;
        }
        CatAnim::Meow => {
            let u = (at / duration.max(0.1)).clamp(0.0, 1.0);
            let mouth = (u * PI).sin().max(0.0).powf(0.65);
            pose.pelvis = Vec3::new(-7.0, 0.0, 11.5);
            pose.waist = Vec3::new(-1.5, 0.0, 16.0);
            pose.chest = Vec3::new(4.8, 0.0, 20.5 + mouth * 1.8);
            pose.neck = Vec3::new(7.5, 0.0, 27.0 + mouth * 2.2);
            pose.head = Vec3::new(8.8, 0.0, 33.8 + mouth * 2.6);
            pose.head_pitch = 0.28 * mouth;
            pose.ear_fold = 0.20 * mouth;
            pose.eye_style = EyeStyle::Wide;
            pose.mouth_open = mouth;
            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-5.0, 0.0, 2.0)), TailShape::HappyWag, t);
        }
        CatAnim::Purr => {
            let vib = (t * 42.0).sin() * 0.9;
            let sway = (t * 5.0).sin() * 0.14;
            pose.pelvis.y += vib;
            pose.chest.y += vib;
            pose.head.y += vib;
            pose.head_roll = sway;
            pose.head_pitch = 0.14;
            pose.eye_style = EyeStyle::Purr;
            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-4.5, 0.0, 2.5)), TailShape::HappyWag, t);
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
            pose.body_roll = PI * flip + wobble * flip;
            // Keep torso centered near pivot_z=15 so flipped cat rests neatly on its back!
            pose.pelvis = Vec3::new(-9.5, 0.0, 19.5);
            pose.waist = Vec3::new(-1.5, 0.0, 20.0);
            pose.chest = Vec3::new(6.8, 0.0, 19.5);
            pose.neck = Vec3::new(10.8, 0.0, 17.5);
            pose.head = Vec3::new(13.0, 0.0, 15.5);
            let kick = (t * 18.0).sin() * 4.2 * flip;
            pose.feet[0] = Vec3::new(9.5 + kick * 0.6, -5.2, 4.5 + kick);
            pose.feet[1] = Vec3::new(9.5 - kick * 0.6, 5.2, 4.5 - kick);
            pose.feet[2] = Vec3::new(-9.5 - kick * 0.6, -5.4, 4.5 - kick);
            pose.feet[3] = Vec3::new(-9.5 + kick * 0.6, 5.4, 4.5 + kick);
            // Curled tail tucked horizontally behind rump instead of sticking into ground
            pose.tail_targets =
                build_tail_targets(pose.pelvis.add(Vec3::new(-4.0, 0.0, 1.0)), TailShape::SleepWrap, t);
            pose.eye_style = EyeStyle::Spiral;
            pose.shadow_scale = 1.15;
        }
    }

    pose
}

/// Computes a smooth feline stance+swing foot trajectory in cat-local 3D space.
/// During stance (ground contact), foot moves cleanly backward along Z=0;
/// during swing, foot lifts in a smooth sine arch forward.
fn stride_foot(base_x: f32, base_y: f32, phase: f32, stride_x: f32, lift_z: f32) -> Vec3 {
    let p = phase.rem_euclid(TAU);
    let (dx, dz) = if p < PI {
        // Swing phase: arc smoothly from -stride_x to +stride_x
        let u = p / PI;
        let x = -stride_x * (u * PI).cos();
        let z = (u * PI).sin() * lift_z;
        (x, z)
    } else {
        // Stance phase: flat planted push from +stride_x to -stride_x
        let u = (p - PI) / PI;
        let x = lerp(stride_x, -stride_x, u);
        (x, 0.0)
    };
    Vec3::new(base_x + dx, base_y, dz)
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
        assert!(cat.x > 220.0, "cat should chase smoothly toward cursor");
        assert!(matches!(cat.anim, CatAnim::Walk | CatAnim::Run));

        for _ in 0..700 {
            cat.update(1.0 / 60.0, 520.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        }
        assert_eq!(cat.anim, CatAnim::Sleep);
    }

    #[test]
    fn clicks_trigger_paws_and_ripples() {
        let mut cat = CatState::new(200.0, 200.0);
        cat.on_left_down(1.0);
        assert_eq!(cat.anim, CatAnim::LeftPaw);
        assert_eq!(cat.ripples.len(), 1);

        cat.on_right_down(1.0);
        assert_eq!(cat.anim, CatAnim::RightPaw);

        cat.on_middle_down(1.0);
        assert_eq!(cat.anim, CatAnim::BothPaws);
    }

    #[test]
    fn wheel_drag_and_volume_meow_work() {
        let mut cat = CatState::new(100.0, 100.0);
        cat.on_wheel(120);
        assert_eq!(cat.anim, CatAnim::Roll);
        assert!(cat.roll_dir > 0.0);

        cat.on_left_down(1.0);
        cat.update(1.0 / 60.0, 130.0, 100.0, false, CursorMode::ReplaceDot, 1.0);
        assert_eq!(cat.anim, CatAnim::Drag);
        cat.on_left_up();
        assert_eq!(cat.anim, CatAnim::Idle);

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
                let mut st = CatState::new(0.0, 0.0);
                st.x = 0.0;
                st.y = 0.0;
                st.yaw = yaw;
                st.anim = anim;
                st.anim_time = 0.22;
                st.state_duration = 0.45;
                st.total_time = 0.9;
                st.walk_cycle = 1.2;
                st.snap_pose_for_preview();
                render_cat(&mut pm, &st, 1.0, 0.35, 0.65, true, false);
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
