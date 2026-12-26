use super::*;
use windows::Win32::{
    Foundation::{BOOL, RECT},
    Graphics::Gdi::{EnumDisplayMonitors, HMONITOR},
};
type Pt = (f32, f32);
fn distance(a: Pt, b: Pt) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
unsafe extern "system" fn screen(_: HMONITOR, _: HDC, r: *mut RECT, p: LPARAM) -> BOOL {
    (*(p.0 as *mut Vec<RECT>)).push(*r);
    BOOL(1)
}
pub(super) fn screens() -> Vec<RECT> {
    let mut v = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(screen),
            LPARAM(&mut v as *mut Vec<RECT> as isize),
        );
    }
    v
}
fn closest(r: &RECT, p: Pt) -> Pt {
    (
        p.0.clamp(r.left as f32, r.right as f32 - 1.),
        p.1.clamp(r.top as f32, r.bottom as f32 - 1.),
    )
}
fn inside(rects: &[RECT], p: Pt) -> Pt {
    rects
        .iter()
        .map(|r| closest(r, p))
        .min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p)))
        .unwrap_or(p)
}
// Find the shared edge on the shortest connected route to the destination monitor.
fn waypoint(rects: &[RECT], p: Pt, end: Pt, margin: f32) -> Pt {
    let index = |q| rects.iter().position(|r| closest(r, q) == q);
    let (Some(src), Some(dst)) = (index(p), index(end)) else {
        return end;
    };
    if src == dst {
        return end;
    }
    let mut parent = vec![usize::MAX; rects.len()];
    parent[dst] = dst;
    let mut todo = std::collections::VecDeque::from([dst]);
    while let Some(i) = todo.pop_front() {
        for (j, b) in rects.iter().enumerate() {
            if parent[j] != usize::MAX {
                continue;
            }
            let a = rects[i];
            let l = a.left.max(b.left);
            let r = a.right.min(b.right);
            let t = a.top.max(b.top);
            let d = a.bottom.min(b.bottom);
            if l > r || t > d {
                continue;
            }
            if j == src {
                let along = |v: f32, lo: i32, hi: i32| {
                    let m = margin.min((hi - lo) as f32 * 0.45);
                    v.clamp(lo as f32 + m, hi as f32 - m)
                };
                if l == r {
                    return (
                        if a.left == l {
                            l as f32 + 3.
                        } else {
                            l as f32 - 3.
                        },
                        along(end.1, t, d),
                    );
                }
                return (
                    along(end.0, l, r),
                    if a.top == t {
                        t as f32 + 3.
                    } else {
                        t as f32 - 3.
                    },
                );
            }
            parent[j] = i;
            todo.push_back(j);
        }
    }
    end
}

pub(super) struct Chase {
    pos: Pt,
    vel: Pt,
    seed: u32,
    wait: f32,
    running: bool,
    arrival: u8,
    boost: f32,
    play: f32,
    last_click: f64,
    pub quiet_paw: bool,
    parking: bool,
    settled: Pt,
    rest: [f32; 3],
    screens: Vec<RECT>,
}
impl Chase {
    pub fn new(pos: Pt) -> Self {
        let mut s = Self {
            pos,
            vel: (0., 0.),
            seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos()
                | 1,
            wait: -1.,
            running: false,
            arrival: 0,
            boost: 0.,
            play: 0.,
            last_click: -1000.,
            quiet_paw: false,
            parking: false,
            settled: pos,
            rest: [0.; 3],
            screens: screens(),
        };
        s.reset_rest();
        s
    }
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16777216.
    }
    fn reset_rest(&mut self) {
        self.rest = [
            3. + 5. * self.random(),
            8. + 7. * self.random(),
            15. + 15. * self.random(),
        ];
        self.play = 15. + 30. * self.random();
    }
    pub fn refresh(&mut self) {
        self.screens = screens();
    }
    pub fn reset(&mut self, p: Pt) {
        self.pos = p;
        self.settled = p;
        self.vel = (0., 0.);
        self.wait = -1.;
        self.boost = 0.;
        self.running = false;
        self.parking = false;
        self.quiet_paw = false;
    }
    pub fn trip(
        &mut self,
        cat: &mut CatController,
        end: Pt,
        scale: f32,
        dt: f32,
        now: f64,
    ) -> bool {
        let p = inside(&self.screens, end);
        let target = waypoint(&self.screens, self.pos, p, 50. * scale);
        let dist = distance(self.pos, target);
        let fraction =
            (dt * (dist * 8.).clamp(100. * scale, 900. * scale) / dist.max(0.01)).min(1.);
        let next = (
            self.pos.0 + (target.0 - self.pos.0) * fraction,
            self.pos.1 + (target.1 - self.pos.1) * fraction,
        );
        self.pos = inside(&self.screens, next);
        if distance(self.pos, next) > 0.5 && target == p {
            self.pos = next;
        }
        cat.pointer_move(self.pos.0, self.pos.1, Some(now));
        distance(self.pos, p) < 2. * scale
    }
    pub fn contact(
        &mut self,
        cat: &mut CatController,
        mouse: Pt,
        scale: f32,
        now: f64,
        attached: bool,
    ) -> bool {
        let reach = if attached { 132. } else { 60. } * scale;
        if distance(cat.root_screen(), mouse) > reach
            || matches!(
                cat.state(),
                ClipId::SpinFall | ClipId::Purr360 | ClipId::Wake
            )
        {
            return false;
        }
        if !attached {
            cat.reset_gestures();
            if !cat.grab(2., 0., f64::INFINITY) {
                return false;
            }
        }
        self.reset(mouse);
        cat.pointer_move(mouse.0, mouse.1, Some(now));
        true
    }
    pub fn click(
        &mut self,
        cat: &mut CatController,
        side: PawSide,
        p: Pt,
        scale: f32,
        now: f64,
    ) -> bool {
        self.quiet_paw = false;
        let near = distance(cat.root_screen(), p) < 64. * scale;
        let repeat = now - self.last_click < 260.;
        self.last_click = now;
        if near {
            if !matches!(
                cat.state(),
                ClipId::PawBoth | ClipId::PawLeft | ClipId::PawRight
            ) {
                cat.real_click = Some(p);
                cat.press(side, None, None, Some(now));
            }
        } else {
            self.boost = 1.2;
            self.wait = 0.;
            self.arrival = 3;
            if repeat {
                cat.alert();
            }
        }
        near
    }
    pub fn tick(
        &mut self,
        c: &AppConfig,
        cat: &mut CatController,
        mouse: Pt,
        scale: f32,
        dt: f32,
        now: f64,
        drag: bool,
        park: Option<Pt>,
    ) {
        cat.lazy_input = c.lazy;
        if !c.lazy && park.is_none() {
            cat.rest_schedule = None;
            cat.gaze = None;
            cat.flourish = 0.;
            self.running = false;
            self.wait = -1.;
            self.vel = (0., 0.);
            self.pos = mouse;
            self.parking = false;
            cat.pointer_move(mouse.0, mouse.1, Some(now));
            return;
        }
        if cat.rest_schedule.is_none() {
            self.pos = cat.aim();
            self.settled = self.pos;
        }
        cat.rest_schedule = Some(self.rest);
        if !matches!(
            cat.state(),
            ClipId::PawBoth | ClipId::PawLeft | ClipId::PawRight
        ) {
            self.quiet_paw = false;
        }
        let state = cat.state();
        let goal = inside(&self.screens, park.unwrap_or(mouse));
        let parking = park.is_some();
        if parking != self.parking {
            self.vel = (0., 0.);
            self.running = false;
            self.wait = -1.;
            self.boost = 0.;
            self.parking = parking;
            self.settled = self.pos;
        }
        let body = 64. * scale;
        let dist = distance(self.pos, goal);
        let radius = if parking {
            body * 0.25
        } else {
            body * c.radius as f32 / 100.
        };
        cat.gaze = Some(goal);
        if !drag && !parking && cat.real_motion(mouse.0, mouse.1, now) {
            self.wait = 0.;
        }
        self.boost = (self.boost - dt).max(0.);
        let busy = matches!(state, ClipId::SpinFall | ClipId::Purr360 | ClipId::Wake);
        let near = distance(self.settled, goal) < radius
            && distance(cat.root_screen(), goal) < radius + body * 0.85;
        if drag {
            self.wait = 0.;
            self.arrival = 3;
        }
        if !self.running && !busy {
            if near && self.boost == 0. && !drag {
                self.wait = -1.;
            } else {
                if self.wait < 0. {
                    let base = match state {
                        ClipId::Sleep => 2.,
                        ClipId::LieDown => 1.,
                        ClipId::Sit => 0.5,
                        ClipId::Walk => 0.1,
                        ClipId::Run => 0.,
                        _ => 0.2,
                    };
                    self.wait = base * (1. + self.random()) * (c.patience as f32 / 60.);
                    if parking || drag {
                        self.wait = 0.;
                    }
                }
                self.wait -= dt;
                if self.wait <= 0. {
                    self.running = true;
                    self.wait = -1.;
                    self.reset_rest();
                    self.arrival = if parking || drag || self.boost > 0. {
                        3
                    } else {
                        match self.random() {
                            v if v < 0.60 => 0,
                            v if v < 0.85 => 1,
                            _ => 2,
                        }
                    };
                    if matches!(state, ClipId::Sleep | ClipId::LieDown | ClipId::Sit) {
                        cat.alert();
                    }
                }
            }
        }
        if !self.running
            && !parking
            && c.playful
            && !busy
            && matches!(state, ClipId::Sit | ClipId::Idle | ClipId::Sleep)
        {
            self.play -= dt;
            if self.play <= 0. {
                self.play = 15. + 30. * self.random();
                cat.flourish = 1.;
                cat.stretch_idle = self.random() < 0.4;
            }
        }
        cat.flourish = if self.running || !c.playful || parking {
            0.
        } else {
            (cat.flourish - dt / 1.55).max(0.)
        };
        if self.running && !busy {
            let point = waypoint(&self.screens, self.pos, goal, body * 0.68);
            let d = distance(point, self.pos);
            let dir = (
                (point.0 - self.pos.0) / d.max(0.001),
                (point.1 - self.pos.1) / d.max(0.001),
            );
            let gap = if self.arrival == 0 && point == goal {
                (body * 0.32).min(radius * 0.45)
            } else {
                0.
            };
            let factor = c.speed as f32 * 0.01;
            let units = dist / body;
            let rate = if units > 12. {
                13.
            } else if units > 6. {
                8. + (units - 6.) * 0.8
            } else if units > 3. {
                3.2 + (units - 3.) * 1.6
            } else {
                1.4 + units * 0.55
            };
            let cap = body * 13. * factor;
            let desired = (body * rate * factor * if self.boost > 0. { 1.7 } else { 1. })
                .min(cap)
                .min((d - gap).max(0.) * 10.);
            let dv = (dir.0 * desired - self.vel.0, dir.1 * desired - self.vel.1);
            let turn = self.vel.0 * dir.0 + self.vel.1 * dir.1 < 0.;
            let k = (1. - (-dt / if turn { 0.105 } else { 0.065 }).exp())
                .min(cap * dt * 8. / dv.0.hypot(dv.1).max(0.001));
            self.vel.0 += k * dv.0;
            self.vel.1 += k * dv.1;
            if self.arrival == 2 && dist < body * 0.32 {
                self.vel = (dir.0 * cap * 0.52, dir.1 * cap * 0.52);
                self.arrival = 3;
            }
            let next = (self.pos.0 + self.vel.0 * dt, self.pos.1 + self.vel.1 * dt);
            self.pos = inside(&self.screens, next);
            // Disconnected displays have no shared edge. Continue across the virtual gap.
            if point == goal && distance(self.pos, next) > 0.5 {
                self.pos = next;
            }
            if dist <= gap + 2.5 * scale && self.vel.0.hypot(self.vel.1) < 35. * scale {
                self.running = false;
                self.settled = goal;
                self.boost = 0.;
                self.vel = (0., 0.);
                if !parking
                    && self.arrival == 1
                    && !drag
                    && distance(cat.root_screen(), goal) < body
                    && !matches!(state, ClipId::PawLeft | ClipId::PawRight | ClipId::PawBoth)
                {
                    self.quiet_paw = true;
                    cat.real_click = Some(goal);
                    cat.trigger(ClipId::PawLeft);
                }
            }
        }
        cat.pointer_move(self.pos.0, self.pos.1, Some(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (AppConfig, Chase, CatController) {
        let mut c = AppConfig::default();
        c.playful = false;
        let mut f = Chase::new((200., 200.));
        f.seed = 111;
        f.screens = vec![RECT {
            left: 0,
            top: 0,
            right: 3000,
            bottom: 1800,
        }];
        let mut cat = CatController::new(200., 200., 1.);
        cat.set_bounds_rect(0., 0., 3000., 1800.);
        (c, f, cat)
    }
    fn step(c: &AppConfig, f: &mut Chase, cat: &mut CatController, p: Pt, i: i32) {
        let t = i as f64 * 1000. / 60.;
        f.tick(c, cat, p, 1., 1. / 60., t, false, None);
        cat.update(1. / 60., Some(t));
    }
    #[test]
    fn contact_requires_proximity_and_tracks() {
        let (_, mut f, mut cat) = setup();
        assert!(!f.contact(&mut cat, (900., 200.), 1., 1., false));
        assert!(f.contact(&mut cat, (200., 200.), 1., 2., false));
        for n in 1..30 {
            let p = (200. + 12. * n as f32, 200.);
            assert!(f.contact(&mut cat, p, 1., n as f64 * 16., true));
            cat.update(0.016, None);
            assert_eq!(cat.aim(), p);
        }
        assert!(!f.contact(&mut cat, (1500., 200.), 1., 500., true));
    }
    #[test]
    fn lazy_click_coordinates() {
        let (c, mut f, mut cat) = setup();
        step(&c, &mut f, &mut cat, (200., 200.), 0);
        let p = cat.root_screen();
        assert!(f.click(&mut cat, PawSide::Left, p, 1., 1.));
        let mut hit = false;
        for i in 1..60 {
            step(&c, &mut f, &mut cat, p, i);
            for e in cat.take_events() {
                if let ControllerEvent::Hit { x, y, .. } = e {
                    assert_eq!((x, y), p);
                    hit = true;
                }
            }
        }
        assert!(hit);
    }
    #[test]
    fn nap_keeps_active_frames_through_blend() {
        for hz in [60, 120] {
            let (_, _, mut cat) = setup();
            cat.nap();
            let mut lie = false;
            let mut blending = false;
            for i in 0..hz * 5 {
                cat.update(1. / hz as f32, Some(i as f64 * 1000. / hz as f64));
                if cat.state() == ClipId::LieDown {
                    assert!(!cat.sleep_settled());
                    lie = true;
                }
                blending |= cat.state() == ClipId::Sleep && !cat.sleep_settled();
            }
            assert!(lie && blending && cat.sleep_settled());
        }
    }
    #[test]
    fn nap_trip_and_return() {
        let (_, mut f, mut cat) = setup();
        cat.reset_for_trip();
        let mut arrived = false;
        for i in 1..480 {
            if !arrived && f.trip(&mut cat, (1650., 900.), 1., 1. / 60., i as f64 * 16.) {
                cat.nap();
                arrived = true;
            }
            cat.update(1. / 60., Some(i as f64 * 16.));
        }
        assert!(arrived);
        assert_eq!(cat.state(), ClipId::Sleep);
        assert!(distance(cat.root_screen(), (1650., 900.)) < 65.);
    }
    #[test]
    fn lag_cap_arrive() {
        let (c, mut f, mut cat) = setup();
        let target = (1670., 210.);
        for i in 0..450 {
            let prev = f.pos;
            step(&c, &mut f, &mut cat, target, i);
            assert!(distance(prev, f.pos) <= 14.);
            if i < 10 {
                assert_eq!(f.pos, (200., 200.));
            }
        }
        assert!(
            distance(cat.root_screen(), target) < 80.,
            "{:?}",
            cat.root_screen()
        );
        assert!(!f.running);
    }
    #[test]
    fn rest_wake() {
        let (c, mut f, mut cat) = setup();
        let mut sit = false;
        let mut lie = false;
        for i in 0..1980 {
            step(&c, &mut f, &mut cat, (205., 198.), i);
            sit |= cat.state() == ClipId::Sit;
            lie |= cat.state() == ClipId::LieDown;
        }
        assert!(sit && lie);
        assert_eq!(cat.state(), ClipId::Sleep);
        for i in 1980..2040 {
            step(&c, &mut f, &mut cat, (1300., 210.), i);
        }
        assert_eq!(cat.state(), ClipId::Sleep);
        for i in 2040..2460 {
            step(&c, &mut f, &mut cat, (1300., 210.), i);
        }
        assert!(distance(cat.root_screen(), (1300., 210.)) < 80.);
    }
    #[test]
    fn monitor_route() {
        let (c, mut f, mut cat) = setup();
        f.screens = vec![
            RECT {
                left: 0,
                top: 0,
                right: 900,
                bottom: 800,
            },
            RECT {
                left: 900,
                top: 580,
                right: 1800,
                bottom: 1780,
            },
        ];
        for i in 0..550 {
            step(&c, &mut f, &mut cat, (1500., 1600.), i);
            assert_eq!(f.pos, inside(&f.screens, f.pos));
        }
        assert!(distance(f.pos, (1500., 1600.)) < 30., "{:?}", f.pos);
    }
    #[test]
    fn mode_and_click() {
        let (mut c, mut f, mut cat) = setup();
        assert!(!f.click(&mut cat, PawSide::Left, (1500., 200.), 1., 1.));
        step(&c, &mut f, &mut cat, (1500., 200.), 1);
        assert!(f.running);
        c.lazy = false;
        step(&c, &mut f, &mut cat, (123., 456.), 2);
        assert_eq!(cat.aim(), (123., 456.));
        assert!(cat.rest_schedule.is_none());
    }
}
