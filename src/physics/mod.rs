//! AG-02: Grab, sway, toss, multi-monitor boundary bounce and landing dynamics
//! (`Body` implementing `contracts::Dynamics`).
#![allow(dead_code)]

use crate::contracts::{Area, Dynamics, Input, Motion, Point, Stage, Tuning, World};

const FIXED_DT: f32 = 1.0 / 120.0;
const MAX_CATCHUP_DT: f32 = 0.100;
const DROP_DT_THRESHOLD: f32 = 0.250;
const VELOCITY_WINDOW_S: f64 = 0.100;
const MAX_TILT_RAD: f32 = 35.0 * std::f32::consts::PI / 180.0;

const HELD_LIFT_LOGICAL: f32 = 22.0;
const GRAVITY_LOGICAL: f32 = 2400.0;
const MAX_THROW_SPEED_LOGICAL: f32 = 2400.0;
const MAX_VZ_LOGICAL: f32 = 1150.0;
const STATIONARY_SPEED_LOGICAL: f32 = 65.0;
const LOW_BOUNCE_SPEED_LOGICAL: f32 = 140.0;
const MAX_IMPACT_SPEED_LOGICAL: f32 = 1850.0;
const AIR_DRAG_PER_S: f32 = 0.45;
const EDGE_SLIDE_DAMP_PER_S: f32 = 3.2;
const GROUND_SLIDE_DAMP_PER_S: f32 = 10.0;
const MAX_BOUNCES: u8 = 2;
const EDGE_TOUCH_EPS: f32 = 2.0;
const PORTAL_OVERLAP_MIN: f32 = 2.0;

const SWAY_SPRING_K: f32 = 95.0;
const SWAY_DAMPING: f32 = 12.5;
const SWAY_ACCEL_GAIN: f32 = 0.00018;
const SWAY_VEL_GAIN: f32 = 0.00038;

const SHAKE_SPEED_LOGICAL: f32 = 520.0;
const SHAKE_WINDOW_S: f64 = 0.55;
const DIZZY_HOLD_S: f32 = 2.4;

#[derive(Clone, Copy, Debug)]
struct Sample {
    t: f64,
    pos: Point,
}

#[derive(Clone, Copy, Debug)]
struct RawRect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl RawRect {
    fn from_area(area: Area) -> Option<Self> {
        if !finite_point(area.min) || !finite_point(area.max) {
            return None;
        }
        let min_x = area.min.x.min(area.max.x);
        let max_x = area.min.x.max(area.max.x);
        let min_y = area.min.y.min(area.max.y);
        let max_y = area.min.y.max(area.max.y);
        if max_x <= min_x || max_y <= min_y {
            return None;
        }
        Some(Self {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }

    fn contains_half_open(&self, p: Point) -> bool {
        p.x >= self.min_x && p.x < self.max_x && p.y >= self.min_y && p.y < self.max_y
    }

    fn connected_to(&self, other: &Self) -> bool {
        let overlap_x = self.max_x.min(other.max_x) - self.min_x.max(other.min_x);
        let overlap_y = self.max_y.min(other.max_y) - self.min_y.max(other.min_y);
        let horiz_touch = (self.max_x - other.min_x).abs() <= EDGE_TOUCH_EPS
            || (other.max_x - self.min_x).abs() <= EDGE_TOUCH_EPS;
        let vert_touch = (self.max_y - other.min_y).abs() <= EDGE_TOUCH_EPS
            || (other.max_y - self.min_y).abs() <= EDGE_TOUCH_EPS;
        (overlap_x > 0.0 && overlap_y > 0.0)
            || (horiz_touch && overlap_y >= PORTAL_OVERLAP_MIN)
            || (vert_touch && overlap_x >= PORTAL_OVERLAP_MIN)
    }
}

#[derive(Clone, Copy, Debug)]
struct SafeRect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl SafeRect {
    fn from_area(area: Area, footprint: Point) -> Option<Self> {
        let raw = RawRect::from_area(area)?;
        let excl_max_x = (raw.max_x - 1.0).max(raw.min_x);
        let excl_max_y = (raw.max_y - 1.0).max(raw.min_y);
        let fp_x = sanitize_non_neg(footprint.x);
        let fp_y = sanitize_non_neg(footprint.y);
        let (min_x, max_x) = if raw.min_x + fp_x <= excl_max_x - fp_x {
            (raw.min_x + fp_x, excl_max_x - fp_x)
        } else {
            let cx = 0.5 * (raw.min_x + excl_max_x);
            (cx, cx)
        };
        let (min_y, max_y) = if raw.min_y + fp_y <= excl_max_y - fp_y {
            (raw.min_y + fp_y, excl_max_y - fp_y)
        } else {
            let cy = 0.5 * (raw.min_y + excl_max_y);
            (cy, cy)
        };
        Some(Self {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }

    fn clamp(&self, p: Point) -> Point {
        Point {
            x: p.x.clamp(self.min_x, self.max_x),
            y: p.y.clamp(self.min_y, self.max_y),
        }
    }

    fn contains(&self, p: Point) -> bool {
        p.x >= self.min_x && p.x <= self.max_x && p.y >= self.min_y && p.y <= self.max_y
    }

    fn dist_sq(&self, p: Point) -> f32 {
        let c = self.clamp(p);
        let dx = p.x - c.x;
        let dy = p.y - c.y;
        dx * dx + dy * dy
    }
}

struct ConnectedBounds {
    raws: Vec<RawRect>,
    safes: Vec<SafeRect>,
    reachable: Vec<usize>,
}

impl ConnectedBounds {
    fn build(areas: &[Area], footprint: Point, anchor: Point) -> Self {
        let mut raws = Vec::with_capacity(areas.len());
        let mut safes = Vec::with_capacity(areas.len());
        for &a in areas {
            if let (Some(raw), Some(safe)) = (RawRect::from_area(a), SafeRect::from_area(a, footprint)) {
                raws.push(raw);
                safes.push(safe);
            }
        }
        if raws.is_empty() {
            return Self {
                raws,
                safes,
                reachable: Vec::new(),
            };
        }
        let start = raws
            .iter()
            .position(|r| r.contains_half_open(anchor))
            .unwrap_or_else(|| {
                safes
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| a.dist_sq(anchor).total_cmp(&b.dist_sq(anchor)))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        let mut visited = vec![false; raws.len()];
        let mut queue = Vec::with_capacity(raws.len());
        visited[start] = true;
        queue.push(start);
        let mut head = 0usize;
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            for v in 0..raws.len() {
                if !visited[v] && raws[u].connected_to(&raws[v]) {
                    visited[v] = true;
                    queue.push(v);
                }
            }
        }
        Self {
            raws,
            safes,
            reachable: queue,
        }
    }

    fn is_empty(&self) -> bool {
        self.reachable.is_empty()
    }

    fn contains_safe(&self, p: Point) -> bool {
        self.reachable.iter().any(|&i| self.safes[i].contains(p))
    }

    /// True if `p` can transition cleanly inside the union of connected monitors (including
    /// traversing a shared portal edge between two connected monitors).
    fn contains_traversable(&self, p: Point, from_idx: usize) -> Option<usize> {
        if self.safes[from_idx].contains(p) {
            return Some(from_idx);
        }
        for &j in &self.reachable {
            if self.safes[j].contains(p) {
                return Some(j);
            }
            if j != from_idx && self.raws[from_idx].connected_to(&self.raws[j]) {
                // Allow stepping across the shared margin strip between two touching monitors.
                let union_x_min = self.safes[from_idx].min_x.min(self.safes[j].min_x);
                let union_x_max = self.safes[from_idx].max_x.max(self.safes[j].max_x);
                let union_y_min = self.safes[from_idx].min_y.min(self.safes[j].min_y);
                let union_y_max = self.safes[from_idx].max_y.max(self.safes[j].max_y);
                let horiz = (self.raws[from_idx].max_x - self.raws[j].min_x).abs() <= EDGE_TOUCH_EPS
                    || (self.raws[j].max_x - self.raws[from_idx].min_x).abs() <= EDGE_TOUCH_EPS;
                if horiz {
                    let y_lo = self.safes[from_idx].min_y.max(self.safes[j].min_y);
                    let y_hi = self.safes[from_idx].max_y.min(self.safes[j].max_y);
                    if p.x >= union_x_min && p.x <= union_x_max && p.y >= y_lo && p.y <= y_hi {
                        return Some(if self.raws[j].contains_half_open(p) { j } else { from_idx });
                    }
                } else {
                    let x_lo = self.safes[from_idx].min_x.max(self.safes[j].min_x);
                    let x_hi = self.safes[from_idx].max_x.min(self.safes[j].max_x);
                    if p.y >= union_y_min && p.y <= union_y_max && p.x >= x_lo && p.x <= x_hi {
                        return Some(if self.raws[j].contains_half_open(p) { j } else { from_idx });
                    }
                }
            }
        }
        None
    }

    fn nearest_index(&self, p: Point) -> Option<usize> {
        self.reachable
            .iter()
            .copied()
            .min_by(|&a, &b| self.safes[a].dist_sq(p).total_cmp(&self.safes[b].dist_sq(p)))
    }

    fn clamp(&self, p: Point) -> Point {
        if let Some(idx) = self.nearest_index(p) {
            self.safes[idx].clamp(p)
        } else {
            p
        }
    }
}

/// Platform-independent grab, toss, bounce and landing physics body (`contracts::Dynamics`).
#[derive(Clone, Debug)]
pub struct Body {
    stage: Stage,
    ground: Point,
    height: f32,
    tilt_rad: f32,
    tilt_vel: f32,
    velocity: Point,
    vz: f32,
    impact: f32,
    dizzy: bool,
    dizzy_timer: f32,
    bounces: u8,
    accum_dt: f32,

    samples: Vec<Sample>,
    last_pointer: Point,
    last_pointer_t: f64,
    last_hold_vx: f32,
    shake_dir: i8,
    shake_reversals: u8,
    last_shake_t: f64,
    initialized: bool,
}

impl Dynamics for Body {
    fn new() -> Self {
        Self {
            stage: Stage::Ground,
            ground: Point::default(),
            height: 0.0,
            tilt_rad: 0.0,
            tilt_vel: 0.0,
            velocity: Point::default(),
            vz: 0.0,
            impact: 0.0,
            dizzy: false,
            dizzy_timer: 0.0,
            bounces: 0,
            accum_dt: 0.0,
            samples: Vec::with_capacity(32),
            last_pointer: Point::default(),
            last_pointer_t: 0.0,
            last_hold_vx: 0.0,
            shake_dir: 0,
            shake_reversals: 0,
            last_shake_t: -1e9,
            initialized: false,
        }
    }

    fn step(&mut self, world: World<'_>, event: Input, prefs: Tuning) -> Motion {
        let scale = sanitize_scale(world.scale);
        let now = if world.now.is_finite() { world.now } else { self.last_pointer_t };
        let pointer = if finite_point(world.pointer) {
            world.pointer
        } else if finite_point(world.center) {
            world.center
        } else {
            self.ground
        };
        if !self.initialized {
            self.ground = if finite_point(world.center) {
                world.center
            } else {
                pointer
            };
            self.initialized = true;
        }

        let power = sanitize_range(prefs.power, 1.0, 0.0, 2.5);
        let sway = sanitize_range(prefs.sway, 1.0, 0.0, 2.5);
        let bounce = sanitize_range(prefs.bounce, 0.30, 0.0, 0.85);

        match event {
            Input::Grab => {
                self.stage = Stage::Held;
                self.height = HELD_LIFT_LOGICAL * scale;
                // Display position is (ground.x, ground.y - height) => zero lag at grab point.
                self.ground = Point {
                    x: pointer.x,
                    y: pointer.y + self.height,
                };
                self.velocity = Point::default();
                self.vz = 0.0;
                self.impact = 0.0;
                self.bounces = 0;
                self.accum_dt = 0.0;
                self.tilt_vel = 0.0;
                self.samples.clear();
                self.push_sample(now, pointer);
                self.last_pointer = pointer;
                self.last_pointer_t = now;
                self.last_hold_vx = 0.0;
                self.shake_dir = 0;
                self.shake_reversals = 0;
            }
            Input::Move => {
                if self.stage == Stage::Held {
                    self.handle_held_move(now, pointer, scale, sway);
                }
            }
            Input::Release => {
                if self.stage == Stage::Held {
                    self.handle_release(now, pointer, scale, power);
                }
            }
            Input::Cancel => {
                let bounds = ConnectedBounds::build(world.areas, world.footprint, self.ground);
                self.ground = if bounds.is_empty() {
                    self.ground
                } else {
                    bounds.clamp(self.ground)
                };
                self.stage = Stage::Ground;
                self.height = 0.0;
                self.velocity = Point::default();
                self.vz = 0.0;
                self.tilt_rad = 0.0;
                self.tilt_vel = 0.0;
                self.impact = 0.0;
                self.dizzy = false;
                self.dizzy_timer = 0.0;
                self.bounces = 0;
                self.accum_dt = 0.0;
                self.samples.clear();
            }
            Input::Tick => {
                let dt = sanitize_tick_dt(world.dt);
                self.step_tick(world, dt, scale, sway, bounce);
            }
        }

        // Enforce strict invariants on every single return.
        self.height = if self.height.is_finite() {
            self.height.max(0.0)
        } else {
            0.0
        };
        self.tilt_rad = if self.tilt_rad.is_finite() {
            self.tilt_rad.clamp(-MAX_TILT_RAD, MAX_TILT_RAD)
        } else {
            0.0
        };
        self.impact = if self.impact.is_finite() {
            self.impact.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if !finite_point(self.ground) {
            self.ground = Point::default();
        }
        if !finite_point(self.velocity) {
            self.velocity = Point::default();
        }
        if !self.vz.is_finite() {
            self.vz = 0.0;
        }

        Motion {
            stage: self.stage,
            ground: self.ground,
            height: self.height,
            tilt_rad: self.tilt_rad,
            velocity: self.velocity,
            vz: self.vz,
            impact: self.impact,
            dizzy: self.dizzy,
        }
    }
}

impl Body {
    /// Returns the number of boundary bounces recorded in the current/last flight.
    pub fn bounces(&self) -> u8 {
        self.bounces
    }

    fn push_sample(&mut self, t: f64, pos: Point) {
        if !t.is_finite() || !finite_point(pos) {
            return;
        }
        if let Some(last) = self.samples.last_mut() {
            if t <= last.t {
                // Identical or non-monotonic timestamp: update latest point in place.
                last.pos = pos;
                return;
            }
        }
        self.samples.push(Sample { t, pos });
        // Keep a bit more than the 100ms window so interpolation at window_start is exact.
        let cutoff = t - (VELOCITY_WINDOW_S + 0.08);
        while self.samples.len() > 2 && self.samples[1].t < cutoff {
            self.samples.remove(0);
        }
    }

    fn handle_held_move(&mut self, now: f64, pointer: Point, scale: f32, sway: f32) {
        // Zero-lag grab point tracking: display_y = ground.y - height == pointer.y.
        self.ground = Point {
            x: pointer.x,
            y: pointer.y + self.height,
        };
        self.push_sample(now, pointer);

        let dt = if now > self.last_pointer_t {
            ((now - self.last_pointer_t) as f32).clamp(1e-4, MAX_CATCHUP_DT)
        } else {
            0.0
        };

        if dt > 0.0 {
            let vx = (pointer.x - self.last_pointer.x) / dt;
            let vy = (pointer.y - self.last_pointer.y) / dt;
            let ax = (vx - self.last_hold_vx) / dt;
            self.velocity = Point { x: vx, y: vy };

            // Drive spring-damped pendulum from horizontal acceleration & drag.
            let target_tilt = (-(ax * SWAY_ACCEL_GAIN + vx * SWAY_VEL_GAIN) / scale) * sway;
            let drive_tilt = target_tilt.clamp(-MAX_TILT_RAD, MAX_TILT_RAD);
            self.advance_sway_spring(drive_tilt, dt);

            // Detect rapid left-right shaking for dizzy flag (never auto-releases!).
            let speed_x = vx.abs() / scale;
            if speed_x >= SHAKE_SPEED_LOGICAL {
                let dir = if vx > 0.0 { 1i8 } else { -1i8 };
                if self.shake_dir != 0 && dir != self.shake_dir {
                    if (now - self.last_shake_t) <= SHAKE_WINDOW_S {
                        self.shake_reversals = self.shake_reversals.saturating_add(1);
                    } else {
                        self.shake_reversals = 1;
                    }
                    self.last_shake_t = now;
                    if self.shake_reversals >= 3 {
                        self.dizzy = true;
                        self.dizzy_timer = DIZZY_HOLD_S;
                    }
                } else if self.shake_dir == 0 {
                    self.last_shake_t = now;
                }
                self.shake_dir = dir;
            } else if (now - self.last_shake_t) > SHAKE_WINDOW_S {
                self.shake_reversals = 0;
            }

            self.last_hold_vx = vx;
            self.last_pointer = pointer;
            self.last_pointer_t = now;
        }
    }

    fn estimate_release_velocity(&mut self, now: f64, pointer: Point) -> Point {
        // Append stationary-release sample at `now` so pausing before release cleanly zeroes velocity.
        self.push_sample(now, pointer);
        if self.samples.len() < 2 {
            return Point::default();
        }
        let newest = *self.samples.last().unwrap();
        let window_start = newest.t - VELOCITY_WINDOW_S;

        // If the pointer stopped moving for nearly the entire window, velocity is zero.
        let mut start_pos = self.samples[0].pos;
        let mut start_t = self.samples[0].t;
        if window_start > self.samples[0].t {
            // Find the segment straddling `window_start` and linearly interpolate position.
            for pair in self.samples.windows(2) {
                let a = pair[0];
                let b = pair[1];
                if b.t >= window_start {
                    let seg_dt = b.t - a.t;
                    if seg_dt > 1e-6 {
                        let u = ((window_start - a.t) / seg_dt).clamp(0.0, 1.0) as f32;
                        start_pos = Point {
                            x: a.pos.x + (b.pos.x - a.pos.x) * u,
                            y: a.pos.y + (b.pos.y - a.pos.y) * u,
                        };
                        start_t = window_start;
                    } else {
                        start_pos = b.pos;
                        start_t = b.t;
                    }
                    break;
                }
            }
        }
        let span = (newest.t - start_t) as f32;
        if !span.is_finite() || span <= 1e-4 {
            return Point::default();
        }
        Point {
            x: (newest.pos.x - start_pos.x) / span,
            y: (newest.pos.y - start_pos.y) / span,
        }
    }

    fn handle_release(&mut self, now: f64, pointer: Point, scale: f32, power: f32) {
        self.ground = Point {
            x: pointer.x,
            y: pointer.y + self.height,
        };
        let raw_v = self.estimate_release_velocity(now, pointer);
        let mut vx = raw_v.x * power;
        let mut vy = raw_v.y * power;
        let max_speed = MAX_THROW_SPEED_LOGICAL * scale;
        let speed = (vx * vx + vy * vy).sqrt();
        if speed > max_speed && speed > 1e-4 {
            let k = max_speed / speed;
            vx *= k;
            vy *= k;
        }
        let capped_speed = (vx * vx + vy * vy).sqrt();
        let stationary_thresh = STATIONARY_SPEED_LOGICAL * scale;

        if capped_speed < stationary_thresh {
            // Stationary drop: fall straight down cleanly.
            self.velocity = Point::default();
            self.vz = 0.0;
        } else {
            self.velocity = Point { x: vx, y: vy };
            // Upward launch arc scales smoothly from slow hop -> medium parabola -> fast far toss.
            let upward_swipe = (-vy).max(0.0) * 0.32;
            let arc = capped_speed * 0.36 + upward_swipe;
            self.vz = arc.clamp(120.0 * scale, MAX_VZ_LOGICAL * scale);
        }

        self.stage = Stage::Flight;
        self.bounces = 0;
        self.impact = 0.0;
        self.accum_dt = 0.0;
        self.samples.clear();
    }

    fn step_tick(&mut self, world: World<'_>, dt: f32, scale: f32, sway: f32, bounce: f32) {
        // Decay dizzy timer outside active shaking.
        if dt > 0.0 && self.dizzy {
            self.dizzy_timer = (self.dizzy_timer - dt).max(0.0);
            if self.dizzy_timer <= 0.0 {
                self.dizzy = false;
            }
        }

        match self.stage {
            Stage::Landed => {
                // `Landed` is emitted exactly once; transition immediately to `Ground` on next tick.
                self.stage = Stage::Ground;
                self.impact = 0.0;
                self.height = 0.0;
                self.vz = 0.0;
                if dt > 0.0 {
                    self.step_ground_relax(dt);
                }
            }
            Stage::Ground => {
                self.height = 0.0;
                self.vz = 0.0;
                self.impact = 0.0;
                if dt > 0.0 {
                    self.step_ground_relax(dt);
                }
            }
            Stage::Held => {
                // Keep sway spring smoothly settling toward 0 when held still.
                if dt > 0.0 {
                    self.accum_dt += dt;
                    while self.accum_dt >= FIXED_DT {
                        self.accum_dt -= FIXED_DT;
                        let target = if sway <= 0.0 { 0.0 } else { 0.0 };
                        self.advance_sway_spring(target, FIXED_DT);
                    }
                }
            }
            Stage::Flight => {
                if dt <= 0.0 {
                    return;
                }
                let bounds = ConnectedBounds::build(world.areas, world.footprint, self.ground);
                let mut cur_area = bounds.nearest_index(self.ground);
                if !bounds.is_empty() && !bounds.contains_safe(self.ground) {
                    self.ground = bounds.clamp(self.ground);
                    cur_area = bounds.nearest_index(self.ground);
                }

                self.accum_dt += dt;
                while self.accum_dt >= FIXED_DT {
                    self.accum_dt -= FIXED_DT;
                    if self.step_flight_substep(&bounds, &mut cur_area, scale, sway, bounce) {
                        // Landed! Stop immediately so caller observes `Stage::Landed` on this tick.
                        self.accum_dt = 0.0;
                        break;
                    }
                }
            }
        }
    }

    fn step_flight_substep(
        &mut self,
        bounds: &ConnectedBounds,
        cur_area: &mut Option<usize>,
        scale: f32,
        sway: f32,
        bounce: f32,
    ) -> bool {
        let drag = (-AIR_DRAG_PER_S * FIXED_DT).exp();
        self.velocity.x *= drag;
        self.velocity.y *= drag;

        self.vz -= GRAVITY_LOGICAL * scale * FIXED_DT;
        self.height += self.vz * FIXED_DT;

        let next = Point {
            x: self.ground.x + self.velocity.x * FIXED_DT,
            y: self.ground.y + self.velocity.y * FIXED_DT,
        };

        if !bounds.is_empty() {
            if let Some(idx) = *cur_area {
                if let Some(new_idx) = bounds.contains_traversable(next, idx) {
                    self.ground = next;
                    *cur_area = Some(new_idx);
                } else {
                    // Collided with outer boundary of connected monitor union.
                    let rect = bounds.safes[idx];
                    let clamped = rect.clamp(next);
                    let hit_x = (next.x - clamped.x).abs() > 1e-4;
                    let hit_y = (next.y - clamped.y).abs() > 1e-4;
                    self.ground = clamped;

                    let low_thresh = LOW_BOUNCE_SPEED_LOGICAL * scale;
                    let mut bounced_this_step = false;
                    if hit_x {
                        if self.velocity.x.abs() >= low_thresh && self.bounces < MAX_BOUNCES {
                            self.velocity.x = -self.velocity.x * bounce;
                            self.velocity.y *= 0.88;
                            bounced_this_step = true;
                            self.tilt_vel += self.velocity.x.signum() * 3.5 * sway;
                        } else {
                            self.velocity.x = 0.0;
                            self.velocity.y *= (-EDGE_SLIDE_DAMP_PER_S * FIXED_DT).exp();
                        }
                    }
                    if hit_y {
                        if self.velocity.y.abs() >= low_thresh && self.bounces < MAX_BOUNCES {
                            self.velocity.y = -self.velocity.y * bounce;
                            self.velocity.x *= 0.88;
                            bounced_this_step = true;
                        } else {
                            self.velocity.y = 0.0;
                            self.velocity.x *= (-EDGE_SLIDE_DAMP_PER_S * FIXED_DT).exp();
                        }
                    }
                    if bounced_this_step {
                        self.bounces = self.bounces.saturating_add(1);
                    }
                }
            } else {
                self.ground = bounds.clamp(next);
                *cur_area = bounds.nearest_index(self.ground);
            }
        } else {
            self.ground = next;
        }

        // Mild in-flight tilt aligned with horizontal velocity.
        let flight_target_tilt = ((self.velocity.x / (MAX_THROW_SPEED_LOGICAL * scale)) * MAX_TILT_RAD * 0.75 * sway)
            .clamp(-MAX_TILT_RAD, MAX_TILT_RAD);
        self.advance_sway_spring(flight_target_tilt, FIXED_DT);

        // Touchdown check!
        if self.height <= 0.0 {
            self.height = 0.0;
            let horiz_speed = (self.velocity.x * self.velocity.x + self.velocity.y * self.velocity.y).sqrt();
            let impact_speed = self.vz.abs() + horiz_speed * 0.45;
            self.impact = (impact_speed / (MAX_IMPACT_SPEED_LOGICAL * scale)).clamp(0.0, 1.0);
            self.vz = 0.0;
            // Residual landing slide velocity damped smoothly on subsequent Ground ticks.
            self.velocity.x *= 0.25;
            self.velocity.y *= 0.25;
            self.stage = Stage::Landed;
            return true;
        }
        false
    }

    fn step_ground_relax(&mut self, dt: f32) {
        let damp = (-GROUND_SLIDE_DAMP_PER_S * dt).exp();
        self.velocity.x *= damp;
        self.velocity.y *= damp;
        if self.velocity.x.abs() < 1.0 {
            self.velocity.x = 0.0;
        }
        if self.velocity.y.abs() < 1.0 {
            self.velocity.y = 0.0;
        }
        self.advance_sway_spring(0.0, dt);
    }

    fn advance_sway_spring(&mut self, target: f32, dt: f32) {
        let sub_dt = dt.min(FIXED_DT);
        let acc = SWAY_SPRING_K * (target - self.tilt_rad) - SWAY_DAMPING * self.tilt_vel;
        self.tilt_vel += acc * sub_dt;
        self.tilt_rad += self.tilt_vel * sub_dt;
        if self.tilt_rad > MAX_TILT_RAD {
            self.tilt_rad = MAX_TILT_RAD;
            if self.tilt_vel > 0.0 {
                self.tilt_vel = 0.0;
            }
        } else if self.tilt_rad < -MAX_TILT_RAD {
            self.tilt_rad = -MAX_TILT_RAD;
            if self.tilt_vel < 0.0 {
                self.tilt_vel = 0.0;
            }
        }
    }
}

#[inline]
fn finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

#[inline]
fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.1 {
        scale.clamp(0.25, 4.0)
    } else {
        1.0
    }
}

#[inline]
fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn sanitize_range(v: f32, default: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

#[inline]
fn sanitize_tick_dt(dt: f32) -> f32 {
    if !dt.is_finite() || dt <= 0.0 || dt > DROP_DT_THRESHOLD {
        0.0
    } else {
        dt.min(MAX_CATCHUP_DT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main_screen() -> [Area; 1] {
        [Area {
            min: Point { x: 0.0, y: 0.0 },
            max: Point { x: 1920.0, y: 1040.0 },
        }]
    }

    fn world_at<'a>(now: f64, dt: f32, pointer: Point, areas: &'a [Area]) -> World<'a> {
        World {
            now,
            dt,
            scale: 1.0,
            center: pointer,
            pointer,
            areas,
            footprint: Point { x: 40.0, y: 40.0 },
            rest: Point { x: 1840.0, y: 960.0 },
        }
    }

    #[test]
    fn refresh_rate_invariance_30_60_120_144_hz() {
        let areas = main_screen();
        let prefs = Tuning::default();
        let mut landing_xs = Vec::new();
        let mut landing_ys = Vec::new();

        for &hz in &[30.0f32, 60.0, 120.0, 144.0] {
            let dt = 1.0 / hz;
            let mut body = Body::new();
            body.step(world_at(0.0, dt, Point { x: 300.0, y: 500.0 }, &areas), Input::Grab, prefs);
            for k in 1..=6 {
                let t = k as f64 * 0.015;
                let p = Point { x: 300.0 + k as f32 * 16.0, y: 500.0 - k as f32 * 4.0 };
                let m = body.step(world_at(t, dt, p, &areas), Input::Move, prefs);
                assert!(m.tilt_rad.abs() <= MAX_TILT_RAD + 1e-5);
                assert!(m.height >= 0.0);
            }
            let rel_t = 0.090;
            let rel_p = Point { x: 396.0, y: 476.0 };
            let m0 = body.step(world_at(rel_t, dt, rel_p, &areas), Input::Release, prefs);
            assert_eq!(m0.stage, Stage::Flight);

            let mut landed_count = 0usize;
            let mut landed_pos = Point::default();
            let mut t = rel_t;
            for _ in 0..((hz * 3.0) as usize) {
                t += dt as f64;
                let m = body.step(world_at(t, dt, rel_p, &areas), Input::Tick, prefs);
                assert!(m.height >= 0.0, "height must stay non-negative");
                assert!(m.tilt_rad.abs() <= MAX_TILT_RAD + 1e-5, "tilt exceeded 35 deg");
                if m.stage == Stage::Landed {
                    landed_count += 1;
                    landed_pos = m.ground;
                    assert!(m.impact > 0.0 && m.impact <= 1.0);
                }
            }
            assert_eq!(landed_count, 1, "Landed must fire exactly once at {hz} Hz");
            landing_xs.push(landed_pos.x);
            landing_ys.push(landed_pos.y);
        }

        let max_dx = landing_xs.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - landing_xs.iter().copied().fold(f32::INFINITY, f32::min);
        let max_dy = landing_ys.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - landing_ys.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(max_dx < 25.0 && max_dy < 25.0, "30/60/120/144 Hz trajectories drifted too far: dx={max_dx}, dy={max_dy}");
    }

    #[test]
    fn identical_timestamps_and_stationary_release_drop_cleanly() {
        let areas = main_screen();
        let prefs = Tuning::default();

        // 1. Identical timestamps: Grab + Move + Release all at t=1.0 -> finite zero velocity drop.
        let mut b1 = Body::new();
        let p = Point { x: 500.0, y: 400.0 };
        b1.step(world_at(1.0, 0.0, p, &areas), Input::Grab, prefs);
        b1.step(world_at(1.0, 0.0, Point { x: 520.0, y: 400.0 }, &areas), Input::Move, prefs);
        let rel = b1.step(world_at(1.0, 0.0, Point { x: 520.0, y: 400.0 }, &areas), Input::Release, prefs);
        assert_eq!(rel.stage, Stage::Flight);
        assert!(rel.velocity.x.is_finite() && rel.velocity.y.is_finite());
        assert_eq!(rel.velocity.x, 0.0);
        assert_eq!(rel.vz, 0.0);

        // 2. Fast swipe then pause 120ms before release -> stationary drop!
        let mut b2 = Body::new();
        b2.step(world_at(0.0, 1.0 / 60.0, Point { x: 200.0, y: 400.0 }, &areas), Input::Grab, prefs);
        b2.step(world_at(0.02, 1.0 / 60.0, Point { x: 350.0, y: 400.0 }, &areas), Input::Move, prefs);
        let held_pos = Point { x: 350.0, y: 400.0 };
        let drop = b2.step(world_at(0.15, 1.0 / 60.0, held_pos, &areas), Input::Release, prefs);
        assert_eq!(drop.stage, Stage::Flight);
        assert_eq!(drop.velocity.x, 0.0);
        assert_eq!(drop.velocity.y, 0.0);
        assert_eq!(drop.vz, 0.0);

        let mut landed = 0usize;
        for i in 1..=120 {
            let m = b2.step(world_at(0.15 + i as f64 / 60.0, 1.0 / 60.0, held_pos, &areas), Input::Tick, prefs);
            assert!(m.height >= 0.0);
            if m.stage == Stage::Landed {
                landed += 1;
                assert!((m.ground.x - held_pos.x).abs() < 1.0, "stationary drop should land straight down");
                assert!(m.impact < 0.35, "stationary drop impact should be gentle: {}", m.impact);
            }
        }
        assert_eq!(landed, 1);
    }

    #[test]
    fn abnormal_dt_and_cancel_are_safe() {
        let areas = main_screen();
        let prefs = Tuning::default();
        let mut body = Body::new();
        let start = Point { x: 600.0, y: 500.0 };
        body.step(world_at(0.0, 0.016, start, &areas), Input::Grab, prefs);
        body.step(world_at(0.02, 0.016, Point { x: 660.0, y: 480.0 }, &areas), Input::Move, prefs);
        let launched = body.step(world_at(0.04, 0.016, Point { x: 720.0, y: 460.0 }, &areas), Input::Release, prefs);

        // Abnormal dt values: NaN, Inf, negative, huge resume-from-sleep gap (5.0s -> dropped).
        for &bad_dt in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 5.0] {
            let m = body.step(world_at(1.0, bad_dt, start, &areas), Input::Tick, prefs);
            assert!(m.ground.x.is_finite() && m.ground.y.is_finite());
            assert!(m.height >= 0.0 && m.height.is_finite());
            assert_eq!(m.ground, launched.ground, "dropped abnormal dt={bad_dt} must not teleport");
        }

        // Cancel during Flight safely returns to Ground with zero velocity/height/tilt.
        let cancelled = body.step(world_at(1.1, 0.016, start, &areas), Input::Cancel, prefs);
        assert_eq!(cancelled.stage, Stage::Ground);
        assert_eq!(cancelled.height, 0.0);
        assert_eq!(cancelled.velocity, Point::default());
        assert_eq!(cancelled.vz, 0.0);
        assert_eq!(cancelled.tilt_rad, 0.0);
        assert!(!cancelled.dizzy);
    }

    #[test]
    fn tilt_clamped_to_35_deg_and_shake_sets_dizzy_without_auto_release() {
        let areas = main_screen();
        let prefs = Tuning { power: 1.0, sway: 2.0, bounce: 0.30 };
        let mut body = Body::new();
        body.step(world_at(0.0, 0.016, Point { x: 500.0, y: 500.0 }, &areas), Input::Grab, prefs);

        let mut saw_dizzy = false;
        for i in 1..=20 {
            let x = if i % 2 == 0 { 850.0 } else { 150.0 };
            let m = body.step(world_at(i as f64 * 0.04, 0.04, Point { x, y: 500.0 }, &areas), Input::Move, prefs);
            assert_eq!(m.stage, Stage::Held, "rapid shaking must never auto-release");
            assert!(
                m.tilt_rad.abs() <= MAX_TILT_RAD + 1e-5,
                "tilt exceeded 35 degrees: {}",
                m.tilt_rad.to_degrees()
            );
            if m.dizzy {
                saw_dizzy = true;
            }
        }
        assert!(saw_dizzy, "violent left-right shaking should set dizzy=true");
    }

    #[test]
    fn disconnected_monitor_gap_negative_coords_and_two_bounce_cap() {
        // Narrow negative-coordinate screen + disconnected second screen across a 500px gap.
        let areas = [
            Area {
                min: Point { x: -400.0, y: -300.0 },
                max: Point { x: 0.0, y: 300.0 },
            },
            Area {
                min: Point { x: 500.0, y: -300.0 },
                max: Point { x: 1500.0, y: 300.0 },
            },
        ];
        let fp = Point { x: 30.0, y: 30.0 };
        let prefs = Tuning { power: 2.0, sway: 1.0, bounce: 0.65 };
        let mut body = Body::new();

        let mk = |t: f64, dt: f32, p: Point| World {
            now: t,
            dt,
            scale: 1.0,
            center: p,
            pointer: p,
            areas: &areas,
            footprint: fp,
            rest: Point { x: -200.0, y: 0.0 },
        };

        body.step(mk(0.0, 1.0 / 120.0, Point { x: -300.0, y: 0.0 }), Input::Grab, prefs);
        body.step(mk(0.02, 1.0 / 120.0, Point { x: -200.0, y: -40.0 }), Input::Move, prefs);
        body.step(mk(0.04, 1.0 / 120.0, Point { x: -100.0, y: -80.0 }), Input::Release, prefs);

        let mut landed_count = 0usize;
        for i in 1..=360 {
            let m = body.step(mk(0.04 + i as f64 / 120.0, 1.0 / 120.0, Point { x: -100.0, y: -80.0 }), Input::Tick, prefs);
            assert!(m.height >= 0.0);
            assert!(
                m.ground.x >= -400.0 + fp.x - 0.01 && m.ground.x <= -1.0 - fp.x + 0.01,
                "must never cross disconnected monitor gap: {:?}",
                m.ground
            );
            assert!(
                m.ground.y >= -300.0 + fp.y - 0.01 && m.ground.y <= 299.0 - fp.y + 0.01,
                "must stay inside negative monitor Y bounds: {:?}",
                m.ground
            );
            if m.stage == Stage::Landed {
                landed_count += 1;
            }
        }
        assert!(body.bounces() <= MAX_BOUNCES, "bounces exceeded cap of 2: {}", body.bounces());
        assert_eq!(landed_count, 1, "Landed event must occur exactly once");
    }
}
