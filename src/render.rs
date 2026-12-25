use std::f32::consts::{PI, TAU};

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::config::Coat;
use crate::state::{CatAnim, CatState, RippleKind};

/// Base logical canvas size (at scale = 1.0, DPI = 1.0).
pub const CANVAS_LOGICAL: f32 = 160.0;
/// Anchor X inside the logical canvas where the cat's center stands.
pub const ANCHOR_X: f32 = 80.0;
/// Anchor Y inside the logical canvas where the cat's ground contact sits.
pub const ANCHOR_Y: f32 = 104.0;

#[derive(Clone, Copy)]
struct Palette {
    body: Color,
    shade: Color,
    belly: Color,
    marking: Color,
    marking2: Color,
    ear_inner: Color,
    eye_ring: Color,
    eye_pupil: Color,
    nose: Color,
    paw_pad: Color,
    whisker: Color,
    /// Subtle continuous outer fur contour (drawn seamlessly inside the white sticker border).
    fur_rim: Option<Color>,
    has_tabby: bool,
    has_calico: bool,
    has_tuxedo: bool,
    black_ring_eyes: bool,
}

fn palette_for(coat: Coat) -> Palette {
    match coat {
        Coat::Black => Palette {
            body: rgba(20, 21, 27, 255),
            shade: rgba(34, 36, 46, 255),
            belly: rgba(28, 30, 38, 255),
            marking: rgba(36, 38, 48, 255),
            marking2: rgba(36, 38, 48, 255),
            ear_inner: rgba(66, 54, 70, 255),
            eye_ring: rgba(250, 196, 58, 255),
            eye_pupil: rgba(16, 16, 22, 255),
            nose: rgba(235, 132, 152, 225),
            paw_pad: rgba(246, 154, 176, 255),
            whisker: rgba(74, 78, 96, 185),
            fur_rim: None,
            has_tabby: false,
            has_calico: false,
            has_tuxedo: false,
            black_ring_eyes: true,
        },
        Coat::Orange => Palette {
            body: rgba(240, 142, 62, 255),
            shade: rgba(214, 112, 42, 255),
            belly: rgba(253, 234, 206, 255),
            marking: rgba(182, 84, 24, 255),
            marking2: rgba(182, 84, 24, 255),
            ear_inner: rgba(248, 178, 182, 255),
            eye_ring: rgba(68, 168, 98, 255),
            eye_pupil: rgba(24, 22, 26, 255),
            nose: rgba(236, 124, 134, 255),
            paw_pad: rgba(244, 154, 168, 255),
            whisker: rgba(154, 82, 36, 175),
            fur_rim: Some(rgba(176, 86, 30, 160)),
            has_tabby: true,
            has_calico: false,
            has_tuxedo: false,
            black_ring_eyes: false,
        },
        Coat::Calico => Palette {
            body: rgba(250, 244, 234, 255),
            shade: rgba(230, 220, 205, 255),
            belly: rgba(255, 252, 248, 255),
            marking: rgba(234, 134, 58, 255),
            marking2: rgba(46, 40, 42, 255),
            ear_inner: rgba(247, 174, 184, 255),
            eye_ring: rgba(232, 168, 52, 255),
            eye_pupil: rgba(24, 22, 26, 255),
            nose: rgba(240, 138, 152, 255),
            paw_pad: rgba(246, 160, 174, 255),
            whisker: rgba(130, 120, 114, 165),
            fur_rim: Some(rgba(150, 138, 128, 175)),
            has_tabby: false,
            has_calico: true,
            has_tuxedo: false,
            black_ring_eyes: false,
        },
        Coat::Tuxedo => Palette {
            body: rgba(28, 30, 38, 255),
            shade: rgba(44, 47, 60, 255),
            belly: rgba(248, 249, 252, 255),
            marking: rgba(248, 249, 252, 255),
            marking2: rgba(248, 249, 252, 255),
            ear_inner: rgba(240, 166, 178, 255),
            eye_ring: rgba(120, 212, 132, 255),
            eye_pupil: rgba(20, 22, 28, 255),
            nose: rgba(244, 146, 162, 255),
            paw_pad: rgba(246, 156, 172, 255),
            whisker: rgba(210, 215, 228, 180),
            fur_rim: None,
            has_tabby: false,
            has_calico: false,
            has_tuxedo: true,
            black_ring_eyes: false,
        },
        Coat::White => Palette {
            body: rgba(248, 249, 253, 255),
            shade: rgba(224, 228, 242, 255),
            belly: rgba(255, 255, 255, 255),
            marking: rgba(228, 232, 244, 255),
            marking2: rgba(228, 232, 244, 255),
            ear_inner: rgba(248, 176, 192, 255),
            eye_ring: rgba(96, 178, 244, 255),
            eye_pupil: rgba(24, 34, 52, 255),
            nose: rgba(244, 148, 168, 255),
            paw_pad: rgba(248, 166, 184, 255),
            whisker: rgba(154, 162, 184, 165),
            fur_rim: Some(rgba(142, 150, 172, 195)),
            has_tabby: false,
            has_calico: false,
            has_tuxedo: false,
            black_ring_eyes: false,
        },
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[derive(Clone, Copy)]
struct CubicCurve {
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
}

impl CubicCurve {
    fn to_path(self) -> Path {
        let mut pb = PathBuilder::new();
        pb.move_to(self.p0.0, self.p0.1);
        pb.cubic_to(self.p1.0, self.p1.1, self.p2.0, self.p2.1, self.p3.0, self.p3.1);
        pb.finish().unwrap()
    }

    fn eval(self, u: f32) -> (f32, f32) {
        let inv = 1.0 - u;
        let a = inv * inv * inv;
        let b = 3.0 * inv * inv * u;
        let c = 3.0 * inv * u * u;
        let d = u * u * u;
        (
            a * self.p0.0 + b * self.p1.0 + c * self.p2.0 + d * self.p3.0,
            a * self.p0.1 + b * self.p1.1 + c * self.p2.1 + d * self.p3.1,
        )
    }

    fn tangent(self, u: f32) -> (f32, f32) {
        let inv = 1.0 - u;
        let dx = 3.0 * inv * inv * (self.p1.0 - self.p0.0)
            + 6.0 * inv * u * (self.p2.0 - self.p1.0)
            + 3.0 * u * u * (self.p3.0 - self.p2.0);
        let dy = 3.0 * inv * inv * (self.p1.1 - self.p0.1)
            + 6.0 * inv * u * (self.p2.1 - self.p1.1)
            + 3.0 * u * u * (self.p3.1 - self.p2.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        (dx / len, dy / len)
    }
}

/// Render the full cat frame (ripples + shadow + sticker outline + cat + VFX) into `pixmap`.
pub fn render_cat(
    pixmap: &mut Pixmap,
    state: &CatState,
    coat: Coat,
    total_scale: f32,
    show_ripples: bool,
) {
    pixmap.fill(Color::TRANSPARENT);

    let pal = palette_for(coat);
    let tf = Transform::from_scale(total_scale, total_scale);

    // 1. Click ripples (relative to the cat's screen anchor)
    if show_ripples {
        for r in &state.ripples {
            let rx = ANCHOR_X + (r.x - state.x) / total_scale;
            let ry = ANCHOR_Y + (r.y - state.y) / total_scale;
            if rx > -30.0 && rx < CANVAS_LOGICAL + 30.0 && ry > -30.0 && ry < CANVAS_LOGICAL + 30.0 {
                let u = (r.age / r.duration).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u) * (1.0 - u);
                let radius = 4.0 + ease * 19.0;
                let alpha = ((1.0 - u) * 0.78 * 255.0) as u8;
                let col = match r.kind {
                    RippleKind::Left => rgba(250, 198, 66, alpha),
                    RippleKind::Right => rgba(110, 168, 250, alpha),
                    RippleKind::Middle => rgba(248, 122, 152, alpha),
                };
                if let Some(p) = circle_path(rx, ry, radius) {
                    let mut paint = Paint::default();
                    paint.set_color(col);
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: 2.8 * (1.0 - u * 0.55),
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&p, &paint, &stroke, tf, None);
                }
            }
        }
    }

    // Special compact poses handled cleanly by dedicated pose builders
    match state.anim {
        CatAnim::Roll => {
            render_roll_pose(pixmap, state, &pal, tf);
            return;
        }
        CatAnim::Sleep | CatAnim::LieDown => {
            render_sleep_pose(pixmap, state, &pal, tf);
            return;
        }
        CatAnim::Dizzy => {
            render_dizzy_pose(pixmap, state, &pal, tf);
            return;
        }
        _ => {}
    }

    // Standard articulated standing / walking / running / sitting / paw-swat / meow / purr / loading pose
    let cos_a = state.facing_angle.cos();
    let sin_a = state.facing_angle.sin();
    let dir = if cos_a >= 0.0 { 1.0 } else { -1.0 };
    let side = cos_a.abs().clamp(0.0, 1.0);
    let back_view = sin_a < -0.48
        && !matches!(
            state.anim,
            CatAnim::LeftPaw
                | CatAnim::RightPaw
                | CatAnim::BothPaws
                | CatAnim::Meow
                | CatAnim::Purr
                | CatAnim::Loading
                | CatAnim::Sit
        );

    let t = state.total_time;
    let at = state.anim_time;
    let breathe = (t * 2.8).sin();

    // Subtle purr vibration
    let purr_vib = if state.anim == CatAnim::Purr {
        (t * 42.0).sin() * 0.9
    } else {
        0.0
    };

    // Body lunge toward click spot during paw swat
    let swat_progress = if matches!(state.anim, CatAnim::LeftPaw | CatAnim::RightPaw | CatAnim::BothPaws)
        && state.state_duration > 0.0
    {
        let u = (at / state.state_duration).clamp(0.0, 1.0);
        (u * PI).sin()
    } else {
        0.0
    };
    let lunge_x = (state.swat_dx / total_scale.max(0.5)).clamp(-10.0, 10.0) * swat_progress * 0.45;
    let lunge_y = (state.swat_dy / total_scale.max(0.5)).clamp(-8.0, 8.0) * swat_progress * 0.35;

    let is_sit = matches!(state.anim, CatAnim::Sit | CatAnim::Loading);
    let is_walk = state.anim == CatAnim::Walk;
    let is_run = state.anim == CatAnim::Run;
    let is_wake = state.anim == CatAnim::WakeUp;
    let is_drag = state.anim == CatAnim::Drag;

    let cx = ANCHOR_X + purr_vib + lunge_x;
    let cy = ANCHOR_Y + lunge_y;

    let (bob_y, stride_amp, body_rx, body_ry, body_cy_off) = if is_run {
        let g = state.walk_cycle;
        (-g.sin().abs() * 5.2, 11.5, 19.5 + 3.5 * side, 12.2, -17.0)
    } else if is_walk {
        let g = state.walk_cycle;
        (-g.sin().abs() * 2.6, 7.2, 16.5 + 3.0 * side, 12.8, -16.5)
    } else if is_sit {
        (0.0, 0.0, 14.5 + 1.8 * side, 15.8, -16.2)
    } else if is_wake {
        let u = (at / state.state_duration.max(0.1)).clamp(0.0, 1.0);
        let stretch = (u * PI).sin();
        (-stretch * 2.0, 0.0, 18.0 + 4.0 * side * stretch, 11.5, -15.5)
    } else if is_drag {
        ((t * 14.0).sin() * 1.1, 3.0, 16.8 + 2.5 * side, 12.2, -14.8)
    } else {
        (breathe * 0.6, 0.0, 16.0 + 2.8 * side, 13.0 + breathe * 0.35, -16.2)
    };

    // Draw ground drop shadow first
    let shadow_rx = (body_rx + 5.0) * (1.0 - (-bob_y) * 0.025);
    let shadow_ry = 5.2;
    draw_ground_shadow(pixmap, cx, ANCHOR_Y + 2.5, shadow_rx, shadow_ry, tf);

    // Head position
    let head_forward = if is_sit {
        dir * side * 5.5
    } else if is_wake {
        dir * side * 14.5
    } else {
        dir * side * 12.5
    };
    let head_y_base = if is_sit {
        cy - 32.5 + breathe * 0.5
    } else if state.anim == CatAnim::Meow {
        cy - 30.5 - (at * 8.0).sin().abs() * 2.2
    } else if is_wake {
        cy - 23.0
    } else {
        cy - 28.0 + bob_y * 0.85
    };
    let head_x = cx + head_forward;
    let head_y = head_y_base;
    let head_rx = 14.8;
    let head_ry = 13.0;

    let body_x = cx - dir * side * (if is_sit { 2.0 } else { 3.5 });
    let body_y = cy + body_cy_off + bob_y;

    // Exact cubic Bezier tail (so tabby rings sit precisely on the curve!)
    let tail_root_x = body_x - dir * side * (body_rx - 3.5);
    let tail_root_y = body_y + (if is_sit { 6.5 } else { -2.0 });
    let tail_wave = if is_run {
        (t * 14.0).sin() * 5.0
    } else if state.anim == CatAnim::Purr || state.anim == CatAnim::Meow {
        (t * 9.0).sin() * 6.5
    } else {
        (t * 3.0).sin() * 4.5
    };
    let tail_curve = build_tail_curve(tail_root_x, tail_root_y, dir, side, is_sit, is_run, back_view, tail_wave);
    let tail_path = tail_curve.to_path();

    // 4 legs
    let gait = state.walk_cycle;
    let s1 = gait.sin() * stride_amp;
    let s2 = (gait + PI).sin() * stride_amp;
    let l1 = gait.cos().max(0.0) * (if is_run { 5.2 } else if is_walk { 3.2 } else { 0.0 });
    let l2 = (gait + PI).cos().max(0.0) * (if is_run { 5.2 } else if is_walk { 3.2 } else { 0.0 });

    let rear_x = body_x - dir * side * (body_rx * 0.58) - (1.0 - side) * 6.5;
    let front_x = body_x + dir * side * (body_rx * 0.52) + (1.0 - side) * 6.0;
    let hip_y = body_y + 5.5;
    let ground_y = cy - 1.0;

    let leg_back_far = build_leg_path(
        rear_x + dir * 2.5 * side + (1.0 - side) * 1.5,
        hip_y - 1.0,
        rear_x + dir * (2.5 * side + s2 * side) + (1.0 - side) * 1.5,
        ground_y - l2,
        is_sit,
    );
    let leg_back_near = build_leg_path(
        rear_x - dir * 2.2 * side,
        hip_y,
        rear_x - dir * (2.2 * side - s1 * side),
        ground_y - l1,
        is_sit,
    );

    let left_paw_lift = match state.anim {
        CatAnim::LeftPaw | CatAnim::BothPaws => swat_progress,
        CatAnim::Drag => 0.55,
        _ => 0.0,
    };
    let right_paw_lift = match state.anim {
        CatAnim::RightPaw | CatAnim::BothPaws => swat_progress,
        CatAnim::Drag => 0.55,
        _ => 0.0,
    };

    let (front_far_start, front_far_end) = front_paw_endpoints(
        front_x - dir * 3.0 * side - (1.0 - side) * 11.0,
        hip_y - 0.5,
        ground_y,
        dir,
        side,
        s1,
        l1,
        if dir >= 0.0 { left_paw_lift } else { right_paw_lift },
        is_sit,
        is_wake,
    );
    let (front_near_start, front_near_end) = front_paw_endpoints(
        front_x + dir * 2.0 * side,
        hip_y + 0.5,
        ground_y,
        dir,
        side,
        s2,
        l2,
        if dir >= 0.0 { right_paw_lift } else { left_paw_lift },
        is_sit,
        is_wake,
    );

    let leg_front_far = build_limb_capsule(front_far_start.0, front_far_start.1, front_far_end.0, front_far_end.1);
    let leg_front_near = build_limb_capsule(front_near_start.0, front_near_start.1, front_near_end.0, front_near_end.1);

    let torso_path = build_torso_path(body_x, body_y, body_rx, body_ry, is_sit);
    let head_path = build_head_path(head_x, head_y, head_rx, head_ry);
    let ear_tilt = if is_run { -0.22 } else if state.anim == CatAnim::Meow { 0.14 } else { 0.0 };
    let (ear_l, ear_l_in) = build_ear_paths(head_x, head_y, head_rx, head_ry, -1.0, dir, side, ear_tilt);
    let (ear_r, ear_r_in) = build_ear_paths(head_x, head_y, head_rx, head_ry, 1.0, dir, side, ear_tilt);

    let filled_parts = [&torso_path, &head_path, &ear_l, &ear_r];
    let limb_parts = [
        (&tail_path, 6.2),
        (&leg_back_far, 6.8),
        (&leg_back_near, 6.8),
        (&leg_front_far, 6.8),
        (&leg_front_near, 6.8),
    ];

    // =========================================================================
    // PASS 1: Unified sticker shadow + crisp white border + seamless fur rim
    // =========================================================================
    let sticker_pad = 3.8;
    let rim_tf = Transform::from_translate(0.0, 1.0).post_concat(tf);
    draw_silhouette_pass(pixmap, &filled_parts, &limb_parts, rgba(22, 26, 40, 44), sticker_pad + 1.1, rim_tf);
    draw_silhouette_pass(pixmap, &filled_parts, &limb_parts, Color::WHITE, sticker_pad, tf);
    // Seamless outer fur contour for light coats (White / Calico / Orange) — ZERO internal seams!
    if let Some(fur_rim) = pal.fur_rim {
        draw_silhouette_pass(pixmap, &filled_parts, &limb_parts, fur_rim, 0.95, tf);
    }

    // =========================================================================
    // PASS 2: Colored cat body (depth sorted & cleanly masked markings)
    // =========================================================================
    let leg_w = 6.8;
    let tail_w = 6.2;

    if back_view {
        stroke_limb(pixmap, &leg_front_far, pal.shade, leg_w, tf);
        stroke_limb(pixmap, &leg_front_near, pal.shade, leg_w, tf);
        fill_shape(pixmap, &ear_l, pal.body, tf);
        fill_shape(pixmap, &ear_r, pal.body, tf);
        fill_shape(pixmap, &head_path, pal.body, tf);
        stroke_limb(pixmap, &leg_back_far, pal.shade, leg_w, tf);
        stroke_limb(pixmap, &leg_back_near, pal.body, leg_w, tf);
        fill_shape(pixmap, &torso_path, pal.body, tf);
        draw_coat_markings_torso(pixmap, &torso_path, body_x, body_y, body_rx, body_ry, dir, side, &pal, tf);
        stroke_limb(pixmap, &tail_path, pal.body, tail_w, tf);
        if pal.has_tabby {
            draw_tail_rings_on_curve(pixmap, tail_curve, tail_w, pal.marking, tf);
        }
    } else {
        // Tail & far legs
        stroke_limb(pixmap, &tail_path, pal.body, tail_w, tf);
        if pal.has_tabby {
            draw_tail_rings_on_curve(pixmap, tail_curve, tail_w, pal.marking, tf);
        }
        stroke_limb(pixmap, &leg_back_far, pal.shade, leg_w, tf);
        stroke_limb(pixmap, &leg_front_far, pal.shade, leg_w, tf);
        if pal.has_tuxedo {
            draw_mitten(pixmap, front_far_end.0, front_far_end.1, pal.belly, tf);
        }

        // Torso + clipped markings
        fill_shape(pixmap, &torso_path, pal.body, tf);
        draw_coat_markings_torso(pixmap, &torso_path, body_x, body_y, body_rx, body_ry, dir, side, &pal, tf);

        // Near legs
        stroke_limb(pixmap, &leg_back_near, pal.body, leg_w, tf);
        stroke_limb(pixmap, &leg_front_near, pal.body, leg_w, tf);
        if pal.has_tuxedo {
            draw_mitten(pixmap, front_near_end.0, front_near_end.1, pal.belly, tf);
        }

        // Cute pink paw pads + motion arcs when swatting!
        let near_lift = if dir >= 0.0 { right_paw_lift } else { left_paw_lift };
        let far_lift = if dir >= 0.0 { left_paw_lift } else { right_paw_lift };
        if far_lift > 0.25 {
            draw_paw_pad(pixmap, front_far_end.0, front_far_end.1, pal.paw_pad, tf);
            draw_swat_arcs(pixmap, front_far_end.0, front_far_end.1, dir, far_lift, tf);
        }
        if near_lift > 0.25 {
            draw_paw_pad(pixmap, front_near_end.0, front_near_end.1, pal.paw_pad, tf);
            draw_swat_arcs(pixmap, front_near_end.0, front_near_end.1, dir, near_lift, tf);
        }

        // Ears + Head + clipped markings
        fill_shape(pixmap, &ear_l, pal.body, tf);
        fill_shape(pixmap, &ear_r, pal.body, tf);
        fill_shape(pixmap, &ear_l_in, pal.ear_inner, tf);
        fill_shape(pixmap, &ear_r_in, pal.ear_inner, tf);

        fill_shape(pixmap, &head_path, pal.body, tf);
        draw_coat_markings_head(pixmap, &head_path, head_x, head_y, head_ry, dir, side, &pal, tf);

        // Expressive Face
        draw_face(pixmap, head_x, head_y, dir, side, state, &pal, tf);
    }

    // =========================================================================
    // PASS 3: State-specific sticker VFX overlays
    // =========================================================================
    match state.anim {
        CatAnim::Loading => {
            draw_loading_spinner(pixmap, head_x, head_y - 22.0, t, tf);
        }
        CatAnim::Meow => {
            let pop = ((at / 0.16).min(1.0) * PI * 0.5).sin();
            draw_meow_bubble(pixmap, head_x + dir * 20.0, head_y - 24.0 - pop * 4.0, pop, tf);
        }
        CatAnim::Purr => {
            let rise = (at / state.state_duration.max(0.1)).clamp(0.0, 1.0);
            let alpha = ((1.0 - rise * 0.6) * 255.0) as u8;
            draw_heart(pixmap, head_x + dir * 16.0, head_y - 18.0 - rise * 14.0, 5.5, rgba(248, 114, 152, alpha), tf);
        }
        _ => {}
    }
}

/// Curled-up sleeping / lying down loaf pose with floating Zzz!
fn render_sleep_pose(pixmap: &mut Pixmap, state: &CatState, pal: &Palette, tf: Transform) {
    let t = state.total_time;
    let breathe = (t * 1.9).sin();
    let cx = ANCHOR_X;
    let cy = ANCHOR_Y;

    draw_ground_shadow(pixmap, cx, cy + 3.0, 26.0, 6.2, tf);

    let body_rx = 22.5 + breathe * 0.8;
    let body_ry = 13.8 - breathe * 0.5;
    let body = oval_path(cx, cy - 11.5, body_rx, body_ry).unwrap();
    let head_x = cx + 10.5;
    let head_y = cy - 12.5 + breathe * 0.35;
    let head = build_head_path(head_x, head_y, 12.8, 11.2);
    let (ear_l, ear_l_in) = build_ear_paths(head_x, head_y, 12.8, 11.2, -1.0, 1.0, 0.25, -0.1);
    let (ear_r, ear_r_in) = build_ear_paths(head_x, head_y, 12.8, 11.2, 1.0, 1.0, 0.25, -0.1);

    let tail_curve = CubicCurve {
        p0: (cx - 19.0, cy - 8.0),
        p1: (cx - 26.0, cy - 1.0),
        p2: (cx - 10.0, cy + 3.5),
        p3: (cx + 6.0, cy + 0.5),
    };
    let tail = tail_curve.to_path();

    let filled = [&body, &head, &ear_l, &ear_r];
    let limbs = [(&tail, 6.0)];

    let rim_tf = Transform::from_translate(0.0, 1.0).post_concat(tf);
    draw_silhouette_pass(pixmap, &filled, &limbs, rgba(22, 26, 40, 44), 4.8, rim_tf);
    draw_silhouette_pass(pixmap, &filled, &limbs, Color::WHITE, 3.8, tf);
    if let Some(fur_rim) = pal.fur_rim {
        draw_silhouette_pass(pixmap, &filled, &limbs, fur_rim, 0.95, tf);
    }

    fill_shape(pixmap, &body, pal.body, tf);
    draw_coat_markings_torso(pixmap, &body, cx, cy - 11.5, body_rx, body_ry, 1.0, 0.8, pal, tf);
    stroke_limb(pixmap, &tail, pal.shade, 6.0, tf);
    if pal.has_tabby {
        draw_tail_rings_on_curve(pixmap, tail_curve, 6.0, pal.marking, tf);
    }

    fill_shape(pixmap, &ear_l, pal.body, tf);
    fill_shape(pixmap, &ear_r, pal.body, tf);
    fill_shape(pixmap, &ear_l_in, pal.ear_inner, tf);
    fill_shape(pixmap, &ear_r_in, pal.ear_inner, tf);
    fill_shape(pixmap, &head, pal.body, tf);
    draw_coat_markings_head(pixmap, &head, head_x, head_y, 11.2, 1.0, 0.25, pal, tf);

    let eye_col = if pal.black_ring_eyes { pal.eye_ring } else { pal.eye_pupil };
    draw_sleepy_arc(pixmap, head_x - 3.8, head_y + 1.0, 3.0, eye_col, tf);
    draw_sleepy_arc(pixmap, head_x + 4.8, head_y + 1.0, 3.0, eye_col, tf);
    draw_nose(pixmap, head_x + 0.6, head_y + 3.6, pal.nose, tf);

    if state.anim == CatAnim::Sleep {
        for i in 0..3 {
            let phase = (t * 0.55 + i as f32 * 0.33) % 1.0;
            let zx = head_x + 11.0 + phase * 12.0 + (phase * TAU).sin() * 2.5;
            let zy = head_y - 12.0 - phase * 24.0;
            let size = 4.5 + phase * 3.8;
            let alpha = ((phase * PI).sin().clamp(0.15, 1.0) * 245.0) as u8;
            draw_letter_z(pixmap, zx, zy, size, alpha, tf);
        }
    }
}

/// Curled rolling ball pose for mouse wheel scrolling!
fn render_roll_pose(pixmap: &mut Pixmap, state: &CatState, pal: &Palette, tf: Transform) {
    let cx = ANCHOR_X;
    let cy = ANCHOR_Y - 18.0;
    let rot_deg = (state.anim_time * 540.0 * state.roll_dir) % 360.0;

    draw_ground_shadow(pixmap, cx, ANCHOR_Y + 2.5, 19.0, 4.8, tf);

    let rot_tf = Transform::from_rotate_at(rot_deg, cx, cy).post_concat(tf);
    let ball = circle_path(cx, cy, 17.5).unwrap();
    let (ear_l, ear_l_in) = build_ear_paths(cx, cy - 3.0, 14.5, 14.0, -1.0, 1.0, 0.15, 0.0);
    let (ear_r, ear_r_in) = build_ear_paths(cx, cy - 3.0, 14.5, 14.0, 1.0, 1.0, 0.15, 0.0);

    let filled = [&ball, &ear_l, &ear_r];
    draw_silhouette_pass(pixmap, &filled, &[], rgba(22, 26, 40, 44), 4.8, rot_tf);
    draw_silhouette_pass(pixmap, &filled, &[], Color::WHITE, 3.8, rot_tf);
    if let Some(fur_rim) = pal.fur_rim {
        draw_silhouette_pass(pixmap, &filled, &[], fur_rim, 0.95, rot_tf);
    }

    fill_shape(pixmap, &ear_l, pal.body, rot_tf);
    fill_shape(pixmap, &ear_r, pal.body, rot_tf);
    fill_shape(pixmap, &ear_l_in, pal.ear_inner, rot_tf);
    fill_shape(pixmap, &ear_r_in, pal.ear_inner, rot_tf);
    fill_shape(pixmap, &ball, pal.body, rot_tf);

    // Curled tail swirl + tucked paws inside rolling ball
    let mut sb = PathBuilder::new();
    sb.move_to(cx - 11.0, cy + 5.0);
    sb.cubic_to(cx - 5.0, cy + 14.0, cx + 11.0, cy + 11.0, cx + 12.0, cy - 2.0);
    if let Some(swirl) = sb.finish() {
        let swirl_col = if pal.has_tabby || pal.has_calico || pal.has_tuxedo {
            pal.marking
        } else {
            pal.shade
        };
        stroke_limb(pixmap, &swirl, swirl_col, 4.6, rot_tf);
    }
    draw_paw_pad(pixmap, cx - 5.0, cy + 7.0, pal.paw_pad, rot_tf);
    draw_paw_pad(pixmap, cx + 5.0, cy + 7.0, pal.paw_pad, rot_tf);

    let eye_col = if pal.black_ring_eyes { pal.eye_ring } else { pal.eye_pupil };
    draw_happy_arc(pixmap, cx - 5.5, cy - 3.0, 3.0, eye_col, rot_tf);
    draw_happy_arc(pixmap, cx + 5.5, cy - 3.0, 3.0, eye_col, rot_tf);
    draw_nose(pixmap, cx, cy + 0.5, pal.nose, rot_tf);

    for i in 0..2 {
        let a = state.anim_time * 8.0 * state.roll_dir + i as f32 * PI;
        let mut ab = PathBuilder::new();
        let r = 24.5;
        ab.move_to(cx + r * a.cos(), cy + r * a.sin());
        let a2 = a + 0.65 * state.roll_dir;
        let am = (a + a2) * 0.5;
        ab.quad_to(cx + (r + 2.0) * am.cos(), cy + (r + 2.0) * am.sin(), cx + r * a2.cos(), cy + r * a2.sin());
        if let Some(arc) = ab.finish() {
            stroke_outline(pixmap, &arc, rgba(130, 140, 165, 160), 2.0, tf);
        }
    }
}

/// Upside-down tumbled dizzy cat with spiral eyes & orbiting golden stars!
fn render_dizzy_pose(pixmap: &mut Pixmap, state: &CatState, pal: &Palette, tf: Transform) {
    let t = state.total_time;
    let cx = ANCHOR_X;
    let cy = ANCHOR_Y;
    let wobble = (t * 11.0).sin() * 7.0;

    draw_ground_shadow(pixmap, cx, cy + 3.0, 24.0, 5.8, tf);

    let flip_tf = Transform::from_rotate_at(175.0 + wobble, cx, cy - 17.0).post_concat(tf);

    let torso = oval_path(cx - 2.0, cy - 17.0, 17.5, 12.2).unwrap();
    let head_x = cx + 12.0;
    let head_y = cy - 22.0;
    let head = build_head_path(head_x, head_y, 13.8, 12.0);
    let (ear_l, ear_l_in) = build_ear_paths(head_x, head_y, 13.8, 12.0, -1.0, 1.0, 0.35, -0.15);
    let (ear_r, ear_r_in) = build_ear_paths(head_x, head_y, 13.8, 12.0, 1.0, 1.0, 0.35, -0.15);

    let kick = (t * 18.0).sin() * 3.5;
    let leg1 = build_limb_capsule(cx - 11.0, cy - 11.0, cx - 14.0, cy + 2.0 + kick);
    let leg2 = build_limb_capsule(cx - 4.0, cy - 10.0, cx - 5.0, cy + 3.0 - kick);
    let leg3 = build_limb_capsule(cx + 4.0, cy - 10.0, cx + 6.0, cy + 3.0 + kick);
    let leg4 = build_limb_capsule(cx + 10.0, cy - 11.0, cx + 14.0, cy + 1.0 - kick);

    let tail_curve = CubicCurve {
        p0: (cx - 17.0, cy - 16.0),
        p1: (cx - 27.0, cy - 22.0),
        p2: (cx - 28.0, cy - 8.0),
        p3: (cx - 22.0, cy - 4.0),
    };
    let tail = tail_curve.to_path();

    let filled = [&torso, &head, &ear_l, &ear_r];
    let limbs = [(&tail, 5.8), (&leg1, 6.2), (&leg2, 6.2), (&leg3, 6.2), (&leg4, 6.2)];

    draw_silhouette_pass(pixmap, &filled, &limbs, rgba(22, 26, 40, 44), 4.8, flip_tf);
    draw_silhouette_pass(pixmap, &filled, &limbs, Color::WHITE, 3.8, flip_tf);
    if let Some(fur_rim) = pal.fur_rim {
        draw_silhouette_pass(pixmap, &filled, &limbs, fur_rim, 0.95, flip_tf);
    }

    stroke_limb(pixmap, &tail, pal.body, 5.8, flip_tf);
    stroke_limb(pixmap, &leg1, pal.shade, 6.2, flip_tf);
    stroke_limb(pixmap, &leg3, pal.shade, 6.2, flip_tf);
    fill_shape(pixmap, &torso, pal.body, flip_tf);
    draw_coat_markings_torso(pixmap, &torso, cx - 2.0, cy - 17.0, 17.5, 12.2, 1.0, 0.8, pal, flip_tf);
    stroke_limb(pixmap, &leg2, pal.body, 6.2, flip_tf);
    stroke_limb(pixmap, &leg4, pal.body, 6.2, flip_tf);
    fill_shape(pixmap, &ear_l, pal.body, flip_tf);
    fill_shape(pixmap, &ear_r, pal.body, flip_tf);
    fill_shape(pixmap, &ear_l_in, pal.ear_inner, flip_tf);
    fill_shape(pixmap, &ear_r_in, pal.ear_inner, flip_tf);
    fill_shape(pixmap, &head, pal.body, flip_tf);

    let eye_col = if pal.black_ring_eyes { pal.eye_ring } else { pal.eye_pupil };
    draw_spiral_eye(pixmap, head_x - 3.5, head_y, t * 8.0, eye_col, flip_tf);
    draw_spiral_eye(pixmap, head_x + 5.2, head_y, -t * 8.0, eye_col, flip_tf);

    for i in 0..3 {
        let a = t * 5.2 + i as f32 * (TAU / 3.0);
        let sx = cx + a.cos() * 22.0;
        let sy = cy - 42.0 + a.sin() * 5.5;
        let star_r = 4.6 + a.sin() * 1.0;
        draw_four_point_star(pixmap, sx, sy, star_r, rgba(252, 206, 56, 255), tf);
    }
}

/// Render a crisp 32x32 (or arbitrary square size) cat-head sticker icon for the Windows tray!
pub fn render_tray_icon(coat: Coat, size: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("valid tray icon size");
    let pal = palette_for(coat);
    let s = size as f32 / 32.0;
    let tf = Transform::from_scale(s, s);

    let cx = 16.0;
    let cy = 18.0;
    let head = build_head_path(cx, cy, 10.5, 9.2);
    let (ear_l, ear_l_in) = build_ear_paths(cx, cy, 10.5, 9.2, -1.0, 1.0, 0.0, 0.0);
    let (ear_r, ear_r_in) = build_ear_paths(cx, cy, 10.5, 9.2, 1.0, 1.0, 0.0, 0.0);

    let filled = [&head, &ear_l, &ear_r];
    draw_silhouette_pass(&mut pixmap, &filled, &[], Color::WHITE, 2.2, tf);
    if let Some(fur_rim) = pal.fur_rim {
        draw_silhouette_pass(&mut pixmap, &filled, &[], fur_rim, 0.7, tf);
    }
    fill_shape(&mut pixmap, &ear_l, pal.body, tf);
    fill_shape(&mut pixmap, &ear_r, pal.body, tf);
    fill_shape(&mut pixmap, &ear_l_in, pal.ear_inner, tf);
    fill_shape(&mut pixmap, &ear_r_in, pal.ear_inner, tf);
    fill_shape(&mut pixmap, &head, pal.body, tf);

    if pal.black_ring_eyes {
        draw_ring_eye(&mut pixmap, cx - 4.0, cy - 0.5, 2.7, pal.eye_ring, pal.eye_pupil, 0.0, 0.0, tf);
        draw_ring_eye(&mut pixmap, cx + 4.0, cy - 0.5, 2.7, pal.eye_ring, pal.eye_pupil, 0.0, 0.0, tf);
    } else {
        draw_glossy_eye(&mut pixmap, cx - 4.0, cy - 0.5, 2.5, pal.eye_ring, pal.eye_pupil, 0.0, 0.0, tf);
        draw_glossy_eye(&mut pixmap, cx + 4.0, cy - 0.5, 2.5, pal.eye_ring, pal.eye_pupil, 0.0, 0.0, tf);
    }
    draw_nose(&mut pixmap, cx, cy + 2.4, pal.nose, tf);

    pixmap
}

// =============================================================================
// Geometry & Drawing Helpers
// =============================================================================

fn draw_ground_shadow(pixmap: &mut Pixmap, cx: f32, cy: f32, rx: f32, ry: f32, tf: Transform) {
    let layers = [(1.0, 22u8), (0.76, 26u8), (0.48, 24u8)];
    for (k, alpha) in layers {
        if let Some(p) = oval_path(cx, cy, rx * k, ry * k) {
            fill_shape(pixmap, &p, rgba(16, 20, 32, alpha), tf);
        }
    }
}

fn draw_silhouette_pass(
    pixmap: &mut Pixmap,
    filled: &[&Path],
    limbs: &[(&Path, f32)],
    color: Color,
    pad: f32,
    tf: Transform,
) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;

    let outline_stroke = Stroke {
        width: pad * 2.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    for &p in filled {
        pixmap.fill_path(p, &paint, FillRule::Winding, tf, None);
        pixmap.stroke_path(p, &paint, &outline_stroke, tf, None);
    }
    for &(p, w) in limbs {
        let limb_stroke = Stroke {
            width: w + pad * 2.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(p, &paint, &limb_stroke, tf, None);
    }
}

fn fill_shape(pixmap: &mut Pixmap, path: &Path, color: Color, tf: Transform) {
    fill_shape_masked(pixmap, path, color, tf, None);
}

fn fill_shape_masked(pixmap: &mut Pixmap, path: &Path, color: Color, tf: Transform, mask: Option<&Mask>) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(path, &paint, FillRule::Winding, tf, mask);
}

fn stroke_limb(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32, tf: Transform) {
    stroke_limb_masked(pixmap, path, color, width, tf, None);
}

fn stroke_limb_masked(
    pixmap: &mut Pixmap,
    path: &Path,
    color: Color,
    width: f32,
    tf: Transform,
    mask: Option<&Mask>,
) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, tf, mask);
}

fn stroke_outline(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32, tf: Transform) {
    stroke_limb(pixmap, path, color, width, tf);
}

fn make_path_mask(pixmap: &Pixmap, path: &Path, tf: Transform) -> Option<Mask> {
    let mut mask = Mask::new(pixmap.width(), pixmap.height())?;
    mask.fill_path(path, FillRule::Winding, true, tf);
    Some(mask)
}

fn build_torso_path(cx: f32, cy: f32, rx: f32, ry: f32, is_sit: bool) -> Path {
    if !is_sit {
        return oval_path(cx, cy, rx, ry).unwrap();
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry * 0.92);
    pb.cubic_to(cx + rx * 0.82, cy - ry * 0.85, cx + rx * 1.15, cy + ry * 0.25, cx + rx * 0.86, cy + ry * 0.88);
    pb.cubic_to(cx + rx * 0.40, cy + ry * 1.05, cx - rx * 0.40, cy + ry * 1.05, cx - rx * 0.86, cy + ry * 0.88);
    pb.cubic_to(cx - rx * 1.15, cy + ry * 0.25, cx - rx * 0.82, cy - ry * 0.85, cx, cy - ry * 0.92);
    pb.close();
    pb.finish().unwrap()
}

fn build_head_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry);
    pb.cubic_to(cx + rx * 0.85, cy - ry, cx + rx * 1.06, cy - ry * 0.20, cx + rx * 1.02, cy + ry * 0.28);
    pb.cubic_to(cx + rx * 0.96, cy + ry * 0.88, cx + rx * 0.45, cy + ry * 1.02, cx, cy + ry * 1.00);
    pb.cubic_to(cx - rx * 0.45, cy + ry * 1.02, cx - rx * 0.96, cy + ry * 0.88, cx - rx * 1.02, cy + ry * 0.28);
    pb.cubic_to(cx - rx * 1.06, cy - ry * 0.20, cx - rx * 0.85, cy - ry, cx, cy - ry);
    pb.close();
    pb.finish().unwrap()
}

fn build_ear_paths(
    hx: f32,
    hy: f32,
    rx: f32,
    ry: f32,
    which: f32,
    dir: f32,
    side: f32,
    tilt: f32,
) -> (Path, Path) {
    let base_shift = which * rx * (0.48 - 0.14 * side) - dir * side * 1.8;
    let tip_x = hx + base_shift + which * (4.4 - 1.2 * side) - dir * side * tilt * 12.0;
    let tip_y = hy - ry * 1.56 + tilt.abs() * 3.0;
    let b1x = hx + base_shift - which * 4.2;
    let b1y = hy - ry * 0.56;
    let b2x = hx + base_shift + which * 5.0;
    let b2y = hy - ry * 0.25;

    let mut outer = PathBuilder::new();
    outer.move_to(b1x, b1y);
    outer.quad_to(tip_x - which * 1.2, tip_y + 1.5, tip_x, tip_y);
    outer.quad_to(tip_x + which * 2.2, tip_y + 4.5, b2x, b2y);
    outer.close();

    let mut inner = PathBuilder::new();
    let ix_tip = tip_x - which * 0.6;
    let iy_tip = tip_y + 3.4;
    inner.move_to(b1x + which * 1.6, b1y + 1.2);
    inner.line_to(ix_tip, iy_tip);
    inner.line_to(b2x - which * 1.8, b2y - 0.4);
    inner.close();

    (outer.finish().unwrap(), inner.finish().unwrap())
}

#[allow(clippy::too_many_arguments)]
fn build_tail_curve(
    rx: f32,
    ry: f32,
    dir: f32,
    side: f32,
    is_sit: bool,
    is_run: bool,
    back_view: bool,
    wave: f32,
) -> CubicCurve {
    if back_view {
        // S-curved tail gently swaying out behind the cat when walking away
        CubicCurve {
            p0: (rx, ry + 3.0),
            p1: (rx + 8.0 + wave * 0.4, ry - 4.0),
            p2: (rx + 12.0 + wave * 0.8, ry - 18.0),
            p3: (rx + 4.0 + wave, ry - 27.0),
        }
    } else if is_sit {
        let out = -dir * (14.0 + 6.0 * side);
        CubicCurve {
            p0: (rx, ry),
            p1: (rx + out * 0.9, ry + 4.0),
            p2: (rx + out * 1.35 + wave * 0.4, ry - 9.0),
            p3: (rx + out * 0.95 + wave, ry - 18.0),
        }
    } else if is_run {
        let back = -dir * (20.0 * side + 5.0);
        CubicCurve {
            p0: (rx, ry),
            p1: (rx + back * 0.5, ry - 4.0 + wave * 0.4),
            p2: (rx + back * 0.95, ry - 14.0 + wave * 0.8),
            p3: (rx + back * 1.15, ry - 20.0 + wave),
        }
    } else {
        let back = -dir * (12.0 * side + 3.5);
        CubicCurve {
            p0: (rx, ry),
            p1: (rx + back * 0.85, ry - 3.0),
            p2: (rx + back * 1.25 + wave * 0.45, ry - 17.0),
            p3: (rx + back * 0.82 + wave, ry - 29.0),
        }
    }
}

fn draw_tail_rings_on_curve(
    pixmap: &mut Pixmap,
    curve: CubicCurve,
    tail_w: f32,
    color: Color,
    tf: Transform,
) {
    let half = tail_w * 0.45;
    for u in [0.35f32, 0.62, 0.85] {
        let (px, py) = curve.eval(u);
        let (tx, ty) = curve.tangent(u);
        // Perpendicular band across exact tail centerline
        let (nx, ny) = (-ty, tx);
        let mut pb = PathBuilder::new();
        pb.move_to(px - nx * half, py - ny * half);
        pb.line_to(px + nx * half, py + ny * half);
        if let Some(p) = pb.finish() {
            stroke_limb(pixmap, &p, color, 2.5, tf);
        }
    }
}

fn build_leg_path(x0: f32, y0: f32, x1: f32, y1: f32, is_sit: bool) -> Path {
    if is_sit {
        return build_limb_capsule(x0, y0 + 2.0, x1, y1);
    }
    build_limb_capsule(x0, y0, x1, y1)
}

fn build_limb_capsule(x0: f32, y0: f32, x1: f32, y1: f32) -> Path {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    let mx = (x0 + x1) * 0.5;
    let my = (y0 + y1) * 0.5 + 1.0;
    pb.quad_to(mx, my, x1, y1);
    pb.finish().unwrap()
}

#[allow(clippy::too_many_arguments)]
fn front_paw_endpoints(
    x: f32,
    hip_y: f32,
    ground_y: f32,
    dir: f32,
    side: f32,
    stride: f32,
    lift: f32,
    swat: f32,
    is_sit: bool,
    is_wake: bool,
) -> ((f32, f32), (f32, f32)) {
    if swat > 0.01 {
        let reach_x = dir * (15.0 * side + 6.0) * swat;
        let reach_y = -14.5 * swat;
        return ((x, hip_y - 2.5), (x + reach_x, ground_y + reach_y));
    }
    if is_wake {
        return ((x, hip_y), (x + dir * (11.0 * side + 2.0), ground_y));
    }
    if is_sit {
        return ((x, hip_y - 2.0), (x + dir * 2.5 * side, ground_y));
    }
    ((x, hip_y), (x + dir * stride * side, ground_y - lift))
}

fn draw_mitten(pixmap: &mut Pixmap, x: f32, y: f32, color: Color, tf: Transform) {
    if let Some(c) = circle_path(x, y, 3.6) {
        fill_shape(pixmap, &c, color, tf);
    }
}

fn draw_paw_pad(pixmap: &mut Pixmap, x: f32, y: f32, color: Color, tf: Transform) {
    if let Some(main_pad) = oval_path(x, y + 0.6, 2.3, 1.8) {
        fill_shape(pixmap, &main_pad, color, tf);
    }
    for (ox, oy) in [(-2.0, -1.6), (0.0, -2.2), (2.0, -1.6)] {
        if let Some(bean) = circle_path(x + ox, y + oy, 0.95) {
            fill_shape(pixmap, &bean, color, tf);
        }
    }
}

fn draw_swat_arcs(pixmap: &mut Pixmap, x: f32, y: f32, dir: f32, lift: f32, tf: Transform) {
    let alpha = (lift * 215.0) as u8;
    let col = rgba(252, 198, 68, alpha);
    for i in 0..2 {
        let off = i as f32 * 4.5;
        let mut pb = PathBuilder::new();
        pb.move_to(x + dir * (6.0 + off), y - 6.0);
        pb.quad_to(x + dir * (10.5 + off), y, x + dir * (6.5 + off), y + 6.0);
        if let Some(p) = pb.finish() {
            stroke_outline(pixmap, &p, col, 1.9, tf);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_coat_markings_torso(
    pixmap: &mut Pixmap,
    torso_path: &Path,
    bx: f32,
    by: f32,
    rx: f32,
    ry: f32,
    dir: f32,
    side: f32,
    pal: &Palette,
    tf: Transform,
) {
    let mask = make_path_mask(pixmap, torso_path, tf);
    let m = mask.as_ref();

    if pal.has_tuxedo {
        if let Some(bib) = oval_path(bx + dir * side * 6.5, by + 3.2, rx * 0.48, ry * 0.62) {
            fill_shape_masked(pixmap, &bib, pal.belly, tf, m);
        }
    } else if pal.has_tabby {
        if let Some(belly) = oval_path(bx + dir * side * 3.0, by + ry * 0.45, rx * 0.56, ry * 0.44) {
            fill_shape_masked(pixmap, &belly, pal.belly, tf, m);
        }
        for i in -1..=1 {
            let sx = bx + i as f32 * 5.8 - dir * side * 2.0;
            let mut pb = PathBuilder::new();
            pb.move_to(sx, by - ry * 0.95);
            pb.quad_to(sx - dir * 1.8, by - ry * 0.1, sx, by + ry * 0.15);
            if let Some(p) = pb.finish() {
                stroke_limb_masked(pixmap, &p, pal.marking, 2.8, tf, m);
            }
        }
    } else if pal.has_calico {
        if let Some(p1) = oval_path(bx - dir * side * 4.5, by - ry * 0.25, rx * 0.50, ry * 0.56) {
            fill_shape_masked(pixmap, &p1, pal.marking, tf, m);
        }
        if let Some(p2) = oval_path(bx + dir * side * 5.0, by - ry * 0.35, rx * 0.38, ry * 0.46) {
            fill_shape_masked(pixmap, &p2, pal.marking2, tf, m);
        }
    } else if let Some(belly) = oval_path(bx, by + ry * 0.40, rx * 0.58, ry * 0.38) {
        fill_shape_masked(pixmap, &belly, pal.belly, tf, m);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_coat_markings_head(
    pixmap: &mut Pixmap,
    head_path: &Path,
    hx: f32,
    hy: f32,
    ry: f32,
    dir: f32,
    side: f32,
    pal: &Palette,
    tf: Transform,
) {
    let mask = make_path_mask(pixmap, head_path, tf);
    let m = mask.as_ref();
    let face_x = hx + dir * side * 3.5;

    if pal.has_tabby {
        for i in -1..=1 {
            let x = face_x + i as f32 * 3.2;
            let mut pb = PathBuilder::new();
            pb.move_to(x, hy - ry * 0.95);
            pb.line_to(x, hy - ry * 0.42);
            if let Some(p) = pb.finish() {
                stroke_limb_masked(pixmap, &p, pal.marking, 1.9, tf, m);
            }
        }
    } else if pal.has_calico {
        if let Some(patch) = oval_path(hx - dir * 5.5, hy - 5.2, 7.2, 6.2) {
            fill_shape_masked(pixmap, &patch, pal.marking, tf, m);
        }
        if let Some(patch2) = oval_path(hx + dir * 6.2, hy - 6.2, 5.8, 5.2) {
            fill_shape_masked(pixmap, &patch2, pal.marking2, tf, m);
        }
    } else if pal.has_tuxedo {
        if let Some(muzzle) = oval_path(face_x, hy + 5.0, 6.8, 4.6) {
            fill_shape_masked(pixmap, &muzzle, pal.belly, tf, m);
        }
    }
}

fn draw_face(
    pixmap: &mut Pixmap,
    hx: f32,
    hy: f32,
    dir: f32,
    side: f32,
    state: &CatState,
    pal: &Palette,
    tf: Transform,
) {
    let fx = hx + dir * side * 4.4;
    let fy = hy + 0.8;
    let eye_sep = 5.4 - side * 1.4;
    let ex1 = fx - eye_sep;
    let ex2 = fx + eye_sep;
    let ey = fy - 1.2;

    let gx = state.look_x * 1.3;
    let gy = state.look_y * 1.0;

    let eye_arc_col = if pal.black_ring_eyes { pal.eye_ring } else { pal.eye_pupil };

    if state.anim == CatAnim::Purr {
        draw_happy_arc(pixmap, ex1, ey + 0.5, 3.2, eye_arc_col, tf);
        draw_happy_arc(pixmap, ex2, ey + 0.5, 3.2, eye_arc_col, tf);
        if let Some(c1) = oval_path(ex1 - 2.4, ey + 4.2, 2.6, 1.5) {
            fill_shape(pixmap, &c1, rgba(248, 134, 162, 175), tf);
        }
        if let Some(c2) = oval_path(ex2 + 2.4, ey + 4.2, 2.6, 1.5) {
            fill_shape(pixmap, &c2, rgba(248, 134, 162, 175), tf);
        }
    } else if state.blink_amount > 0.55 {
        draw_sleepy_arc(pixmap, ex1, ey + 0.6, 3.0, eye_arc_col, tf);
        draw_sleepy_arc(pixmap, ex2, ey + 0.6, 3.0, eye_arc_col, tf);
    } else {
        let r = if matches!(state.anim, CatAnim::Meow | CatAnim::BothPaws) { 3.7 } else { 3.3 };
        let r_far = r * (1.0 - side * 0.16);
        let (rl, rr) = if dir >= 0.0 { (r_far, r) } else { (r, r_far) };
        if pal.black_ring_eyes {
            draw_ring_eye(pixmap, ex1, ey, rl, pal.eye_ring, pal.eye_pupil, gx, gy, tf);
            draw_ring_eye(pixmap, ex2, ey, rr, pal.eye_ring, pal.eye_pupil, gx, gy, tf);
        } else {
            draw_glossy_eye(pixmap, ex1, ey, rl, pal.eye_ring, pal.eye_pupil, gx, gy, tf);
            draw_glossy_eye(pixmap, ex2, ey, rr, pal.eye_ring, pal.eye_pupil, gx, gy, tf);
        }
    }

    let nx = fx + dir * side * 1.0;
    let ny = fy + 2.6;
    draw_nose(pixmap, nx, ny, pal.nose, tf);

    if state.anim == CatAnim::Meow {
        if let Some(m) = oval_path(nx, ny + 3.2, 2.7, 3.1) {
            fill_shape(pixmap, &m, rgba(242, 114, 138, 255), tf);
        }
        if let Some(tongue) = oval_path(nx, ny + 4.4, 1.8, 1.3) {
            fill_shape(pixmap, &tongue, rgba(255, 172, 188, 255), tf);
        }
    } else {
        let mouth_col = if pal.black_ring_eyes { rgba(210, 180, 140, 110) } else { rgba(70, 56, 56, 170) };
        let mut mb = PathBuilder::new();
        mb.move_to(nx - 2.6, ny + 2.0);
        mb.quad_to(nx - 1.3, ny + 3.5, nx, ny + 2.1);
        mb.quad_to(nx + 1.3, ny + 3.5, nx + 2.6, ny + 2.0);
        if let Some(mp) = mb.finish() {
            stroke_outline(pixmap, &mp, mouth_col, 1.15, tf);
        }
    }

    for side_sign in [-1.0f32, 1.0f32] {
        let wx0 = fx + side_sign * (8.5 - side * 2.5);
        for row in [-1.0f32, 1.0f32] {
            let mut wb = PathBuilder::new();
            wb.move_to(wx0, fy + 2.4 + row * 1.4);
            wb.line_to(wx0 + side_sign * 4.8, fy + 2.0 + row * 2.4);
            if let Some(wp) = wb.finish() {
                stroke_outline(pixmap, &wp, pal.whisker, 0.9, tf);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ring_eye(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    r: f32,
    ring_col: Color,
    pupil_col: Color,
    gx: f32,
    gy: f32,
    tf: Transform,
) {
    if let Some(outer) = circle_path(x, y, r) {
        fill_shape(pixmap, &outer, ring_col, tf);
    }
    if let Some(inner) = circle_path(x + gx * 0.55, y + gy * 0.55, r * 0.62) {
        fill_shape(pixmap, &inner, pupil_col, tf);
    }
    if let Some(spark) = circle_path(x - r * 0.25 + gx * 0.3, y - r * 0.28 + gy * 0.3, r * 0.22) {
        fill_shape(pixmap, &spark, rgba(255, 255, 255, 225), tf);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glossy_eye(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    r: f32,
    iris_col: Color,
    pupil_col: Color,
    gx: f32,
    gy: f32,
    tf: Transform,
) {
    if let Some(outer) = circle_path(x, y, r) {
        fill_shape(pixmap, &outer, iris_col, tf);
    }
    if let Some(inner) = circle_path(x + gx * 0.5, y + gy * 0.5, r * 0.72) {
        fill_shape(pixmap, &inner, pupil_col, tf);
    }
    if let Some(s1) = circle_path(x - r * 0.28 + gx * 0.25, y - r * 0.32 + gy * 0.25, r * 0.30) {
        fill_shape(pixmap, &s1, Color::WHITE, tf);
    }
    if let Some(s2) = circle_path(x + r * 0.26, y + r * 0.28, r * 0.14) {
        fill_shape(pixmap, &s2, rgba(255, 255, 255, 200), tf);
    }
}

fn draw_happy_arc(pixmap: &mut Pixmap, x: f32, y: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x - r, y + r * 0.25);
    pb.quad_to(x, y - r * 0.95, x + r, y + r * 0.25);
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, color, 1.85, tf);
    }
}

fn draw_sleepy_arc(pixmap: &mut Pixmap, x: f32, y: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x - r, y - r * 0.15);
    pb.quad_to(x, y + r * 0.85, x + r, y - r * 0.15);
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, color, 1.75, tf);
    }
}

fn draw_spiral_eye(pixmap: &mut Pixmap, x: f32, y: f32, phase: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    let steps = 18;
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let a = phase + u * TAU * 1.65;
        let r = 0.6 + u * 3.1;
        let px = x + a.cos() * r;
        let py = y + a.sin() * r;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, color, 1.35, tf);
    }
}

fn draw_nose(pixmap: &mut Pixmap, x: f32, y: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x - 1.9, y - 0.8);
    pb.line_to(x + 1.9, y - 0.8);
    pb.line_to(x, y + 1.3);
    pb.close();
    if let Some(p) = pb.finish() {
        fill_shape(pixmap, &p, color, tf);
    }
}

// =============================================================================
// VFX Sticker Overlays (Spinner, MEOW bubble, Zzz, Heart, Dizzy Stars)
// =============================================================================

fn draw_loading_spinner(pixmap: &mut Pixmap, cx: f32, cy: f32, t: f32, tf: Transform) {
    if let Some(bg) = circle_path(cx, cy, 9.5) {
        fill_shape(pixmap, &bg, rgba(255, 255, 255, 235), tf);
    }
    let spokes = 8;
    let active = ((t * 10.0) as usize) % spokes;
    for i in 0..spokes {
        let a = i as f32 * (TAU / spokes as f32);
        let dist = (spokes + active - i) % spokes;
        let alpha = (255.0 * (1.0 - dist as f32 / spokes as f32 * 0.78)) as u8;
        let mut pb = PathBuilder::new();
        pb.move_to(cx + a.cos() * 3.2, cy + a.sin() * 3.2);
        pb.line_to(cx + a.cos() * 6.8, cy + a.sin() * 6.8);
        if let Some(p) = pb.finish() {
            stroke_outline(pixmap, &p, rgba(32, 36, 48, alpha), 2.0, tf);
        }
    }
}

fn draw_meow_bubble(pixmap: &mut Pixmap, cx: f32, cy: f32, pop: f32, tf: Transform) {
    let s = (0.45 + 0.55 * pop).clamp(0.1, 1.15);
    let btf = Transform::from_translate(-cx, -cy)
        .post_scale(s, s)
        .post_translate(cx, cy)
        .post_concat(tf);

    let pill = rounded_rect_path(cx - 21.0, cy - 9.5, 42.0, 19.0, 9.0);
    stroke_outline(pixmap, &pill, Color::WHITE, 4.4, btf);
    fill_shape(pixmap, &pill, rgba(255, 252, 240, 255), btf);
    stroke_outline(pixmap, &pill, rgba(28, 30, 38, 255), 1.8, btf);

    let ink = rgba(28, 30, 38, 255);
    let y0 = cy - 3.6;
    let y1 = cy + 3.6;
    draw_polyline(pixmap, &[(cx - 15.5, y1), (cx - 15.5, y0), (cx - 12.5, cy + 0.5), (cx - 9.5, y0), (cx - 9.5, y1)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx - 2.6, y0), (cx - 6.2, y0), (cx - 6.2, y1), (cx - 2.6, y1)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx - 6.2, cy), (cx - 3.2, cy)], ink, 1.5, btf);
    if let Some(o) = oval_path(cx + 2.4, cy, 2.7, 3.6) {
        stroke_outline(pixmap, &o, ink, 1.5, btf);
    }
    draw_polyline(pixmap, &[(cx + 7.4, y0), (cx + 8.8, y1), (cx + 10.4, cy - 0.5), (cx + 12.0, y1), (cx + 13.4, y0)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx + 16.4, y0), (cx + 16.4, cy + 1.2)], rgba(238, 128, 48, 255), 1.7, btf);
    if let Some(dot) = circle_path(cx + 16.4, y1 - 0.2, 1.0) {
        fill_shape(pixmap, &dot, rgba(238, 128, 48, 255), btf);
    }
}

fn draw_letter_z(pixmap: &mut Pixmap, cx: f32, cy: f32, size: f32, alpha: u8, tf: Transform) {
    let h = size * 0.5;
    let pts = [(cx - h, cy - h), (cx + h, cy - h), (cx - h, cy + h), (cx + h, cy + h)];
    draw_polyline(pixmap, &pts, rgba(255, 255, 255, alpha), 3.8, tf);
    draw_polyline(pixmap, &pts, rgba(84, 118, 214, alpha), 1.9, tf);
}

fn draw_heart(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy + r * 0.85);
    pb.cubic_to(cx - r * 1.4, cy, cx - r * 1.1, cy - r * 1.1, cx, cy - r * 0.35);
    pb.cubic_to(cx + r * 1.1, cy - r * 1.1, cx + r * 1.4, cy, cx, cy + r * 0.85);
    pb.close();
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, rgba(255, 255, 255, (color.alpha() * 255.0) as u8), 2.4, tf);
        fill_shape(pixmap, &p, color, tf);
    }
}

fn draw_four_point_star(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    let inner = r * 0.34;
    for i in 0..8 {
        let a = i as f32 * (PI * 0.25);
        let rad = if i % 2 == 0 { r } else { inner };
        let px = cx + a.cos() * rad;
        let py = cy + a.sin() * rad;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, Color::WHITE, 2.2, tf);
        fill_shape(pixmap, &p, color, tf);
    }
}

fn draw_polyline(pixmap: &mut Pixmap, pts: &[(f32, f32)], color: Color, width: f32, tf: Transform) {
    if pts.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for &(x, y) in &pts[1..] {
        pb.line_to(x, y);
    }
    if let Some(p) = pb.finish() {
        stroke_outline(pixmap, &p, color, width, tf);
    }
}

fn circle_path(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

fn oval_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    let k = 0.552_284_8;
    let ox = rx * k;
    let oy = ry * k;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry);
    pb.cubic_to(cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy);
    pb.cubic_to(cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry);
    pb.close();
    pb.finish()
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w * 0.5).min(h * 0.5);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish().unwrap()
}
