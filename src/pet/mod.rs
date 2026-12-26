//! Lightweight autonomous desktop pet engine:
//! lively walking, running, random cute demo actions, short idle breathers (1-3s),
//! and natural periodic napping (~every 1-2 min when enabled).
#![allow(dead_code)]

use crate::clips::ClipId;

const EDGE_TOUCH_EPS: f32 = 2.0;
const ARRIVE_EPS_LOGICAL: f32 = 16.0;

const DEMO_CLIPS: [ClipId; 8] = [
    ClipId::Stretch,
    ClipId::Roll,
    ClipId::Purr360,
    ClipId::Meow,
    ClipId::PawLeft,
    ClipId::PawRight,
    ClipId::PawBoth,
    ClipId::Sit,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub min: Point,
    pub max: Point,
}

#[derive(Clone, Copy, Debug)]
pub struct Intent {
    pub target: Point,
    pub clip: ClipId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Walk,
    Run,
    Demo,
    SeekNap,
    LieDown,
    Sleep,
    Wake,
    Stretch,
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
        if !finite_point(area.min) || !finite_point(area.max) {
            return None;
        }
        let raw_min_x = area.min.x.min(area.max.x);
        let raw_max_x = area.min.x.max(area.max.x);
        let raw_min_y = area.min.y.min(area.max.y);
        let raw_max_y = area.min.y.max(area.max.y);
        if raw_max_x <= raw_min_x || raw_max_y <= raw_min_y {
            return None;
        }
        let excl_max_x = (raw_max_x - 1.0).max(raw_min_x);
        let excl_max_y = (raw_max_y - 1.0).max(raw_min_y);
        let fp_x = footprint.x.max(0.0);
        let fp_y = footprint.y.max(0.0);
        let (min_x, max_x) = if raw_min_x + fp_x <= excl_max_x - fp_x {
            (raw_min_x + fp_x, excl_max_x - fp_x)
        } else {
            let cx = 0.5 * (raw_min_x + excl_max_x);
            (cx, cx)
        };
        let (min_y, max_y) = if raw_min_y + fp_y <= excl_max_y - fp_y {
            (raw_min_y + fp_y, excl_max_y - fp_y)
        } else {
            let cy = 0.5 * (raw_min_y + excl_max_y);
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

    fn dist_sq(&self, p: Point) -> f32 {
        let c = self.clamp(p);
        let dx = p.x - c.x;
        let dy = p.y - c.y;
        dx * dx + dy * dy
    }

    fn sample(&self, rng: &mut Rng) -> Point {
        Point {
            x: rng.range(self.min_x, self.max_x),
            y: rng.range(self.min_y, self.max_y),
        }
    }

    fn sample_edge(&self, rng: &mut Rng) -> Point {
        let bx = ((self.max_x - self.min_x) * 0.12).min(48.0);
        let by = ((self.max_y - self.min_y) * 0.12).min(48.0);
        match rng.index(4) {
            0 => Point {
                x: rng.range(self.min_x, self.max_x),
                y: rng.range(self.max_y - by, self.max_y),
            },
            1 => Point {
                x: rng.range(self.min_x, self.min_x + bx),
                y: rng.range(self.min_y, self.max_y),
            },
            2 => Point {
                x: rng.range(self.max_x - bx, self.max_x),
                y: rng.range(self.min_y, self.max_y),
            },
            _ => Point {
                x: self.max_x,
                y: self.max_y,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
        if s == 0 {
            s = 0xD1B5_4A32_D192_ED03;
        }
        let mut r = Self { state: s };
        let _ = r.next_u64();
        let _ = r.next_u64();
        r
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / ((1u32 << 24) as f32))
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        if hi <= lo {
            lo
        } else {
            lo + (hi - lo) * self.f32()
        }
    }

    fn index(&mut self, len: usize) -> usize {
        if len <= 1 {
            0
        } else {
            (self.next_u64() as usize) % len
        }
    }
}

pub struct PetBrain {
    rng: Rng,
    phase: Phase,
    last_phase: Phase,
    clip: ClipId,
    hold_s: f32,
    goal: Point,
    awake_s: f32,
    nap_due_s: f32,
    last_demo_idx: usize,
    initialized: bool,
}

impl PetBrain {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let nap_due_s = rng.range(60.0, 120.0);
        Self {
            rng,
            phase: Phase::Idle,
            last_phase: Phase::Idle,
            clip: ClipId::Idle,
            hold_s: 0.0,
            goal: Point::default(),
            awake_s: 0.0,
            nap_due_s,
            last_demo_idx: usize::MAX,
            initialized: false,
        }
    }

    pub fn is_sleeping(&self) -> bool {
        matches!(self.phase, Phase::LieDown | Phase::Sleep)
    }

    pub fn interrupt(&mut self, at: Point) {
        self.phase = Phase::Idle;
        self.clip = ClipId::Idle;
        self.hold_s = 0.8;
        self.goal = at;
    }

    pub fn wake_if_sleeping(&mut self, at: Point) -> bool {
        if self.is_sleeping() {
            self.phase = Phase::Wake;
            self.clip = ClipId::Wake;
            self.hold_s = ClipId::Wake.duration();
            self.goal = at;
            self.awake_s = 0.0;
            self.nap_due_s = self.rng.range(60.0, 120.0);
            true
        } else {
            false
        }
    }

    pub fn step(
        &mut self,
        center: Point,
        areas: &[Area],
        footprint: Point,
        scale: f32,
        dt: f32,
        nap_enabled: bool,
    ) -> Intent {
        let dt = if dt.is_finite() && dt > 0.0 {
            dt.min(2.0)
        } else {
            0.0
        };
        let scale = if scale.is_finite() && scale > 0.1 {
            scale.clamp(0.25, 4.0)
        } else {
            1.0
        };

        let rects = reachable_rects(areas, footprint, center);
        let safe_cur = clamp_rects(&rects, center);
        if !self.initialized {
            self.goal = safe_cur;
            self.initialized = true;
        }

        // If user turned natural napping off while sleeping, wake up cleanly.
        if !nap_enabled && matches!(self.phase, Phase::SeekNap | Phase::LieDown | Phase::Sleep) {
            self.phase = Phase::Wake;
            self.clip = ClipId::Wake;
            self.hold_s = ClipId::Wake.duration();
            self.goal = safe_cur;
        }

        if !self.is_sleeping() {
            self.awake_s += dt;
        }

        self.hold_s = (self.hold_s - dt).max(0.0);
        self.goal = clamp_rects(&rects, self.goal);
        let arrived = dist(safe_cur, self.goal) <= ARRIVE_EPS_LOGICAL * scale;

        match self.phase {
            Phase::SeekNap if arrived || self.hold_s <= 0.0 => {
                self.enter(Phase::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), safe_cur);
            }
            Phase::LieDown if self.hold_s <= 0.0 => {
                let dur = self.rng.range(25.0, 60.0);
                self.enter(Phase::Sleep, ClipId::Sleep, dur, safe_cur);
            }
            Phase::Sleep if self.hold_s <= 0.0 => {
                self.awake_s = 0.0;
                self.nap_due_s = self.rng.range(60.0, 120.0);
                self.enter(Phase::Wake, ClipId::Wake, ClipId::Wake.duration(), safe_cur);
            }
            Phase::Wake if self.hold_s <= 0.0 => {
                self.enter(Phase::Stretch, ClipId::Stretch, 2.2, safe_cur);
            }
            Phase::Walk | Phase::Run if arrived || self.hold_s <= 0.0 => {
                self.choose_next(safe_cur, &rects, scale, nap_enabled);
            }
            _ if self.hold_s <= 0.0 => {
                self.choose_next(safe_cur, &rects, scale, nap_enabled);
            }
            _ => {}
        }

        Intent {
            target: clamp_rects(&rects, self.goal),
            clip: self.clip,
        }
    }

    fn enter(&mut self, phase: Phase, clip: ClipId, hold_s: f32, goal: Point) {
        if self.phase != phase {
            self.last_phase = self.phase;
        }
        self.phase = phase;
        self.clip = clip;
        self.hold_s = hold_s.max(0.0);
        self.goal = goal;
    }

    fn choose_next(&mut self, cur: Point, rects: &[SafeRect], scale: f32, nap_enabled: bool) {
        // 1. Natural nap every ~1-2 minutes of active roaming/demos when enabled.
        if nap_enabled && self.awake_s >= self.nap_due_s && !matches!(self.last_phase, Phase::Sleep | Phase::Wake) {
            if let Some(spot) = sample_edge_rect(&mut self.rng, rects) {
                if dist(cur, spot) > ARRIVE_EPS_LOGICAL * scale * 2.0 {
                    self.enter(Phase::SeekNap, ClipId::Walk, 6.0, spot);
                } else {
                    self.enter(Phase::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), cur);
                }
            } else {
                self.enter(Phase::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), cur);
            }
            return;
        }

        // 2. Keep the cat lively! Only ~15% short idle (1-3s), ~55% Walk/Run, ~30% random cute demos.
        let r = self.rng.f32();
        if rects.is_empty() || (r < 0.15 && self.phase != Phase::Idle) {
            let dur = self.rng.range(1.0, 3.0);
            self.enter(Phase::Idle, ClipId::Idle, dur, cur);
        } else if r < 0.45 && self.phase != Phase::Demo {
            let mut idx = self.rng.index(DEMO_CLIPS.len());
            if idx == self.last_demo_idx {
                idx = (idx + 1) % DEMO_CLIPS.len();
            }
            self.last_demo_idx = idx;
            let clip = DEMO_CLIPS[idx];
            let dur = match clip {
                ClipId::Sit => self.rng.range(2.2, 4.2),
                ClipId::Roll => 1.5,
                ClipId::Stretch => 2.2,
                ClipId::Purr360 => 2.2,
                _ => clip.duration().max(0.9),
            };
            self.enter(Phase::Demo, clip, dur, cur);
        } else {
            let target = sample_roam_point(&mut self.rng, rects, cur).unwrap_or(cur);
            if self.rng.f32() < 0.42 {
                let dur = self.rng.range(2.2, 5.0);
                self.enter(Phase::Run, ClipId::Run, dur, target);
            } else {
                let dur = self.rng.range(3.0, 8.0);
                self.enter(Phase::Walk, ClipId::Walk, dur, target);
            }
        }
    }
}

pub fn clamp_point_to_areas(p: Point, areas: &[Area], footprint: Point) -> Point {
    let rects = reachable_rects(areas, footprint, p);
    clamp_rects(&rects, p)
}

fn reachable_rects(areas: &[Area], footprint: Point, center: Point) -> Vec<SafeRect> {
    let mut raws = Vec::with_capacity(areas.len());
    let mut safes = Vec::with_capacity(areas.len());
    for &a in areas {
        if let Some(s) = SafeRect::from_area(a, footprint) {
            raws.push((
                a.min.x.min(a.max.x),
                a.min.y.min(a.max.y),
                a.min.x.max(a.max.x),
                a.min.y.max(a.max.y),
            ));
            safes.push(s);
        }
    }
    if safes.is_empty() {
        return safes;
    }
    let start = raws
        .iter()
        .position(|&(x0, y0, x1, y1)| center.x >= x0 && center.x < x1 && center.y >= y0 && center.y < y1)
        .unwrap_or_else(|| {
            safes
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.dist_sq(center).total_cmp(&b.dist_sq(center)))
                .map(|(i, _)| i)
                .unwrap_or(0)
        });

    let mut visited = vec![false; safes.len()];
    let mut queue = vec![start];
    visited[start] = true;
    let mut head = 0usize;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        let (ax0, ay0, ax1, ay1) = raws[u];
        for v in 0..raws.len() {
            if visited[v] {
                continue;
            }
            let (bx0, by0, bx1, by1) = raws[v];
            let ox = ax1.min(bx1) - ax0.max(bx0);
            let oy = ay1.min(by1) - ay0.max(by0);
            let ht = (ax1 - bx0).abs() <= EDGE_TOUCH_EPS || (bx1 - ax0).abs() <= EDGE_TOUCH_EPS;
            let vt = (ay1 - by0).abs() <= EDGE_TOUCH_EPS || (by1 - ay0).abs() <= EDGE_TOUCH_EPS;
            if (ox > 0.0 && oy > 0.0) || (ht && oy >= 2.0) || (vt && ox >= 2.0) {
                visited[v] = true;
                queue.push(v);
            }
        }
    }
    queue.into_iter().map(|i| safes[i]).collect()
}

fn clamp_rects(rects: &[SafeRect], p: Point) -> Point {
    if rects.is_empty() {
        return if finite_point(p) { p } else { Point::default() };
    }
    let mut best = rects[0].clamp(p);
    let mut best_d = dist_sq(p, best);
    for r in &rects[1..] {
        let c = r.clamp(p);
        let d = dist_sq(p, c);
        if d < best_d {
            best_d = d;
            best = c;
        }
    }
    best
}

fn sample_roam_point(rng: &mut Rng, rects: &[SafeRect], cur: Point) -> Option<Point> {
    if rects.is_empty() {
        return None;
    }
    let mut best = rects[rng.index(rects.len())].sample(rng);
    let mut best_d = dist(cur, best);
    for _ in 0..4 {
        let cand = rects[rng.index(rects.len())].sample(rng);
        let d = dist(cur, cand);
        if d > best_d && d < 650.0 {
            best_d = d;
            best = cand;
        }
    }
    Some(best)
}

fn sample_edge_rect(rng: &mut Rng, rects: &[SafeRect]) -> Option<Point> {
    if rects.is_empty() {
        return None;
    }
    Some(rects[rng.index(rects.len())].sample_edge(rng))
}

#[inline]
fn finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

#[inline]
fn dist_sq(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

#[inline]
fn dist(a: Point, b: Point) -> f32 {
    dist_sq(a, b).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_screen() -> [Area; 1] {
        [Area {
            min: Point { x: 0.0, y: 0.0 },
            max: Point { x: 1920.0, y: 1040.0 },
        }]
    }

    fn move_pos(cur: Point, target: Point, clip: ClipId, dt: f32) -> Point {
        let spd = match clip {
            ClipId::Run => 300.0,
            ClipId::Walk => 140.0,
            _ => 0.0,
        };
        if spd <= 0.0 {
            return cur;
        }
        let d = dist(cur, target);
        let s = spd * dt;
        if d <= s || d < 1e-4 {
            target
        } else {
            Point {
                x: cur.x + (target.x - cur.x) * (s / d),
                y: cur.y + (target.y - cur.y) * (s / d),
            }
        }
    }

    #[test]
    fn lively_roaming_and_natural_napping_within_two_minutes() {
        let areas = single_screen();
        let fp = Point { x: 40.0, y: 40.0 };
        let mut brain = PetBrain::new(42);
        let mut pos = Point { x: 600.0, y: 500.0 };
        let mut idle_ticks = 0usize;
        let mut active_ticks = 0usize;
        let mut saw_nap = false;

        for _ in 0..800 {
            // 200 seconds at 0.25s steps
            let intent = brain.step(pos, &areas, fp, 1.0, 0.25, true);
            if matches!(intent.clip, ClipId::LieDown | ClipId::Sleep) {
                saw_nap = true;
            } else if intent.clip == ClipId::Idle {
                idle_ticks += 1;
            } else {
                active_ticks += 1;
            }
            pos = move_pos(pos, intent.target, intent.clip, 0.25);
        }
        assert!(saw_nap, "pet with natural nap enabled should nap within ~2 minutes");
        let active_share = active_ticks as f32 / (active_ticks + idle_ticks).max(1) as f32;
        assert!(
            active_share > 0.65,
            "pet should stay mostly active instead of standing idle: active_share={active_share:.2}"
        );
    }

    #[test]
    fn nap_disabled_never_sleeps() {
        let areas = single_screen();
        let fp = Point { x: 40.0, y: 40.0 };
        let mut brain = PetBrain::new(99);
        let mut pos = Point { x: 600.0, y: 500.0 };
        for _ in 0..1600 {
            let intent = brain.step(pos, &areas, fp, 1.0, 0.25, false);
            assert!(!matches!(intent.clip, ClipId::LieDown | ClipId::Sleep));
            pos = move_pos(pos, intent.target, intent.clip, 0.25);
        }
    }

    #[test]
    fn disconnected_monitor_gap_and_negative_coords_stay_safe() {
        let areas = [
            Area {
                min: Point { x: -1920.0, y: -200.0 },
                max: Point { x: 0.0, y: 880.0 },
            },
            Area {
                min: Point { x: 500.0, y: 0.0 },
                max: Point { x: 2420.0, y: 1040.0 },
            },
        ];
        let fp = Point { x: 40.0, y: 40.0 };
        let mut brain = PetBrain::new(7);
        let mut pos = Point { x: -900.0, y: 300.0 };
        for _ in 0..400 {
            let intent = brain.step(pos, &areas, fp, 1.0, 0.25, true);
            assert!(intent.target.x >= -1920.0 + 39.0 && intent.target.x <= -40.0);
            pos = move_pos(pos, intent.target, intent.clip, 0.25);
        }
    }
}
