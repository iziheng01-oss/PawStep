//! AG-01: Autonomous desktop pet behavior (`Brain` implementing `contracts::Behavior`).
#![allow(dead_code)]

use crate::clips::ClipId;
use crate::contracts::{Area, Behavior, Character, Intent, Point, Stimulus, World};

const EDGE_TOUCH_EPS: f32 = 2.0;
const PORTAL_OVERLAP_MIN: f32 = 2.0;
const ARRIVE_EPS_LOGICAL: f32 = 16.0;
const AVOID_RADIUS_LOGICAL: f32 = 175.0;
const SOCIAL_APPROACH_MAX_LOGICAL: f32 = 520.0;
const SOCIAL_PAW_DIST_LOGICAL: f32 = 58.0;
const AFFECTION_TAU_S: f32 = 95.0;
const WARINESS_TAU_S: f32 = 65.0;
const WORK_HEAT_TAU_S: f32 = 6.0;
const TOSS_STREAK_WINDOW_S: f64 = 30.0;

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
        // Warm up two rounds so low-entropy seeds (0, 1, 2) diverge immediately.
        let _ = r.next_u64();
        let _ = r.next_u64();
        r
    }

    fn next_u64(&mut self) -> u64 {
        // SplitMix64: fast, deterministic, zero-allocation, full 64-bit period.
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

    fn chance(&mut self, p: f32) -> bool {
        self.f32() < p.clamp(0.0, 1.0)
    }

    fn index(&mut self, len: usize) -> usize {
        if len <= 1 {
            0
        } else {
            (self.next_u64() as usize) % len
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Activity {
    Idle,
    Sit,
    Observe,
    Walk,
    Run,
    Roll,
    SocialApproach,
    SocialPaw,
    SocialLeave,
    Avoid,
    Retreat,
    SeekRest,
    LieDown,
    Sleep,
    Wake,
    Stretch,
    ReactTap,
    ReactPet,
    ReactPlaced,
    ReactStartle,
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
        let w = raw_max_x - raw_min_x;
        let h = raw_max_y - raw_min_y;
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        // Areas are half-open [min, max); stay strictly inside right/bottom edge.
        let excl_max_x = (raw_max_x - 1.0).max(raw_min_x);
        let excl_max_y = (raw_max_y - 1.0).max(raw_min_y);
        let fp_x = sanitize_non_neg(footprint.x);
        let fp_y = sanitize_non_neg(footprint.y);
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

    fn contains(&self, p: Point) -> bool {
        p.x >= self.min_x && p.x <= self.max_x && p.y >= self.min_y && p.y <= self.max_y
    }

    fn dist_sq(&self, p: Point) -> f32 {
        let c = self.clamp(p);
        dist_sq(p, c)
    }

    fn center(&self) -> Point {
        Point {
            x: 0.5 * (self.min_x + self.max_x),
            y: 0.5 * (self.min_y + self.max_y),
        }
    }

    fn sample(&self, rng: &mut Rng) -> Point {
        Point {
            x: rng.range(self.min_x, self.max_x),
            y: rng.range(self.min_y, self.max_y),
        }
    }

    fn sample_edge_or_corner(&self, rng: &mut Rng) -> Point {
        let edge_band_x = ((self.max_x - self.min_x) * 0.12).min(48.0);
        let edge_band_y = ((self.max_y - self.min_y) * 0.12).min(48.0);
        match rng.index(8) {
            0 => Point { x: self.min_x, y: self.min_y },
            1 => Point { x: self.max_x, y: self.min_y },
            2 => Point { x: self.min_x, y: self.max_y },
            3 => Point { x: self.max_x, y: self.max_y },
            4 => Point {
                x: rng.range(self.min_x, self.max_x),
                y: rng.range(self.max_y - edge_band_y, self.max_y),
            },
            5 => Point {
                x: rng.range(self.min_x, self.max_x),
                y: rng.range(self.min_y, self.min_y + edge_band_y),
            },
            6 => Point {
                x: rng.range(self.min_x, self.min_x + edge_band_x),
                y: rng.range(self.min_y, self.max_y),
            },
            _ => Point {
                x: rng.range(self.max_x - edge_band_x, self.max_x),
                y: rng.range(self.min_y, self.max_y),
            },
        }
    }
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
struct AreaNode {
    raw: RawRect,
    safe: SafeRect,
}

#[derive(Clone, Debug)]
struct WorkspaceNav {
    nodes: Vec<AreaNode>,
    reachable: Vec<usize>,
    current_idx: Option<usize>,
}

impl WorkspaceNav {
    fn build(areas: &[Area], footprint: Point, center: Point) -> Self {
        let mut nodes = Vec::with_capacity(areas.len());
        for &a in areas {
            if let (Some(raw), Some(safe)) = (RawRect::from_area(a), SafeRect::from_area(a, footprint)) {
                nodes.push(AreaNode { raw, safe });
            }
        }
        if nodes.is_empty() {
            return Self {
                nodes,
                reachable: Vec::new(),
                current_idx: None,
            };
        }
        let current_idx = nodes
            .iter()
            .position(|n| n.raw.contains_half_open(center))
            .unwrap_or_else(|| {
                nodes
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        a.safe
                            .dist_sq(center)
                            .total_cmp(&b.safe.dist_sq(center))
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        let mut visited = vec![false; nodes.len()];
        let mut queue = Vec::with_capacity(nodes.len());
        visited[current_idx] = true;
        queue.push(current_idx);
        let mut head = 0usize;
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            for v in 0..nodes.len() {
                if !visited[v] && nodes[u].raw.connected_to(&nodes[v].raw) {
                    visited[v] = true;
                    queue.push(v);
                }
            }
        }
        Self {
            nodes,
            reachable: queue,
            current_idx: Some(current_idx),
        }
    }

    fn is_empty(&self) -> bool {
        self.reachable.is_empty()
    }

    fn contains_reachable(&self, p: Point) -> bool {
        self.reachable
            .iter()
            .any(|&idx| self.nodes[idx].safe.contains(p))
    }

    fn clamp_to_reachable(&self, p: Point) -> Option<Point> {
        if self.reachable.is_empty() {
            return None;
        }
        let mut best = self.nodes[self.reachable[0]].safe.clamp(p);
        let mut best_d = dist_sq(p, best);
        for &idx in &self.reachable[1..] {
            let cand = self.nodes[idx].safe.clamp(p);
            let d = dist_sq(p, cand);
            if d < best_d {
                best_d = d;
                best = cand;
            }
        }
        Some(best)
    }

    fn index_for_point(&self, p: Point) -> Option<usize> {
        self.reachable
            .iter()
            .copied()
            .find(|&idx| self.nodes[idx].safe.contains(p))
            .or_else(|| {
                self.reachable
                    .iter()
                    .copied()
                    .min_by(|&a, &b| {
                        self.nodes[a]
                            .safe
                            .dist_sq(p)
                            .total_cmp(&self.nodes[b].safe.dist_sq(p))
                    })
            })
    }

    /// Returns an immediate movement waypoint toward `goal` that stays strictly inside the
    /// connected union of reachable monitors and never cuts across a virtual desktop void.
    fn step_waypoint(&self, from: Point, goal: Point) -> Option<Point> {
        let start_idx = self.current_idx?;
        let clamped_goal = self.clamp_to_reachable(goal)?;
        let goal_idx = self.index_for_point(clamped_goal)?;
        if start_idx == goal_idx {
            return Some(clamped_goal);
        }
        // Shortest path in monitor connectivity graph from start_idx to goal_idx.
        let n = self.nodes.len();
        let mut parent = vec![usize::MAX; n];
        let mut visited = vec![false; n];
        let mut queue = Vec::with_capacity(n);
        visited[start_idx] = true;
        queue.push(start_idx);
        let mut head = 0usize;
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            if u == goal_idx {
                break;
            }
            for &v in &self.reachable {
                if !visited[v] && self.nodes[u].raw.connected_to(&self.nodes[v].raw) {
                    visited[v] = true;
                    parent[v] = u;
                    queue.push(v);
                }
            }
        }
        if !visited[goal_idx] {
            return Some(self.nodes[start_idx].safe.clamp(from));
        }
        // Backtrack to find the first hop neighbor after start_idx.
        let mut next_hop = goal_idx;
        while parent[next_hop] != usize::MAX && parent[next_hop] != start_idx {
            next_hop = parent[next_hop];
        }
        let a = &self.nodes[start_idx];
        let b = &self.nodes[next_hop];
        let portal = portal_point(a, b, from, clamped_goal);
        if dist_sq(from, portal) <= (ARRIVE_EPS_LOGICAL * 1.5).powi(2) {
            // Close enough to the shared border: step into the next monitor safely.
            Some(b.safe.clamp(clamped_goal))
        } else {
            Some(portal)
        }
    }

    fn sample_roam_target(&self, rng: &mut Rng, from: Point, avoid_zone: Option<(Point, f32)>) -> Option<Point> {
        if self.reachable.is_empty() {
            return None;
        }
        let mut best: Option<Point> = None;
        let mut best_score = f32::NEG_INFINITY;
        for _ in 0..8 {
            let idx = self.reachable[rng.index(self.reachable.len())];
            let cand = self.nodes[idx].safe.sample(rng);
            let d_from = dist(from, cand);
            let mut score = d_from.min(420.0);
            if let Some((focus, rad)) = avoid_zone {
                let d_work = dist(focus, cand);
                if d_work < rad {
                    score -= (rad - d_work) * 6.0;
                } else {
                    score += (d_work - rad).min(240.0) * 0.5;
                }
            }
            if score > best_score {
                best_score = score;
                best = Some(cand);
            }
        }
        best
    }

    fn pick_escape_target(&self, rng: &mut Rng, from: Point, away_from: Point, min_dist: f32) -> Option<Point> {
        if self.reachable.is_empty() {
            return None;
        }
        let mut best = None;
        let mut best_dist = -1.0f32;
        // Try both corners/edges and random samples across reachable monitors.
        for &idx in &self.reachable {
            let s = self.nodes[idx].safe;
            let corners = [
                Point { x: s.min_x, y: s.min_y },
                Point { x: s.max_x, y: s.min_y },
                Point { x: s.min_x, y: s.max_y },
                Point { x: s.max_x, y: s.max_y },
                s.center(),
            ];
            for c in corners {
                let d = dist(c, away_from);
                if d > best_dist {
                    best_dist = d;
                    best = Some(c);
                }
            }
        }
        // Prefer a point that is comfortably beyond `min_dist` without traveling excessively far.
        let mut refined = best;
        let mut refined_score = f32::NEG_INFINITY;
        for _ in 0..10 {
            let idx = self.reachable[rng.index(self.reachable.len())];
            let cand = if rng.chance(0.55) {
                self.nodes[idx].safe.sample_edge_or_corner(rng)
            } else {
                self.nodes[idx].safe.sample(rng)
            };
            let d_away = dist(cand, away_from);
            let d_move = dist(cand, from);
            let clearance = if d_away >= min_dist {
                min_dist + (d_away - min_dist).min(220.0) * 0.4
            } else {
                d_away - (min_dist - d_away) * 3.0
            };
            let score = clearance - d_move * 0.25;
            if score > refined_score {
                refined_score = score;
                refined = Some(cand);
            }
        }
        refined.or(best)
    }

    fn pick_rest_target(&self, rng: &mut Rng, preferred_rest: Point) -> Option<Point> {
        if self.reachable.is_empty() {
            return None;
        }
        if finite_point(preferred_rest) && self.contains_reachable(preferred_rest) && rng.chance(0.5) {
            return Some(preferred_rest);
        }
        if finite_point(preferred_rest) && rng.chance(0.35) {
            if let Some(clamped) = self.clamp_to_reachable(preferred_rest) {
                return Some(clamped);
            }
        }
        let idx = self.reachable[rng.index(self.reachable.len())];
        Some(self.nodes[idx].safe.sample_edge_or_corner(rng))
    }
}

fn portal_point(a: &AreaNode, b: &AreaNode, from: Point, goal: Point) -> Point {
    let overlap_x_lo = a.raw.min_x.max(b.raw.min_x);
    let overlap_x_hi = a.raw.max_x.min(b.raw.max_x);
    let overlap_y_lo = a.raw.min_y.max(b.raw.min_y);
    let overlap_y_hi = a.raw.max_y.min(b.raw.max_y);

    let mid = Point {
        x: 0.5 * (from.x + goal.x),
        y: 0.5 * (from.y + goal.y),
    };

    if (a.raw.max_x - b.raw.min_x).abs() <= EDGE_TOUCH_EPS
        || (b.raw.max_x - a.raw.min_x).abs() <= EDGE_TOUCH_EPS
    {
        let y_lo = overlap_y_lo.max(a.safe.min_y).max(b.safe.min_y);
        let y_hi = overlap_y_hi.min(a.safe.max_y).min(b.safe.max_y);
        let py = if y_lo <= y_hi {
            mid.y.clamp(y_lo, y_hi)
        } else {
            a.safe.clamp(Point { x: a.safe.max_x, y: 0.5 * (overlap_y_lo + overlap_y_hi) }).y
        };
        let px = if a.raw.max_x <= b.raw.min_x + EDGE_TOUCH_EPS {
            a.safe.max_x
        } else {
            a.safe.min_x
        };
        a.safe.clamp(Point { x: px, y: py })
    } else {
        let x_lo = overlap_x_lo.max(a.safe.min_x).max(b.safe.min_x);
        let x_hi = overlap_x_hi.min(a.safe.max_x).min(b.safe.max_x);
        let px = if x_lo <= x_hi {
            mid.x.clamp(x_lo, x_hi)
        } else {
            a.safe.clamp(Point { x: 0.5 * (overlap_x_lo + overlap_x_hi), y: a.safe.max_y }).x
        };
        let py = if a.raw.max_y <= b.raw.min_y + EDGE_TOUCH_EPS {
            a.safe.max_y
        } else {
            a.safe.min_y
        };
        a.safe.clamp(Point { x: px, y: py })
    }
}

#[derive(Clone, Copy, Debug)]
struct Profile {
    idle_lo: f32,
    idle_hi: f32,
    walk_lo: f32,
    walk_hi: f32,
    run_prob: f32,
    sleep_lo: f32,
    sleep_hi: f32,
    cooldown_lo: f32,
    cooldown_hi: f32,
    stationary_bias: f32,
    sleep_urge: f32,
    curiosity_bias: f32,
}

impl Profile {
    fn from_prefs(prefs: Character) -> Self {
        let act = (prefs.activity.min(100) as f32) / 100.0;
        let cur = (prefs.curiosity.min(100) as f32) / 100.0;
        let slp = (prefs.sleepy.min(100) as f32) / 100.0;

        if prefs.lively {
            // Spec lively table: idle 3-12s, walk 4-12s, run 35%, sleep 1-5m, cooldown 15-45s, stationary ~40%
            let idle_scale = (1.15 - 0.30 * act + 0.20 * slp).clamp(0.75, 1.35);
            let walk_scale = (0.85 + 0.30 * act).clamp(0.75, 1.25);
            Self {
                idle_lo: (3.0 * idle_scale).clamp(3.0, 10.0),
                idle_hi: (12.0 * idle_scale).clamp(5.0, 12.0),
                walk_lo: (4.0 * walk_scale).clamp(4.0, 10.0),
                walk_hi: (12.0 * walk_scale).clamp(6.0, 12.0),
                run_prob: (0.25 + 0.16 * act).clamp(0.15, 0.50),
                sleep_lo: 60.0,
                sleep_hi: (300.0 * (0.75 + 0.35 * slp)).clamp(120.0, 300.0),
                cooldown_lo: 15.0,
                cooldown_hi: 45.0,
                stationary_bias: (0.42 - 0.14 * (act - 0.70) + 0.14 * (slp - 0.30)).clamp(0.25, 0.58),
                sleep_urge: (0.08 + 0.16 * slp).clamp(0.04, 0.35),
                curiosity_bias: (0.30 + 0.45 * cur).clamp(0.10, 0.85),
            }
        } else {
            // Spec lazy table: idle 15-60s, walk 3-8s, run 8%, sleep 5-20m, cooldown 60-180s, stationary ~80%
            let idle_scale = (0.85 + 0.30 * slp - 0.15 * act).clamp(0.80, 1.25);
            let walk_scale = (0.85 + 0.25 * act).clamp(0.75, 1.20);
            Self {
                idle_lo: (15.0 * idle_scale).clamp(15.0, 45.0),
                idle_hi: (60.0 * idle_scale).clamp(25.0, 60.0),
                walk_lo: (3.0 * walk_scale).clamp(3.0, 6.0),
                walk_hi: (8.0 * walk_scale).clamp(4.5, 8.0),
                run_prob: (0.04 + 0.08 * act).clamp(0.03, 0.16),
                sleep_lo: 300.0,
                sleep_hi: (1200.0 * (0.75 + 0.30 * slp)).clamp(480.0, 1200.0),
                cooldown_lo: 60.0,
                cooldown_hi: 180.0,
                stationary_bias: (0.80 - 0.10 * (act - 0.30) + 0.08 * (slp - 0.70)).clamp(0.68, 0.90),
                sleep_urge: (0.20 + 0.28 * slp).clamp(0.12, 0.55),
                curiosity_bias: (0.12 + 0.30 * cur).clamp(0.05, 0.55),
            }
        }
    }
}

/// Autonomous desktop pet brain implementing `contracts::Behavior`.
#[derive(Clone, Debug)]
pub struct Brain {
    rng: Rng,
    activity: Activity,
    last_activity: Activity,
    clip: ClipId,
    hold_s: f32,
    goal: Point,
    safe_anchor: Point,
    has_anchor: bool,
    gaze: Option<Point>,
    last_now: Option<f64>,

    // Internal drives in [0, 1]
    energy: f32,
    curiosity_drive: f32,
    playfulness: f32,
    awake_s: f32,

    // Short-term mood (decays over tens of seconds to a few minutes; never persisted)
    affection: f32,
    wariness: f32,
    toss_streak: u8,
    last_toss_t: f64,

    // Cooldowns & pointer tracking
    paw_cooldown_s: f32,
    avoid_cooldown_s: f32,
    work_focus: Point,
    work_heat: f32,
    last_pointer: Point,
    pointer_still_s: f32,
    has_pointer: bool,
}

impl Behavior for Brain {
    fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            activity: Activity::Idle,
            last_activity: Activity::Sit,
            clip: ClipId::Idle,
            hold_s: 0.0,
            goal: Point::default(),
            safe_anchor: Point::default(),
            has_anchor: false,
            gaze: None,
            last_now: None,
            energy: 0.75,
            curiosity_drive: 0.50,
            playfulness: 0.50,
            awake_s: 0.0,
            affection: 0.0,
            wariness: 0.0,
            toss_streak: 0,
            last_toss_t: -1e9,
            paw_cooldown_s: 0.0,
            avoid_cooldown_s: 0.0,
            work_focus: Point::default(),
            work_heat: 0.0,
            last_pointer: Point::default(),
            pointer_still_s: 0.0,
            has_pointer: false,
        }
    }

    fn decide(&mut self, world: World<'_>, prefs: Character, event: Stimulus) -> Intent {
        let dt = self.advance_clock(world.now, world.dt);
        let scale = sanitize_scale(world.scale);
        let center = self.sanitize_center(world.center);
        let pointer = if finite_point(world.pointer) {
            world.pointer
        } else {
            center
        };

        let nav = WorkspaceNav::build(world.areas, world.footprint, center);
        let current_safe = nav
            .clamp_to_reachable(center)
            .unwrap_or(self.safe_anchor);
        self.safe_anchor = current_safe;
        if !self.has_anchor {
            self.goal = current_safe;
            self.has_anchor = true;
        }

        // Update pointer stillness tracking (stationary pointer enables curious approach).
        if self.has_pointer {
            if dist(pointer, self.last_pointer) <= 4.0 * scale {
                self.pointer_still_s = (self.pointer_still_s + dt).min(600.0);
            } else {
                self.pointer_still_s = 0.0;
            }
        }
        self.last_pointer = pointer;
        self.has_pointer = true;

        // Update internal drives & short-term mood decay.
        self.step_drives_and_mood(dt, prefs);

        let profile = Profile::from_prefs(prefs);

        // Handle explicit stimuli first.
        let handled = self.handle_stimulus(event, &nav, current_safe, pointer, scale, world.now, prefs);

        if !handled {
            // Advance active state timer.
            self.hold_s = (self.hold_s - dt).max(0.0);

            // Check arrival for locomotion states.
            let arrive_eps = ARRIVE_EPS_LOGICAL * scale;
            let goal_clamped = nav.clamp_to_reachable(self.goal).unwrap_or(current_safe);
            self.goal = goal_clamped;
            let arrived = dist(current_safe, self.goal) <= arrive_eps;

            match self.activity {
                Activity::SeekRest if arrived || self.hold_s <= 0.0 => {
                    self.enter(Activity::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), current_safe, None);
                }
                Activity::LieDown if self.hold_s <= 0.0 => {
                    let dur = self.rng.range(profile.sleep_lo, profile.sleep_hi);
                    self.enter(Activity::Sleep, ClipId::Sleep, dur, current_safe, None);
                }
                Activity::Sleep if self.hold_s <= 0.0 => {
                    self.awake_s = 0.0;
                    self.enter(Activity::Wake, ClipId::Wake, ClipId::Wake.duration(), current_safe, None);
                }
                Activity::Wake if self.hold_s <= 0.0 => {
                    self.enter(Activity::Stretch, ClipId::Stretch, ClipId::Stretch.duration(), current_safe, None);
                }
                Activity::Stretch if self.hold_s <= 0.0 => {
                    let dur = self.rng.range(profile.idle_lo, profile.idle_hi);
                    self.enter(Activity::Idle, ClipId::Idle, dur, current_safe, None);
                }
                Activity::SocialApproach if arrived => {
                    if prefs.social && self.wariness < 0.40 {
                        let paw_clip = if pointer.x >= current_safe.x {
                            ClipId::PawRight
                        } else {
                            ClipId::PawLeft
                        };
                        self.paw_cooldown_s = self.rng.range(profile.cooldown_lo, profile.cooldown_hi);
                        self.enter(Activity::SocialPaw, paw_clip, paw_clip.duration(), current_safe, Some(pointer));
                    } else {
                        let dur = self.rng.range(profile.idle_lo, profile.idle_hi);
                        self.enter(Activity::Idle, ClipId::Idle, dur, current_safe, None);
                    }
                }
                Activity::SocialApproach if self.hold_s <= 0.0 => {
                    let dur = self.rng.range(profile.idle_lo, profile.idle_hi);
                    self.enter(Activity::Idle, ClipId::Idle, dur, current_safe, None);
                }
                Activity::SocialPaw if self.hold_s <= 0.0 => {
                    // After interacting, step back calmly.
                    let escape = nav
                        .pick_escape_target(&mut self.rng, current_safe, pointer, 120.0 * scale)
                        .unwrap_or(current_safe);
                    let dur = self.rng.range(profile.walk_lo, profile.walk_hi).min(6.0);
                    self.enter(Activity::SocialLeave, ClipId::Walk, dur, escape, None);
                }
                Activity::Walk
                | Activity::Run
                | Activity::Avoid
                | Activity::Retreat
                | Activity::SocialLeave
                    if arrived || self.hold_s <= 0.0 =>
                {
                    self.choose_next(&nav, current_safe, pointer, world.rest, scale, prefs, profile);
                }
                Activity::ReactStartle if self.hold_s <= 0.0 => {
                    let escape = nav
                        .pick_escape_target(&mut self.rng, current_safe, pointer, AVOID_RADIUS_LOGICAL * scale)
                        .unwrap_or(current_safe);
                    let dur = self.rng.range(2.5, 6.0);
                    self.enter(Activity::Retreat, ClipId::Run, dur, escape, None);
                }
                _ if self.hold_s <= 0.0 => {
                    self.choose_next(&nav, current_safe, pointer, world.rest, scale, prefs, profile);
                }
                _ => {
                    // Maintain gaze while observing or reacting to pointer.
                    if matches!(self.activity, Activity::Observe | Activity::SocialApproach | Activity::ReactPlaced) {
                        self.gaze = Some(pointer);
                    }
                }
            }
        }

        // Compute safe output target (routing through connected portals if crossing monitors).
        let target = if self.is_locomotion() {
            nav.step_waypoint(current_safe, self.goal)
                .unwrap_or(current_safe)
        } else {
            nav.clamp_to_reachable(self.goal).unwrap_or(current_safe)
        };

        Intent {
            target,
            clip: self.clip,
            hold_s: self.hold_s.max(0.0),
            gaze: self.gaze.filter(|&p| finite_point(p)),
        }
    }
}

impl Brain {
    /// Exposes short-term affection [0, 1] for diagnostics and tests.
    pub fn affection(&self) -> f32 {
        self.affection
    }

    /// Exposes short-term wariness [0, 1] for diagnostics and tests.
    pub fn wariness(&self) -> f32 {
        self.wariness
    }

    /// Exposes remaining paw interaction cooldown in seconds.
    pub fn paw_cooldown_s(&self) -> f32 {
        self.paw_cooldown_s
    }

    fn advance_clock(&mut self, now: f64, raw_dt: f32) -> f32 {
        let dt_from_arg = if raw_dt.is_finite() && raw_dt > 0.0 {
            Some(raw_dt.min(5.0))
        } else {
            None
        };
        let dt_from_now = match (self.last_now, now.is_finite()) {
            (Some(prev), true) if now > prev => Some(((now - prev) as f32).min(5.0)),
            _ => None,
        };
        if now.is_finite() {
            self.last_now = Some(now);
        }
        dt_from_arg.or(dt_from_now).unwrap_or(0.0)
    }

    fn sanitize_center(&mut self, center: Point) -> Point {
        if finite_point(center) {
            if !self.has_anchor {
                self.safe_anchor = center;
            }
            center
        } else {
            self.safe_anchor
        }
    }

    fn step_drives_and_mood(&mut self, dt: f32, prefs: Character) {
        if dt <= 0.0 {
            return;
        }
        // Exponential decay for short-term emotions (tens of seconds to a few minutes).
        self.affection *= (-dt / AFFECTION_TAU_S).exp();
        self.wariness *= (-dt / WARINESS_TAU_S).exp();
        self.work_heat *= (-dt / WORK_HEAT_TAU_S).exp();
        self.paw_cooldown_s = (self.paw_cooldown_s - dt).max(0.0);
        self.avoid_cooldown_s = (self.avoid_cooldown_s - dt).max(0.0);

        let sleepy_f = (prefs.sleepy.min(100) as f32) / 100.0;
        let cur_f = (prefs.curiosity.min(100) as f32) / 100.0;
        let act_f = (prefs.activity.min(100) as f32) / 100.0;

        match self.activity {
            Activity::Run | Activity::Retreat => {
                self.energy = (self.energy - dt * 0.022).clamp(0.0, 1.0);
                self.awake_s += dt;
            }
            Activity::Walk | Activity::Avoid | Activity::SocialApproach | Activity::SocialLeave | Activity::SeekRest => {
                self.energy = (self.energy - dt * (0.008 + 0.005 * sleepy_f)).clamp(0.0, 1.0);
                self.awake_s += dt;
            }
            Activity::Sleep => {
                self.energy = (self.energy + dt * 0.018).clamp(0.0, 1.0);
                self.awake_s = 0.0;
            }
            Activity::Idle | Activity::Sit | Activity::Observe | Activity::LieDown => {
                let net = 0.004 - 0.005 * sleepy_f;
                self.energy = (self.energy + dt * net).clamp(0.0, 1.0);
                self.awake_s += dt;
            }
            _ => {
                self.energy = (self.energy - dt * 0.005).clamp(0.0, 1.0);
                self.awake_s += dt;
            }
        }

        // Gently relax curiosity and playfulness toward personality targets.
        let cur_target = (0.20 + 0.70 * cur_f + 0.15 * self.affection - 0.35 * self.wariness).clamp(0.05, 1.0);
        let play_target = (0.15 + 0.65 * act_f * self.energy + 0.15 * self.affection - 0.30 * self.wariness).clamp(0.05, 1.0);
        let relax = (dt * 0.08).min(1.0);
        self.curiosity_drive += (cur_target - self.curiosity_drive) * relax;
        self.playfulness += (play_target - self.playfulness) * relax;
    }

    fn is_sleeping(&self) -> bool {
        matches!(self.activity, Activity::Sleep | Activity::LieDown)
    }

    fn is_locomotion(&self) -> bool {
        matches!(
            self.activity,
            Activity::Walk
                | Activity::Run
                | Activity::SocialApproach
                | Activity::SocialLeave
                | Activity::Avoid
                | Activity::Retreat
                | Activity::SeekRest
        )
    }

    fn enter(&mut self, activity: Activity, clip: ClipId, hold_s: f32, goal: Point, gaze: Option<Point>) {
        if self.activity != activity {
            self.last_activity = self.activity;
        }
        self.activity = activity;
        self.clip = clip;
        self.hold_s = hold_s.max(0.0);
        self.goal = goal;
        self.gaze = gaze;
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_stimulus(
        &mut self,
        event: Stimulus,
        nav: &WorkspaceNav,
        center: Point,
        pointer: Point,
        scale: f32,
        now: f64,
        prefs: Character,
    ) -> bool {
        match event {
            Stimulus::None => false,
            Stimulus::Interrupted => {
                // Immediately clear temporary target & transient action.
                self.enter(Activity::Idle, ClipId::Idle, 0.0, center, None);
                true
            }
            Stimulus::Working => {
                self.work_focus = pointer;
                self.work_heat = 1.0;
                if !prefs.avoid || self.is_sleeping() || self.avoid_cooldown_s > 0.0 {
                    return false;
                }
                let avoid_r = AVOID_RADIUS_LOGICAL * scale;
                if dist(center, pointer) < avoid_r
                    && !matches!(self.activity, Activity::Avoid | Activity::Retreat)
                {
                    if let Some(escape) = nav.pick_escape_target(&mut self.rng, center, pointer, avoid_r * 1.25) {
                        self.avoid_cooldown_s = 2.5;
                        let dur = self.rng.range(2.0, 5.0);
                        self.enter(Activity::Avoid, ClipId::Walk, dur, escape, None);
                        return true;
                    }
                }
                false
            }
            Stimulus::Hover => {
                // User is intentionally approaching the cat body: allow grabbing, never flee.
                if self.is_sleeping() {
                    return false;
                }
                if matches!(self.activity, Activity::Avoid) {
                    self.enter(Activity::Observe, ClipId::Sit, 2.0, center, Some(pointer));
                    return true;
                }
                self.gaze = Some(pointer);
                if matches!(self.activity, Activity::Idle | Activity::Sit | Activity::Observe) {
                    self.hold_s = self.hold_s.max(1.2);
                    return true;
                }
                false
            }
            Stimulus::Tap => {
                if self.is_sleeping() {
                    self.awake_s = 0.0;
                    self.enter(Activity::Wake, ClipId::Wake, ClipId::Wake.duration(), center, Some(pointer));
                    return true;
                }
                self.affection = (self.affection + 0.08).clamp(0.0, 1.0);
                let clip = if self.wariness > 0.5 {
                    ClipId::Sit
                } else if self.rng.chance(0.55) {
                    ClipId::Meow
                } else if pointer.x >= center.x {
                    ClipId::PawRight
                } else {
                    ClipId::PawLeft
                };
                self.enter(Activity::ReactTap, clip, clip.duration().max(0.8), center, Some(pointer));
                true
            }
            Stimulus::Pet => {
                self.affection = (self.affection + 0.22).clamp(0.0, 1.0);
                self.wariness = (self.wariness - 0.18).max(0.0);
                self.toss_streak = 0;
                if self.is_sleeping() {
                    self.awake_s = 0.0;
                    self.enter(Activity::Wake, ClipId::Wake, ClipId::Wake.duration(), center, Some(pointer));
                    return true;
                }
                let clip = if self.affection >= 0.45 {
                    ClipId::Purr360
                } else {
                    ClipId::Sit
                };
                self.enter(Activity::ReactPet, clip, clip.duration().max(1.6), center, Some(pointer));
                true
            }
            Stimulus::Placed => {
                self.wariness = (self.wariness - 0.05).max(0.0);
                let dur = self.rng.range(2.0, 4.0);
                self.enter(Activity::ReactPlaced, ClipId::Idle, dur, center, Some(pointer));
                true
            }
            Stimulus::Tossed => {
                if now.is_finite() && (now - self.last_toss_t) <= TOSS_STREAK_WINDOW_S {
                    self.toss_streak = self.toss_streak.saturating_add(1);
                } else {
                    self.toss_streak = 1;
                }
                if now.is_finite() {
                    self.last_toss_t = now;
                }
                let bump = if self.toss_streak >= 2 { 0.42 } else { 0.16 };
                self.wariness = (self.wariness + bump).clamp(0.0, 1.0);
                self.affection = (self.affection - 0.12).max(0.0);

                if self.toss_streak >= 2 || self.wariness >= 0.45 {
                    let escape = nav
                        .pick_escape_target(&mut self.rng, center, pointer, AVOID_RADIUS_LOGICAL * scale * 1.4)
                        .unwrap_or(center);
                    let dur = self.rng.range(3.0, 6.5);
                    self.enter(Activity::Retreat, ClipId::Run, dur, escape, None);
                } else {
                    let dur = self.rng.range(1.5, 3.0);
                    self.enter(Activity::ReactPlaced, ClipId::Idle, dur, center, Some(pointer));
                }
                true
            }
            Stimulus::Shaken => {
                self.wariness = (self.wariness + 0.50).clamp(0.0, 1.0);
                self.affection = (self.affection - 0.18).max(0.0);
                let dur = ClipId::SpinFall.duration().min(2.2);
                self.enter(Activity::ReactStartle, ClipId::SpinFall, dur, center, None);
                true
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn choose_next(
        &mut self,
        nav: &WorkspaceNav,
        center: Point,
        pointer: Point,
        rest_pref: Point,
        scale: f32,
        prefs: Character,
        profile: Profile,
    ) {
        // 1. Check natural sleep transition.
        // Strictly forbidden when sleepy == 0 (only manual off-duty can sleep).
        let should_sleep = if prefs.sleepy == 0 {
            false
        } else {
            let slp = (prefs.sleepy.min(100) as f32) / 100.0;
            // Scale minimum awake duration from ~15 min (low sleepy) down to ~2 min (100% sleepy).
            let awake_ready = if prefs.lively {
                (960.0 - 800.0 * slp).clamp(120.0, 960.0)
            } else {
                (660.0 - 540.0 * slp).clamp(120.0, 660.0)
            };
            let chance = (profile.sleep_urge * slp * (1.2 - 0.5 * self.energy)).clamp(0.01, 0.35);
            !matches!(
                self.last_activity,
                Activity::Sleep | Activity::Wake | Activity::Stretch
            ) && self.awake_s >= awake_ready
                && self.rng.chance(chance)
        };

        if should_sleep {
            if let Some(rest_spot) = nav.pick_rest_target(&mut self.rng, rest_pref) {
                if dist(center, rest_spot) > ARRIVE_EPS_LOGICAL * scale * 1.5 {
                    self.enter(Activity::SeekRest, ClipId::Walk, 8.0, rest_spot, None);
                } else {
                    self.enter(Activity::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), center, None);
                }
                return;
            }
            self.enter(Activity::LieDown, ClipId::LieDown, ClipId::LieDown.duration(), center, None);
            return;
        }

        // 2. Check proactive social interaction with a stationary pointer.
        let pointer_dist = dist(center, pointer);
        let pointer_reachable = nav.contains_reachable(pointer);
        let can_social = prefs.social
            && self.wariness < 0.35
            && self.paw_cooldown_s <= 0.0
            && self.work_heat < 0.25
            && self.pointer_still_s >= 1.0
            && pointer_reachable
            && pointer_dist <= SOCIAL_APPROACH_MAX_LOGICAL * scale;

        if can_social && self.rng.chance(profile.curiosity_bias * 0.55 + self.affection * 0.25) {
            if pointer_dist <= SOCIAL_PAW_DIST_LOGICAL * scale {
                let paw_clip = if pointer.x >= center.x {
                    ClipId::PawRight
                } else {
                    ClipId::PawLeft
                };
                self.paw_cooldown_s = self.rng.range(profile.cooldown_lo, profile.cooldown_hi);
                self.enter(Activity::SocialPaw, paw_clip, paw_clip.duration(), center, Some(pointer));
            } else {
                // Approach to a point near pointer (stopping at paw reach distance).
                let dir_x = (pointer.x - center.x) / pointer_dist.max(1.0);
                let dir_y = (pointer.y - center.y) / pointer_dist.max(1.0);
                let stop_d = (SOCIAL_PAW_DIST_LOGICAL * 0.75 * scale).min(pointer_dist);
                let raw_target = Point {
                    x: pointer.x - dir_x * stop_d,
                    y: pointer.y - dir_y * stop_d,
                };
                let target = nav.clamp_to_reachable(raw_target).unwrap_or(center);
                let dur = self.rng.range(profile.walk_lo, profile.walk_hi);
                self.enter(Activity::SocialApproach, ClipId::Walk, dur, target, Some(pointer));
            }
            return;
        }

        // 3. Decide stationary vs movement using personality stationary bias & anti-repetition.
        let was_stationary = matches!(
            self.activity,
            Activity::Idle | Activity::Sit | Activity::Observe | Activity::Roll | Activity::Stretch
        );
        let mut stay_prob = profile.stationary_bias;
        if was_stationary {
            stay_prob = (stay_prob * 0.72).clamp(0.15, 0.88);
        } else {
            stay_prob = (stay_prob * 1.18).clamp(0.25, 0.94);
        }
        if nav.is_empty() {
            stay_prob = 1.0;
        }

        if self.rng.chance(stay_prob) {
            let dur = self.rng.range(profile.idle_lo, profile.idle_hi);
            let roll = self.rng.f32();
            if roll < 0.14 && self.activity != Activity::Roll && self.playfulness > 0.35 && self.wariness < 0.3 {
                self.enter(Activity::Roll, ClipId::Roll, ClipId::Roll.duration() * 2.0, center, None);
            } else if roll < 0.44 && self.activity != Activity::Sit {
                let gaze = if prefs.social && self.wariness < 0.4 && self.rng.chance(0.5) {
                    Some(pointer)
                } else {
                    None
                };
                self.enter(Activity::Sit, ClipId::Sit, dur, center, gaze);
            } else if roll < 0.72 && self.activity != Activity::Observe && prefs.social && self.wariness < 0.5 {
                self.enter(Activity::Observe, ClipId::Idle, dur * 0.8, center, Some(pointer));
            } else {
                self.enter(Activity::Idle, ClipId::Idle, dur, center, None);
            }
            return;
        }

        // 4. Locomotion: Walk or Run to a valid reachable point, avoiding recent work zone if enabled.
        let avoid_zone = if prefs.avoid && self.work_heat > 0.2 {
            Some((self.work_focus, AVOID_RADIUS_LOGICAL * scale))
        } else {
            None
        };
        let target = nav
            .sample_roam_target(&mut self.rng, center, avoid_zone)
            .unwrap_or(center);
        let run_chance = (profile.run_prob * (0.55 + 0.70 * self.energy)).clamp(0.02, 0.65);
        let dur = self.rng.range(profile.walk_lo, profile.walk_hi);
        if self.rng.chance(run_chance) {
            self.enter(Activity::Run, ClipId::Run, dur, target, None);
        } else {
            self.enter(Activity::Walk, ClipId::Walk, dur, target, None);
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

    fn lively_prefs() -> Character {
        Character {
            lively: true,
            activity: 70,
            curiosity: 50,
            sleepy: 30,
            social: true,
            avoid: true,
        }
    }

    fn lazy_prefs() -> Character {
        Character {
            lively: false,
            activity: 25,
            curiosity: 30,
            sleepy: 75,
            social: true,
            avoid: true,
        }
    }

    fn single_screen() -> [Area; 1] {
        [Area {
            min: Point { x: 0.0, y: 0.0 },
            max: Point { x: 1920.0, y: 1040.0 },
        }]
    }

    fn step_pos(cur: Point, target: Point, clip: ClipId, dt: f32) -> Point {
        let speed = match clip {
            ClipId::Run => 340.0,
            ClipId::Walk => 150.0,
            _ => 0.0,
        };
        if speed <= 0.0 {
            return cur;
        }
        let d = dist(cur, target);
        let step = speed * dt;
        if d <= step || d < 1e-4 {
            target
        } else {
            Point {
                x: cur.x + (target.x - cur.x) * (step / d),
                y: cur.y + (target.y - cur.y) * (step / d),
            }
        }
    }

    #[test]
    fn fixed_seed_is_fully_reproducible() {
        let areas = single_screen();
        let prefs = lively_prefs();
        let mut a = Brain::new(42);
        let mut b = Brain::new(42);
        let mut c = Brain::new(99);
        let mut pos_a = Point { x: 400.0, y: 400.0 };
        let mut pos_b = pos_a;
        let mut pos_c = pos_a;
        let mut diffs_ac = 0usize;

        for i in 0..400 {
            let now = i as f64 * 0.2;
            let wa = World {
                now,
                dt: 0.2,
                scale: 1.0,
                center: pos_a,
                pointer: Point { x: 900.0, y: 500.0 },
                areas: &areas,
                footprint: Point { x: 40.0, y: 40.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            };
            let wb = World { center: pos_b, ..wa };
            let wc = World { center: pos_c, ..wa };
            let ia = a.decide(wa, prefs, Stimulus::None);
            let ib = b.decide(wb, prefs, Stimulus::None);
            let ic = c.decide(wc, prefs, Stimulus::None);

            assert_eq!(ia.clip, ib.clip);
            assert_eq!(ia.target, ib.target);
            assert_eq!(ia.hold_s, ib.hold_s);
            assert_eq!(ia.gaze, ib.gaze);

            if ia.clip != ic.clip || dist(ia.target, ic.target) > 1.0 {
                diffs_ac += 1;
            }
            pos_a = step_pos(pos_a, ia.target, ia.clip, 0.2);
            pos_b = step_pos(pos_b, ib.target, ib.clip, 0.2);
            pos_c = step_pos(pos_c, ic.target, ic.clip, 0.2);
        }
        assert!(diffs_ac > 50, "different seeds should diverge meaningfully");
    }

    #[test]
    fn lively_and_lazy_diverge_over_long_horizon() {
        let areas = single_screen();
        let run_sim = |prefs: Character| -> (f32, usize, usize) {
            let mut brain = Brain::new(2026);
            let mut pos = Point { x: 960.0, y: 520.0 };
            let mut stationary = 0usize;
            let mut runs = 0usize;
            let mut moves = 0usize;
            let mut prev_clip = ClipId::Idle;
            let dt = 0.25;
            let steps = 4800; // 20 minutes simulated
            for i in 0..steps {
                let w = World {
                    now: i as f64 * dt as f64,
                    dt,
                    scale: 1.0,
                    center: pos,
                    pointer: Point { x: 100.0, y: 100.0 },
                    areas: &areas,
                    footprint: Point { x: 40.0, y: 40.0 },
                    rest: Point { x: 1840.0, y: 960.0 },
                };
                let intent = brain.decide(w, prefs, Stimulus::None);
                if matches!(intent.clip, ClipId::Walk | ClipId::Run) {
                    if !matches!(prev_clip, ClipId::Walk | ClipId::Run) {
                        moves += 1;
                        if intent.clip == ClipId::Run {
                            runs += 1;
                        }
                    }
                } else {
                    stationary += 1;
                }
                prev_clip = intent.clip;
                pos = step_pos(pos, intent.target, intent.clip, dt);
            }
            (stationary as f32 / steps as f32, runs, moves)
        };

        let (lively_stat, lively_runs, lively_moves) = run_sim(lively_prefs());
        let (lazy_stat, lazy_runs, lazy_moves) = run_sim(lazy_prefs());

        assert!(
            lazy_stat > lively_stat + 0.15,
            "lazy should be markedly more stationary: lazy={lazy_stat:.2}, lively={lively_stat:.2}"
        );
        assert!(lively_moves > lazy_moves, "lively should initiate more movement bouts");
        let lively_run_ratio = lively_runs as f32 / lively_moves.max(1) as f32;
        let lazy_run_ratio = lazy_runs as f32 / lazy_moves.max(1) as f32;
        assert!(
            lively_run_ratio > lazy_run_ratio,
            "lively run share ({lively_run_ratio:.2}) should exceed lazy ({lazy_run_ratio:.2})"
        );
    }

    #[test]
    fn paw_cooldown_enforced_and_social_toggle_respected() {
        let areas = single_screen();
        let mut brain = Brain::new(7);
        let prefs = lively_prefs();
        let mut pos = Point { x: 500.0, y: 500.0 };
        let pointer = Point { x: 530.0, y: 500.0 };
        let mut paw_times = Vec::new();
        let mut in_paw = false;

        for i in 0..1000 {
            let now = i as f64 * 0.2;
            let w = World {
                now,
                dt: 0.2,
                scale: 1.0,
                center: pos,
                pointer,
                areas: &areas,
                footprint: Point { x: 35.0, y: 35.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            };
            let intent = brain.decide(w, prefs, Stimulus::None);
            let is_paw = matches!(intent.clip, ClipId::PawLeft | ClipId::PawRight);
            if is_paw && !in_paw {
                paw_times.push(now);
            }
            in_paw = is_paw;
            pos = step_pos(pos, intent.target, intent.clip, 0.2);
        }
        assert!(!paw_times.is_empty(), "expected at least one social paw interaction");
        for pair in paw_times.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(gap >= 14.5, "paw cooldown violated: gap={gap:.2}s");
        }

        // With social disabled, proactive pawing must never trigger.
        let mut silent_brain = Brain::new(7);
        let no_social = Character { social: false, ..lively_prefs() };
        let mut pos2 = Point { x: 500.0, y: 500.0 };
        for i in 0..500 {
            let w = World {
                now: i as f64 * 0.2,
                dt: 0.2,
                scale: 1.0,
                center: pos2,
                pointer,
                areas: &areas,
                footprint: Point { x: 35.0, y: 35.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            };
            let intent = silent_brain.decide(w, no_social, Stimulus::None);
            assert!(
                !matches!(intent.clip, ClipId::PawLeft | ClipId::PawRight | ClipId::PawBoth),
                "social=false must not proactively paw"
            );
            pos2 = step_pos(pos2, intent.target, intent.clip, 0.2);
        }
    }

    #[test]
    fn smart_avoidance_moves_away_from_working_pointer_but_hover_allows_grab() {
        let areas = single_screen();
        let mut brain = Brain::new(11);
        let prefs = lively_prefs();
        let cat = Point { x: 600.0, y: 500.0 };
        let pointer = Point { x: 640.0, y: 510.0 };

        let w = World {
            now: 1.0,
            dt: 0.2,
            scale: 1.0,
            center: cat,
            pointer,
            areas: &areas,
            footprint: Point { x: 40.0, y: 40.0 },
            rest: Point { x: 1840.0, y: 960.0 },
        };
        let intent = brain.decide(w, prefs, Stimulus::Working);
        assert_eq!(intent.clip, ClipId::Walk);
        assert!(
            dist(intent.target, pointer) > AVOID_RADIUS_LOGICAL,
            "avoid target should clear working zone"
        );

        // Hovering directly over cat cancels active avoidance so user can grab.
        let hover_intent = brain.decide(
            World { now: 1.2, ..w },
            prefs,
            Stimulus::Hover,
        );
        assert!(dist(hover_intent.target, cat) < 1.0);
        assert_eq!(hover_intent.gaze, Some(pointer));

        // With avoid=false, Working does not trigger avoidance.
        let mut no_avoid_brain = Brain::new(11);
        let no_avoid = Character { avoid: false, ..prefs };
        let calm = no_avoid_brain.decide(w, no_avoid, Stimulus::Working);
        assert!(dist(calm.target, cat) < 1.0 || calm.clip != ClipId::Walk);
    }

    #[test]
    fn empty_areas_negative_coords_and_monitor_gaps_are_safe() {
        let prefs = lively_prefs();

        // 1. Empty areas: hold current safe point, finite output.
        let mut b_empty = Brain::new(1);
        let start = Point { x: -320.0, y: -150.0 };
        let w_empty = World {
            now: 0.5,
            dt: 0.2,
            scale: 1.0,
            center: start,
            pointer: Point { x: 0.0, y: 0.0 },
            areas: &[],
            footprint: Point { x: 40.0, y: 40.0 },
            rest: Point { x: 100.0, y: 100.0 },
        };
        for i in 0..30 {
            let intent = b_empty.decide(World { now: 0.5 + i as f64 * 0.2, ..w_empty }, prefs, Stimulus::None);
            assert!(finite_point(intent.target));
            assert_eq!(intent.target, start);
        }

        // 2. Negative left monitor + disconnected right monitor with a 400px void between them.
        let disconnected = [
            Area {
                min: Point { x: -1920.0, y: -200.0 },
                max: Point { x: 0.0, y: 880.0 },
            },
            Area {
                min: Point { x: 400.0, y: 0.0 },
                max: Point { x: 2320.0, y: 1040.0 },
            },
        ];
        let mut b_gap = Brain::new(99);
        let mut pos = Point { x: -960.0, y: 300.0 };
        let fp = Point { x: 45.0, y: 45.0 };
        for i in 0..500 {
            let w = World {
                now: i as f64 * 0.2,
                dt: 0.2,
                scale: 1.0,
                center: pos,
                pointer: Point { x: 1200.0, y: 500.0 },
                areas: &disconnected,
                footprint: fp,
                rest: Point { x: 2200.0, y: 980.0 },
            };
            let intent = b_gap.decide(w, prefs, Stimulus::None);
            assert!(
                intent.target.x >= -1920.0 + fp.x - 0.01 && intent.target.x <= -1.0 - fp.x + 0.01,
                "must stay on connected negative monitor and never jump gap: {:?}",
                intent.target
            );
            assert!(
                intent.target.y >= -200.0 + fp.y - 0.01 && intent.target.y <= 879.0 - fp.y + 0.01,
                "y must respect negative monitor bounds: {:?}",
                intent.target
            );
            pos = step_pos(pos, intent.target, intent.clip, 0.2);
        }

        // 3. L-shaped connected monitors: waypoint between top-left and bottom-right must stay inside union.
        let l_shaped = [
            Area {
                min: Point { x: 0.0, y: 0.0 },
                max: Point { x: 1000.0, y: 600.0 },
            },
            Area {
                min: Point { x: 1000.0, y: 400.0 },
                max: Point { x: 2000.0, y: 1000.0 },
            },
        ];
        let nav = WorkspaceNav::build(&l_shaped, fp, Point { x: 200.0, y: 100.0 });
        let wp = nav
            .step_waypoint(Point { x: 200.0, y: 100.0 }, Point { x: 1800.0, y: 900.0 })
            .unwrap();
        assert!(
            nav.contains_reachable(wp),
            "portal waypoint must remain strictly inside reachable areas: {wp:?}"
        );
        assert!(
            wp.y >= 400.0 && wp.y <= 600.0,
            "portal must pass through shared vertical overlap [400, 600]: {wp:?}"
        );
    }

    #[test]
    fn natural_sleep_wakeup_and_interrupted_behavior() {
        let areas = single_screen();
        let mut brain = Brain::new(5);
        let prefs = lazy_prefs();
        let mut pos = Point { x: 1840.0, y: 960.0 };
        let mut saw_liedown = false;
        let mut saw_sleep = false;
        let mut sleep_t = 0.0;

        for i in 0..1500 {
            let now = i as f64 * 0.5;
            let w = World {
                now,
                dt: 0.5,
                scale: 1.0,
                center: pos,
                pointer: Point { x: 100.0, y: 100.0 },
                areas: &areas,
                footprint: Point { x: 40.0, y: 40.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            };
            let intent = brain.decide(w, prefs, Stimulus::None);
            if intent.clip == ClipId::LieDown {
                saw_liedown = true;
            }
            if intent.clip == ClipId::Sleep {
                saw_sleep = true;
                sleep_t = now;
                break;
            }
            pos = step_pos(pos, intent.target, intent.clip, 0.5);
        }
        assert!(saw_liedown && saw_sleep, "lazy cat should transition through LieDown into Sleep");

        // Wake via Tap -> must enter Wake clip.
        let wake_intent = brain.decide(
            World {
                now: sleep_t + 0.5,
                dt: 0.5,
                scale: 1.0,
                center: pos,
                pointer: pos,
                areas: &areas,
                footprint: Point { x: 40.0, y: 40.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            },
            prefs,
            Stimulus::Tap,
        );
        assert_eq!(wake_intent.clip, ClipId::Wake);

        // Interrupted must immediately clear any temporary target.
        let inter = brain.decide(
            World {
                now: sleep_t + 1.0,
                dt: 0.5,
                scale: 1.0,
                center: Point { x: 500.0, y: 500.0 },
                pointer: Point { x: 500.0, y: 500.0 },
                areas: &areas,
                footprint: Point { x: 40.0, y: 40.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            },
            prefs,
            Stimulus::Interrupted,
        );
        assert_eq!(inter.clip, ClipId::Idle);
        assert_eq!(inter.target, Point { x: 500.0, y: 500.0 });
        assert_eq!(inter.hold_s, 0.0);
    }

    #[test]
    fn emotions_build_and_decay_over_time() {
        let areas = single_screen();
        let mut brain = Brain::new(13);
        let prefs = lively_prefs();
        let center = Point { x: 600.0, y: 500.0 };
        let pointer = Point { x: 620.0, y: 500.0 };
        let make_world = |now: f64, dt: f32| World {
            now,
            dt,
            scale: 1.0,
            center,
            pointer,
            areas: &areas,
            footprint: Point { x: 40.0, y: 40.0 },
            rest: Point { x: 1840.0, y: 960.0 },
        };

        // Repeated petting builds affection.
        for i in 0..4 {
            brain.decide(make_world(i as f64, 0.2), prefs, Stimulus::Pet);
        }
        let peak_aff = brain.affection();
        assert!(peak_aff > 0.5, "repeated petting should raise affection: {peak_aff}");

        // Consecutive tosses build wariness and trigger retreat.
        brain.decide(make_world(5.0, 0.2), prefs, Stimulus::Tossed);
        let retreat = brain.decide(make_world(6.0, 0.2), prefs, Stimulus::Tossed);
        let peak_wary = brain.wariness();
        assert!(peak_wary >= 0.45, "consecutive tosses should raise wariness: {peak_wary}");
        assert_eq!(retreat.clip, ClipId::Run);

        // Over 4 minutes of calm time, both affection and wariness decay substantially.
        for i in 0..240 {
            brain.decide(make_world(7.0 + i as f64, 1.0), prefs, Stimulus::None);
        }
        assert!(brain.affection() < peak_aff * 0.25);
        assert!(brain.wariness() < peak_wary * 0.15);
    }

    #[test]
    fn sleepy_zero_never_enters_natural_sleep() {
        let areas = single_screen();
        let mut brain = Brain::new(1234);
        let prefs = Character {
            sleepy: 0,
            ..lazy_prefs()
        };
        let mut pos = Point { x: 800.0, y: 500.0 };
        for i in 0..3600 {
            // 30 minutes at 0.5s ticks
            let w = World {
                now: i as f64 * 0.5,
                dt: 0.5,
                scale: 1.0,
                center: pos,
                pointer: Point { x: 100.0, y: 100.0 },
                areas: &areas,
                footprint: Point { x: 40.0, y: 40.0 },
                rest: Point { x: 1840.0, y: 960.0 },
            };
            let intent = brain.decide(w, prefs, Stimulus::None);
            assert!(
                !matches!(intent.clip, ClipId::LieDown | ClipId::Sleep),
                "sleepy=0 must never naturally sleep, got {:?} at t={}s",
                intent.clip,
                w.now
            );
            pos = step_pos(pos, intent.target, intent.clip, 0.5);
        }
    }
}
