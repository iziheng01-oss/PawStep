use std::f32::consts::{PI, TAU};

use crate::config::CursorMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatAnim {
    Idle,
    Walk,
    Run,
    Sit,
    LieDown,
    Sleep,
    WakeUp,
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
    /// Screen-space position of the click.
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub duration: f32,
    pub kind: RippleKind,
}

pub struct CatState {
    /// Current screen position of the cat's center/anchor.
    pub x: f32,
    pub y: f32,
    /// Current cat velocity in pixels/sec.
    pub vx: f32,
    pub vy: f32,
    /// Last known cursor screen position.
    pub cursor_x: f32,
    pub cursor_y: f32,
    prev_cursor_x: f32,
    prev_cursor_y: f32,

    /// Smooth facing angle in radians (0 = right, PI/2 = down/front, PI = left, -PI/2 = up/back).
    pub facing_angle: f32,
    /// Normalized eye gaze offset (-1..1, -1..1).
    pub look_x: f32,
    pub look_y: f32,

    pub anim: CatAnim,
    pub anim_time: f32,
    pub state_duration: f32,
    pub total_time: f32,

    pub idle_time: f32,
    pub walk_cycle: f32,
    pub roll_dir: f32,
    pub left_button_down: bool,
    drag_distance: f32,

    /// Blinking timer.
    pub blink_amount: f32,
    next_blink: f32,
    blink_timer: f32,

    /// Shake detector state (tracks horizontal cursor reversals within a rolling window).
    last_dx_sign: i8,
    shake_reversals: u32,
    shake_energy: f32,
    shake_decay_timer: f32,
    shake_cooldown: f32,

    /// Click ripples in screen coordinates.
    pub ripples: Vec<ClickRipple>,
    /// One-shot sound event raised during this tick.
    pub pending_sound: Option<SoundEvent>,

    /// Target point for paw lunge during click animations.
    pub swat_dx: f32,
    pub swat_dy: f32,
}

impl CatState {
    pub fn new(start_x: f32, start_y: f32) -> Self {
        Self {
            x: start_x + 26.0,
            y: start_y + 22.0,
            vx: 0.0,
            vy: 0.0,
            cursor_x: start_x,
            cursor_y: start_y,
            prev_cursor_x: start_x,
            prev_cursor_y: start_y,
            facing_angle: PI * 0.25,
            look_x: 0.0,
            look_y: 0.0,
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
            next_blink: 3.2,
            blink_timer: 0.0,
            last_dx_sign: 0,
            shake_reversals: 0,
            shake_energy: 0.0,
            shake_decay_timer: 0.0,
            shake_cooldown: 0.0,
            ripples: Vec::with_capacity(8),
            pending_sound: None,
            swat_dx: 0.0,
            swat_dy: 0.0,
        }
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
            self.set_anim(CatAnim::Roll, 0.52);
        }
    }

    pub fn trigger_meow(&mut self) {
        self.idle_time = 0.0;
        self.set_anim(CatAnim::Meow, 1.15);
        self.pending_sound = Some(SoundEvent::Meow);
    }

    pub fn trigger_dizzy(&mut self) {
        self.idle_time = 0.0;
        self.set_anim(CatAnim::Dizzy, 1.65);
        self.pending_sound = Some(SoundEvent::Dizzy);
    }

    pub fn trigger_sleep(&mut self) {
        self.idle_time = 10.0;
        self.set_anim(CatAnim::Sleep, 0.0);
    }

    fn trigger_paw(&mut self, anim: CatAnim, kind: RippleKind, duration: f32, scale: f32) {
        // Aim facing & paw lunge toward actual click point
        let dx = self.cursor_x - self.x;
        let dy = self.cursor_y - self.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 2.0 {
            self.facing_angle = dy.atan2(dx);
            let max_reach = 14.0 * scale;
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

        // Allow clicks to override everything except Dizzy
        if self.anim != CatAnim::Dizzy {
            self.set_anim(anim, duration);
        }
    }

    pub fn set_anim(&mut self, anim: CatAnim, duration: f32) {
        self.anim = anim;
        self.anim_time = 0.0;
        self.state_duration = duration;
    }

    /// Advance physics and state machine by `dt` seconds.
    pub fn update(
        &mut self,
        dt: f32,
        cursor_x: f32,
        cursor_y: f32,
        system_busy: bool,
        cursor_mode: CursorMode,
        scale: f32,
    ) {
        let dt = dt.clamp(0.001, 0.05);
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

        // Update ripples
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.duration);

        // Update blinking
        self.blink_timer += dt;
        if self.blink_timer >= self.next_blink {
            let blink_phase = self.blink_timer - self.next_blink;
            if blink_phase < 0.14 {
                self.blink_amount = (blink_phase / 0.14 * PI).sin();
            } else {
                self.blink_amount = 0.0;
                self.blink_timer = 0.0;
                // Pseudo-random interval 2.6..5.2s
                let frac = (self.total_time * 1.73).sin().abs();
                self.next_blink = 2.6 + frac * 2.6;
            }
        } else {
            self.blink_amount = 0.0;
        }

        // Shake detection (wiggle gently -> Purr; shake hard -> Dizzy)
        if self.shake_cooldown > 0.0 {
            self.shake_cooldown = (self.shake_cooldown - dt).max(0.0);
        }
        self.detect_shake(dt, cdx, cursor_speed, scale);

        // Track drag distance if left button held
        if self.left_button_down {
            self.drag_distance += cursor_step;
            if self.drag_distance > 14.0 * scale
                && !matches!(self.anim, CatAnim::Dizzy | CatAnim::Meow | CatAnim::Drag)
            {
                self.set_anim(CatAnim::Drag, 0.0);
            }
        }

        // Compute resting target beside cursor so it never blocks clicking
        let (off_x, off_y) = match cursor_mode {
            CursorMode::Follow => (26.0 * scale, 22.0 * scale),
            CursorMode::ReplaceDot => (10.0 * scale, 14.0 * scale),
        };
        let target_x = cursor_x + off_x;
        let target_y = cursor_y + off_y;
        let to_tx = target_x - self.x;
        let to_ty = target_y - self.y;
        let dist = (to_tx * to_tx + to_ty * to_ty).sqrt();

        // Update idle clock
        if cursor_step > 1.5 {
            self.idle_time = 0.0;
        } else {
            self.idle_time += dt;
        }

        // Timed states auto-finish
        let is_locked_action = matches!(
            self.anim,
            CatAnim::LeftPaw
                | CatAnim::RightPaw
                | CatAnim::BothPaws
                | CatAnim::Roll
                | CatAnim::Meow
                | CatAnim::Purr
                | CatAnim::Dizzy
                | CatAnim::WakeUp
                | CatAnim::LieDown
        );

        if is_locked_action && self.state_duration > 0.0 && self.anim_time >= self.state_duration {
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

        // Wake up smoothly if sleeping/lying and mouse moves significantly
        if matches!(self.anim, CatAnim::Sleep | CatAnim::LieDown) && dist > 26.0 * scale {
            self.set_anim(CatAnim::WakeUp, 0.38);
        }

        // Handle system loading cursor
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

        // Movement physics
        let can_chase = !matches!(
            self.anim,
            CatAnim::Dizzy | CatAnim::Sleep | CatAnim::LieDown | CatAnim::WakeUp | CatAnim::Purr
        );

        if can_chase && dist > 2.5 {
            // Responsive cat pursuit: trot when close, sprint when far!
            let base_speed = match cursor_mode {
                CursorMode::Follow => 240.0 * scale,
                CursorMode::ReplaceDot => 460.0 * scale,
            };
            let desired_speed = (dist * 4.8).clamp(base_speed * 0.45, base_speed * 3.4);
            let step = (desired_speed * dt).min(dist);
            let nx = to_tx / dist;
            let ny = to_ty / dist;
            self.vx = nx * (step / dt);
            self.vy = ny * (step / dt);
            self.x += nx * step;
            self.y += ny * step;

            let move_speed = (self.vx * self.vx + self.vy * self.vy).sqrt();

            // Smooth facing toward travel direction
            let desired_angle = ny.atan2(nx);
            let turn_rate = 12.0 * dt;
            self.facing_angle = lerp_angle(self.facing_angle, desired_angle, turn_rate.min(1.0));

            // Advance gait phase proportional to distance covered
            self.walk_cycle = (self.walk_cycle + step / (26.0 * scale) * TAU) % TAU;

            // Update locomotion animation if not in a higher-priority action
            if matches!(self.anim, CatAnim::Idle | CatAnim::Sit | CatAnim::Walk | CatAnim::Run) {
                let run_threshold = match cursor_mode {
                    CursorMode::Follow => 340.0 * scale,
                    CursorMode::ReplaceDot => 560.0 * scale,
                };
                let target_anim = if move_speed > run_threshold || dist > 155.0 * scale {
                    CatAnim::Run
                } else if dist > 7.5 * scale {
                    CatAnim::Walk
                } else {
                    CatAnim::Idle
                };
                if self.anim != target_anim {
                    self.set_anim(target_anim, 0.0);
                }
            }
        } else {
            // Decelerate to rest
            self.vx *= (1.0 - 14.0 * dt).max(0.0);
            self.vy *= (1.0 - 14.0 * dt).max(0.0);

            if matches!(self.anim, CatAnim::Walk | CatAnim::Run) {
                self.set_anim(CatAnim::Idle, 0.0);
            }

            // Gently face toward the front-3/4 angle when resting so the user sees its cute face
            if matches!(
                self.anim,
                CatAnim::Idle | CatAnim::Sit | CatAnim::Loading | CatAnim::Meow | CatAnim::Purr
            ) {
                let to_cursor_x = self.cursor_x - self.x;
                let desired = if to_cursor_x < -4.0 {
                    PI * 0.68
                } else {
                    PI * 0.32
                };
                self.facing_angle = lerp_angle(self.facing_angle, desired, (5.5 * dt).min(1.0));
            }

            // Idle -> Sit -> LieDown -> Sleep progression
            if self.anim == CatAnim::Idle && self.idle_time > 2.2 {
                self.set_anim(CatAnim::Sit, 0.0);
            } else if self.anim == CatAnim::Sit && self.idle_time > 6.8 {
                self.set_anim(CatAnim::LieDown, 0.45);
            }
        }

        // Smooth eye gaze tracking toward cursor
        let gx = self.cursor_x - self.x;
        let gy = self.cursor_y - self.y;
        let gdist = (gx * gx + gy * gy).sqrt().max(1.0);
        let norm = (gdist / (90.0 * scale)).min(1.0);
        let target_lx = (gx / gdist) * norm;
        let target_ly = (gy / gdist) * norm;
        let gaze_lerp = (10.0 * dt).min(1.0);
        self.look_x += (target_lx - self.look_x) * gaze_lerp;
        self.look_y += (target_ly - self.look_y) * gaze_lerp;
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
                if self.shake_reversals >= 6 && self.shake_energy > 9.0 {
                    // Hard shake -> tumble dizzy with stars!
                    self.shake_reversals = 0;
                    self.shake_energy = 0.0;
                    self.shake_cooldown = 2.2;
                    self.trigger_dizzy();
                } else if self.shake_reversals >= 4 && self.shake_energy > 1.8 && self.shake_energy < 6.5 {
                    // Gentle back-and-forth wiggle -> happy purr!
                    let dx = self.cursor_x - self.x;
                    let dy = self.cursor_y - self.y;
                    if dx * dx + dy * dy < (140.0 * scale).powi(2) {
                        self.shake_reversals = 0;
                        self.shake_energy = 0.0;
                        self.shake_cooldown = 2.0;
                        self.set_anim(CatAnim::Purr, 1.25);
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

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % TAU;
    if diff > PI {
        diff -= TAU;
    } else if diff < -PI {
        diff += TAU;
    }
    a + diff * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cat_chases_cursor_and_sleeps_when_idle() {
        let mut cat = CatState::new(100.0, 100.0);
        // Move cursor far away
        for _ in 0..30 {
            cat.update(1.0 / 60.0, 500.0, 100.0, false, CursorMode::Follow, 1.0);
        }
        assert!(cat.x > 150.0, "cat should move toward cursor");
        assert!(matches!(cat.anim, CatAnim::Walk | CatAnim::Run));

        // Let cat arrive and rest for > 7.5 seconds
        for _ in 0..700 {
            cat.update(1.0 / 60.0, 500.0, 100.0, false, CursorMode::Follow, 1.0);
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
    fn volume_meow_sets_sound_event() {
        let mut cat = CatState::new(0.0, 0.0);
        cat.trigger_meow();
        assert_eq!(cat.anim, CatAnim::Meow);
        assert_eq!(cat.pending_sound, Some(SoundEvent::Meow));
    }

    #[test]
    fn wheel_triggers_roll_and_drag_transitions() {
        let mut cat = CatState::new(100.0, 100.0);
        cat.on_wheel(120);
        assert_eq!(cat.anim, CatAnim::Roll);
        assert!(cat.roll_dir > 0.0);

        cat.on_wheel(-120);
        assert!(cat.roll_dir < 0.0);

        cat.on_left_down(1.0);
        cat.update(1.0 / 60.0, 130.0, 100.0, false, CursorMode::Follow, 1.0);
        assert_eq!(cat.anim, CatAnim::Drag);
        cat.on_left_up();
        assert_eq!(cat.anim, CatAnim::Idle);
    }

    #[test]
    fn all_states_and_coats_render_without_panic() {
        use crate::config::Coat;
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
        for &coat in &Coat::ALL {
            let icon = render_tray_icon(coat, 32);
            assert_eq!(icon.width(), 32);
            for &anim in &all_anims {
                for &angle in &[0.0f32, PI * 0.5, PI, -PI * 0.5] {
                    let mut st = CatState::new(0.0, 0.0);
                    st.x = 0.0;
                    st.y = 0.0;
                    st.facing_angle = angle;
                    st.anim = anim;
                    st.anim_time = 0.2;
                    st.state_duration = 0.4;
                    st.total_time = 0.8;
                    render_cat(&mut pm, &st, coat, 1.0, true);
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
