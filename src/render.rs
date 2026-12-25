use std::f32::consts::{PI, TAU};

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::rig::{EyeStyle, ResolvedSkeleton, Vec3, TAIL_JOINTS};
use crate::state::{CatAnim, CatState, RippleKind};

/// Logical canvas dimensions (at scale = 1.0, DPI = 1.0).
pub const CANVAS_LOGICAL: f32 = 160.0;
/// Anchor X in logical coordinates where cat ground center sits.
pub const ANCHOR_X: f32 = 80.0;
/// Anchor Y in logical coordinates where cat ground contact sits.
pub const ANCHOR_Y: f32 = 108.0;

// Iconic matte-black sticker cat palette inspired by @bitan_builds
fn cat_black() -> Color {
    Color::from_rgba8(12, 13, 17, 255)
}
fn cat_gold_eye() -> Color {
    Color::from_rgba8(248, 190, 54, 255)
}
fn cat_mouth_pink() -> Color {
    Color::from_rgba8(242, 114, 138, 255)
}

/// 3D -> 2D orthographic-isometric camera projector (18 deg subtle downward pitch).
#[derive(Clone, Copy)]
struct Projector {
    cos_y: f32,
    sin_y: f32,
    cos_p: f32,
    sin_p: f32,
    body_roll: f32,
    body_pitch: f32,
    pivot_z: f32,
}

impl Projector {
    fn new(yaw: f32, body_roll: f32, body_pitch: f32) -> Self {
        let cam_pitch = 18.0f32.to_radians();
        Self {
            cos_y: yaw.cos(),
            sin_y: yaw.sin(),
            cos_p: cam_pitch.cos(),
            sin_p: cam_pitch.sin(),
            body_roll,
            body_pitch,
            pivot_z: 15.0,
        }
    }

    /// Transform a cat-local 3D point into camera-aligned 3D space:
    /// returns `(screen_x, screen_y, depth)` where larger `depth` = closer to viewer!
    fn project(&self, p: Vec3) -> (f32, f32, f32) {
        let v = self.apply_body_rot(p);
        // Rotate by body yaw around Z:
        // yaw = 0 -> +X goes +screen_x (right)
        // yaw = PI/2 -> +X goes +depth (toward viewer / down screen)
        // yaw = PI -> +X goes -screen_x (left)
        // yaw = -PI/2 -> +X goes -depth (away from viewer / up screen)
        let wx = v.x * self.cos_y - v.y * self.sin_y;
        let wy = v.x * self.sin_y + v.y * self.cos_y; // +wy = toward viewer
        let wz = v.z;

        let sx = ANCHOR_X + wx;
        let sy = ANCHOR_Y + wy * self.sin_p - wz * self.cos_p;
        let depth = wy * self.cos_p + wz * self.sin_p;
        (sx, sy, depth)
    }

    /// Transform a cat-local direction vector into camera-aligned `(dx, dy, depth_component)`.
    fn project_dir(&self, d: Vec3) -> (f32, f32, f32) {
        let r = self.rotate_vec(d);
        let wx = r.x * self.cos_y - r.y * self.sin_y;
        let wy = r.x * self.sin_y + r.y * self.cos_y;
        let wz = r.z;
        let sx = wx;
        let sy = wy * self.sin_p - wz * self.cos_p;
        let depth = wy * self.cos_p + wz * self.sin_p;
        (sx, sy, depth)
    }

    fn apply_body_rot(&self, p: Vec3) -> Vec3 {
        let rel = Vec3::new(p.x, p.y, p.z - self.pivot_z);
        let r = self.rotate_vec(rel);
        Vec3::new(r.x, r.y, r.z + self.pivot_z)
    }

    fn rotate_vec(&self, v: Vec3) -> Vec3 {
        // Apply body pitch around Y
        let (cp, sp) = (self.body_pitch.cos(), self.body_pitch.sin());
        let x1 = v.x * cp + v.z * sp;
        let y1 = v.y;
        let z1 = -v.x * sp + v.z * cp;
        // Apply body roll around X
        let (cr, sr) = (self.body_roll.cos(), self.body_roll.sin());
        Vec3::new(x1, y1 * cr - z1 * sr, y1 * sr + z1 * cr)
    }
}

/// Render the sleek 3D-rigged black cat into `pixmap` with subpixel offset `(sub_x, sub_y)`.
#[allow(clippy::too_many_arguments)]
pub fn render_cat(
    pixmap: &mut Pixmap,
    state: &CatState,
    total_scale: f32,
    sub_x: f32,
    sub_y: f32,
    show_ripples: bool,
    show_bones: bool,
) {
    pixmap.fill(Color::TRANSPARENT);

    // Exact subpixel transform eliminates 1-pixel staircase jitter!
    let tf = Transform::from_scale(total_scale, total_scale).post_translate(sub_x, sub_y);

    // 1. Click ripples anchored at exact click coordinates
    if show_ripples {
        for r in &state.ripples {
            let rx = ANCHOR_X + (r.x - state.x) / total_scale;
            let ry = ANCHOR_Y + (r.y - state.y) / total_scale;
            if rx > -32.0 && rx < CANVAS_LOGICAL + 32.0 && ry > -32.0 && ry < CANVAS_LOGICAL + 32.0 {
                let u = (r.age / r.duration).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u) * (1.0 - u);
                let radius = 3.5 + ease * 18.0;
                let alpha = ((1.0 - u) * 0.78 * 255.0) as u8;
                let col = match r.kind {
                    RippleKind::Left => rgba(250, 198, 66, alpha),
                    RippleKind::Right => rgba(110, 168, 250, alpha),
                    RippleKind::Middle => rgba(248, 122, 152, alpha),
                };
                if let Some(p) = circle_path(rx, ry, radius) {
                    stroke_round(pixmap, &p, col, 2.5 * (1.0 - u * 0.5), tf);
                }
            }
        }
    }

    let skel = state.resolved_skeleton();

    // Smoothly render curled rolling ball when wheel-scrolling
    if skel.ball_curl > 0.45 {
        render_roll_ball(pixmap, state, &skel, tf);
        return;
    }

    let proj = Projector::new(state.yaw, skel.body_roll, skel.body_pitch);

    // 2. Soft radial ground shadow directly under the cat
    let (sh_x, sh_y, _) = proj.project(Vec3::new(0.0, 0.0, 0.0));
    let shadow_rx = (21.5 + 4.0 * state.yaw.cos().abs()) * skel.shadow_scale;
    let shadow_ry = 6.2 * skel.shadow_scale;
    draw_ground_shadow(pixmap, sh_x, sh_y + 2.5, shadow_rx, shadow_ry, tf);

    // 3. Project 3D spine, head, ears, 4 IK legs, and 10-joint whip tail
    let sp_pelvis = proj.project(skel.pelvis);
    let sp_waist = proj.project(skel.waist);
    let sp_chest = proj.project(skel.chest);
    let sp_neck = proj.project(skel.neck);
    let sp_head = proj.project(skel.head);

    // Build smooth continuous spine capsule chain (pelvis -> waist -> chest -> neck)
    let spine_segs = [
        (sp_pelvis, sp_waist, skel.r_pelvis * 2.02),
        (sp_waist, sp_chest, skel.r_waist * 2.04),
        (sp_chest, sp_neck, skel.r_chest * 2.08),
    ];
    let mut spine_paths = Vec::with_capacity(3);
    for (a, b, w) in spine_segs {
        let mut pb = PathBuilder::new();
        pb.move_to(a.0, a.1);
        pb.line_to(b.0, b.1);
        if let Some(p) = pb.finish() {
            spine_paths.push((p, w));
        }
    }
    // Plump haunch & chest rounds so the torso flows like a sculpted silhouette
    let pelvis_ball = circle_path(sp_pelvis.0, sp_pelvis.1, skel.r_pelvis).unwrap();
    let waist_ball = circle_path(sp_waist.0, sp_waist.1, skel.r_waist).unwrap();
    let chest_ball = circle_path(sp_chest.0, sp_chest.1, skel.r_chest).unwrap();

    // Sculpted feline head + slight 3D muzzle bump
    let head_r = 12.6;
    let muzzle_3d = skel.head.add(rotate_head_vec(
        Vec3::new(4.2, 0.0, -2.2),
        skel.head_yaw,
        skel.head_pitch,
        skel.head_roll,
    ));
    let sp_muzzle = proj.project(muzzle_3d);
    let head_ball = oval_path(sp_head.0, sp_head.1, head_r * 1.06, head_r * 0.96).unwrap();
    let muzzle_ball = oval_path(sp_muzzle.0, sp_muzzle.1, 8.2, 7.0).unwrap();

    // Tall pointed sculptural ears (matching @bitan_builds's tall prominent black cat ears!)
    let ear_l = build_3d_ear(&proj, &skel, -1.0);
    let ear_r = build_3d_ear(&proj, &skel, 1.0);

    // 4 articulated 2-bone IK legs (upper limb + lower limb + cute rounded paw!)
    let mut leg_paths: Vec<(Path, f32)> = Vec::with_capacity(8);
    let mut projected_legs = [((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)); 4];
    for (idx, &(root, mid, end)) in skel.legs.iter().enumerate() {
        let p0 = proj.project(root);
        let p1 = proj.project(mid);
        let p2 = proj.project(end);
        projected_legs[idx] = (p0, p1, p2);

        let mut u_pb = PathBuilder::new();
        u_pb.move_to(p0.0, p0.1);
        u_pb.line_to(p1.0, p1.1);
        if let Some(up) = u_pb.finish() {
            leg_paths.push((up, 6.8));
        }
        let mut l_pb = PathBuilder::new();
        l_pb.move_to(p1.0, p1.1);
        l_pb.line_to(p2.0, p2.1);
        if let Some(lp) = l_pb.finish() {
            leg_paths.push((lp, 5.8));
        }
    }

    // 10-joint spring-physics tapered whip tail (smooth segment-by-segment taper!)
    let mut tail_proj = [(0.0f32, 0.0f32, 0.0f32); TAIL_JOINTS];
    for i in 0..TAIL_JOINTS {
        tail_proj[i] = proj.project(skel.tail[i]);
    }
    let mut tail_segs: Vec<(Path, f32)> = Vec::with_capacity(TAIL_JOINTS - 1);
    for i in 0..(TAIL_JOINTS - 1) {
        let u = i as f32 / (TAIL_JOINTS - 1) as f32;
        let w = 7.2 * (1.0 - 0.32 * u); // smooth lush taper from thick base to supple tip
        let mut pb = PathBuilder::new();
        pb.move_to(tail_proj[i].0, tail_proj[i].1);
        pb.line_to(tail_proj[i + 1].0, tail_proj[i + 1].1);
        if let Some(p) = pb.finish() {
            tail_segs.push((p, w));
        }
    }

    let filled_shapes: [&Path; 7] = [
        &pelvis_ball,
        &waist_ball,
        &chest_ball,
        &head_ball,
        &muzzle_ball,
        &ear_l,
        &ear_r,
    ];

    // =========================================================================
    // PASS 1: Unified sticker shadow rim + crisp pure-white sticker outline
    // =========================================================================
    let sticker_pad = 4.2;
    let rim_tf = Transform::from_translate(0.0, 1.1).post_concat(tf);
    draw_unified_pass(
        pixmap,
        &filled_shapes,
        &spine_paths,
        &leg_paths,
        &tail_segs,
        rgba(18, 22, 34, 42),
        sticker_pad + 1.2,
        rim_tf,
    );
    draw_unified_pass(
        pixmap,
        &filled_shapes,
        &spine_paths,
        &leg_paths,
        &tail_segs,
        Color::WHITE,
        sticker_pad,
        tf,
    );

    // =========================================================================
    // PASS 2: Pure velvety matte jet-black silhouette (zero internal clutter!)
    // =========================================================================
    draw_unified_pass(
        pixmap,
        &filled_shapes,
        &spine_paths,
        &leg_paths,
        &tail_segs,
        cat_black(),
        0.0,
        tf,
    );

    // Cute subtle pink paw pads + golden swat motion lines ONLY when actively swatting!
    for i in 0..2 {
        let lift = skel.paw_swat[i];
        if lift > 0.25 {
            let paw = projected_legs[i].2;
            draw_paw_pad(pixmap, paw.0, paw.1, lift, tf);
            let fwd_2d = proj.project_dir(Vec3::new(1.0, 0.0, 0.0));
            draw_swat_arcs(pixmap, paw.0, paw.1, fwd_2d.0, fwd_2d.1, lift, tf);
        }
    }

    // =========================================================================
    // PASS 3: 3D-Projected Iconic Golden Ring Eyes & Expression!
    // =========================================================================
    draw_3d_black_cat_face(pixmap, &proj, &skel, state.total_time, tf);

    // Optional Show Bones overlay (inspired by @bitan_builds's Mechanism view!)
    if show_bones {
        draw_debug_bones(pixmap, sp_pelvis, sp_waist, sp_chest, sp_neck, sp_head, &projected_legs, &tail_proj, &proj, &skel, tf);
    }

    // =========================================================================
    // PASS 4: State-specific VFX sticker overlays (Loading, Meow, Purr, Dizzy, Sleep Zzz)
    // =========================================================================
    match state.anim {
        CatAnim::Loading => {
            draw_loading_spinner(pixmap, sp_head.0, sp_head.1 - 24.0, state.total_time, tf);
        }
        CatAnim::Meow => {
            let pop = ((state.anim_time / 0.16).min(1.0) * PI * 0.5).sin();
            let side = if state.yaw.cos() >= 0.0 { 1.0 } else { -1.0 };
            draw_meow_bubble(pixmap, sp_head.0 + side * 21.0, sp_head.1 - 24.0 - pop * 4.0, pop, tf);
        }
        CatAnim::Purr => {
            let rise = (state.anim_time / state.state_duration.max(0.1)).clamp(0.0, 1.0);
            let alpha = ((1.0 - rise * 0.55) * 255.0) as u8;
            let side = if state.yaw.cos() >= 0.0 { 1.0 } else { -1.0 };
            draw_heart(
                pixmap,
                sp_head.0 + side * 16.0,
                sp_head.1 - 18.0 - rise * 14.0,
                5.4,
                rgba(248, 114, 152, alpha),
                tf,
            );
        }
        CatAnim::Sleep => {
            for i in 0..3 {
                let phase = (state.total_time * 0.55 + i as f32 * 0.33) % 1.0;
                let zx = sp_head.0 + 10.0 + phase * 13.0 + (phase * TAU).sin() * 2.5;
                let zy = sp_head.1 - 12.0 - phase * 24.0;
                let size = 4.4 + phase * 3.8;
                let alpha = ((phase * PI).sin().clamp(0.15, 1.0) * 245.0) as u8;
                draw_letter_z(pixmap, zx, zy, size, alpha, tf);
            }
        }
        CatAnim::Dizzy => {
            for i in 0..3 {
                let a = state.total_time * 5.4 + i as f32 * (TAU / 3.0);
                let sx = ANCHOR_X + a.cos() * 22.0;
                let sy = ANCHOR_Y - 40.0 + a.sin() * 5.5;
                let star_r = 4.6 + a.sin() * 1.0;
                draw_four_point_star(pixmap, sx, sy, star_r, rgba(252, 206, 56, 255), tf);
            }
        }
        _ => {}
    }
}

/// Curled rolling black cat ball when mouse wheel scrolls.
fn render_roll_ball(pixmap: &mut Pixmap, state: &CatState, skel: &ResolvedSkeleton, tf: Transform) {
    let cx = ANCHOR_X;
    let cy = ANCHOR_Y - 19.0;
    let rot_deg = skel.roll_spin.to_degrees() % 360.0;

    draw_ground_shadow(pixmap, cx, ANCHOR_Y + 2.5, 18.5, 5.0, tf);

    let rot_tf = Transform::from_rotate_at(rot_deg, cx, cy).post_concat(tf);
    let ball = circle_path(cx, cy, 17.0).unwrap();

    // Two pointed ears poking out of the curled ball
    let mut el = PathBuilder::new();
    el.move_to(cx - 11.5, cy - 10.0);
    el.quad_to(cx - 12.5, cy - 22.0, cx - 10.0, cy - 24.5);
    el.quad_to(cx - 5.0, cy - 19.0, cx - 2.0, cy - 15.0);
    el.close();
    let ear_l = el.finish().unwrap();

    let mut er = PathBuilder::new();
    er.move_to(cx + 11.5, cy - 10.0);
    er.quad_to(cx + 12.5, cy - 22.0, cx + 10.0, cy - 24.5);
    er.quad_to(cx + 5.0, cy - 19.0, cx + 2.0, cy - 15.0);
    er.close();
    let ear_r = er.finish().unwrap();

    let shapes = [&ball, &ear_l, &ear_r];
    draw_unified_pass(pixmap, &shapes, &[], &[], &[], rgba(18, 22, 34, 42), 5.2, rot_tf);
    draw_unified_pass(pixmap, &shapes, &[], &[], &[], Color::WHITE, 4.1, rot_tf);
    draw_unified_pass(pixmap, &shapes, &[], &[], &[], cat_black(), 0.0, rot_tf);

    // Golden happy arcs inside rolling ball
    draw_happy_arc(pixmap, cx - 5.5, cy - 2.0, 3.2, cat_gold_eye(), rot_tf);
    draw_happy_arc(pixmap, cx + 5.5, cy - 2.0, 3.2, cat_gold_eye(), rot_tf);

    // Motion speed arcs
    for i in 0..2 {
        let a = skel.roll_spin * 0.8 + i as f32 * PI;
        let mut ab = PathBuilder::new();
        let r = 24.5;
        ab.move_to(cx + r * a.cos(), cy + r * a.sin());
        let a2 = a + 0.65 * state.roll_dir;
        let am = (a + a2) * 0.5;
        ab.quad_to(
            cx + (r + 2.0) * am.cos(),
            cy + (r + 2.0) * am.sin(),
            cx + r * a2.cos(),
            cy + r * a2.sin(),
        );
        if let Some(arc) = ab.finish() {
            stroke_round(pixmap, &arc, rgba(130, 140, 165, 165), 2.0, tf);
        }
    }
}

/// Crisp 32x32 / 64x64 matte-black cat-head sticker icon for the tray & Windows Explorer!
pub fn render_tray_icon(size: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("valid tray icon size");
    let s = size as f32 / 32.0;
    let tf = Transform::from_scale(s, s);

    let cx = 16.0;
    let cy = 19.0;
    let head = oval_path(cx, cy, 10.6, 9.2).unwrap();

    let mut el = PathBuilder::new();
    el.move_to(cx - 9.2, cy - 2.0);
    el.quad_to(cx - 10.2, cy - 11.5, cx - 8.2, cy - 14.5);
    el.quad_to(cx - 3.6, cy - 10.8, cx - 1.4, cy - 7.8);
    el.close();
    let ear_l = el.finish().unwrap();

    let mut er = PathBuilder::new();
    er.move_to(cx + 9.2, cy - 2.0);
    er.quad_to(cx + 10.2, cy - 11.5, cx + 8.2, cy - 14.5);
    er.quad_to(cx + 3.6, cy - 10.8, cx + 1.4, cy - 7.8);
    er.close();
    let ear_r = er.finish().unwrap();

    let shapes = [&head, &ear_l, &ear_r];
    draw_unified_pass(&mut pixmap, &shapes, &[], &[], &[], Color::WHITE, 2.3, tf);
    draw_unified_pass(&mut pixmap, &shapes, &[], &[], &[], cat_black(), 0.0, tf);

    // Iconic hollow golden ring eyes!
    draw_hollow_gold_eye(&mut pixmap, cx - 4.2, cy - 0.3, 2.5, 2.7, 1.35, tf);
    draw_hollow_gold_eye(&mut pixmap, cx + 4.2, cy - 0.3, 2.5, 2.7, 1.35, tf);

    pixmap
}

// =============================================================================
// 3D Geometry, Face Projection & Rendering Helpers
// =============================================================================

fn rotate_head_vec(v: Vec3, yaw: f32, pitch: f32, roll: f32) -> Vec3 {
    // Roll around X
    let (cr, sr) = (roll.cos(), roll.sin());
    let x1 = v.x;
    let y1 = v.y * cr - v.z * sr;
    let z1 = v.y * sr + v.z * cr;
    // Pitch around Y (+pitch tilts +X upward toward +Z)
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let x2 = x1 * cp - z1 * sp;
    let y2 = y1;
    let z2 = x1 * sp + z1 * cp;
    // Yaw around Z
    let (cy, sy) = (yaw.cos(), yaw.sin());
    Vec3::new(x2 * cy - y2 * sy, x2 * sy + y2 * cy, z2)
}

fn build_3d_ear(proj: &Projector, skel: &ResolvedSkeleton, side: f32) -> Path {
    // True volumetric 3D cone ear: projects base circle + tip so the ear ALWAYS looks plump
    // and pointed from every 360-degree angle (zero edge-on needle collapse!).
    let fold_x = skel.ear_fold * 5.0;
    let fold_z = skel.ear_fold.min(0.0) * 3.5;

    let base_3d = skel.head.add(rotate_head_vec(
        Vec3::new(-1.2, side * 5.8, 6.2),
        skel.head_yaw,
        skel.head_pitch,
        skel.head_roll,
    ));
    let tip_3d = skel.head.add(rotate_head_vec(
        Vec3::new(-1.6 + fold_x, side * 7.8, 21.8 + fold_z),
        skel.head_yaw,
        skel.head_pitch,
        skel.head_roll,
    ));

    let b = proj.project(base_3d);
    let t = proj.project(tip_3d);

    let dx = t.0 - b.0;
    let dy = t.1 - b.1;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let nx = -dy / len;
    let ny = dx / len;

    let base_r = 6.2;
    let tip_r = 1.1;

    let bl = (b.0 - nx * base_r, b.1 - ny * base_r);
    let br = (b.0 + nx * base_r, b.1 + ny * base_r);
    let tl = (t.0 - nx * tip_r, t.1 - ny * tip_r);
    let tr = (t.0 + nx * tip_r, t.1 + ny * tip_r);

    // Subtle organic curvature along ear edges
    let ml = ((bl.0 + tl.0) * 0.5 - nx * 0.8, (bl.1 + tl.1) * 0.5 - ny * 0.8);
    let mr = ((br.0 + tr.0) * 0.5 + nx * 0.8, (br.1 + tr.1) * 0.5 + ny * 0.8);

    let mut pb = PathBuilder::new();
    pb.move_to(bl.0, bl.1);
    pb.quad_to(ml.0, ml.1, tl.0, tl.1);
    pb.quad_to(t.0 + dx / len * 1.1, t.1 + dy / len * 1.1, tr.0, tr.1);
    pb.quad_to(mr.0, mr.1, br.0, br.1);
    pb.close();
    pb.finish().unwrap()
}

/// Projects both eyes and mouth onto the 3D head surface so:
/// - Pure side profile shows ONE sleek foreshortened vertical-oval golden ring eye right near the edge (just like @bitan_builds!)
/// - Turning toward front smoothly reveals BOTH symmetrical golden ring eyes (`O  O`)!
/// - Facing away smoothly hides eyes behind the head!
fn draw_3d_black_cat_face(
    pixmap: &mut Pixmap,
    proj: &Projector,
    skel: &ResolvedSkeleton,
    total_time: f32,
    tf: Transform,
) {
    let eye_specs = [
        (Vec3::new(9.8, -4.6, 0.3), Vec3::new(0.92, -0.38, 0.04)), // Left eye
        (Vec3::new(9.8, 4.6, 0.3), Vec3::new(0.92, 0.38, 0.04)),   // Right eye
    ];

    for (idx, &(local_pos, local_norm)) in eye_specs.iter().enumerate() {
        let pos_3d = skel.head.add(rotate_head_vec(
            local_pos,
            skel.head_yaw,
            skel.head_pitch,
            skel.head_roll,
        ));
        let norm_3d = rotate_head_vec(local_norm, skel.head_yaw, skel.head_pitch, skel.head_roll);
        let (_, _, facing) = proj.project_dir(norm_3d);

        // Smooth backface culling: hide eye once it rotates around behind the head silhouette
        if facing < 0.08 {
            continue;
        }

        let (ex, ey, _) = proj.project(pos_3d);
        let base_r = if skel.eye_style == EyeStyle::Wide { 3.3 } else { 2.85 };
        // Real 3D foreshortening: front view = round ring, side profile = sleek vertical oval ring!
        let rx = base_r * (0.44 + 0.56 * facing.clamp(0.0, 1.0));
        let ry = base_r * 1.15;

        match skel.eye_style {
            EyeStyle::Purr => {
                draw_happy_arc(pixmap, ex, ey + 0.4, rx.max(2.3), cat_gold_eye(), tf);
            }
            EyeStyle::Sleepy => {
                draw_sleepy_arc(pixmap, ex, ey + 0.5, rx.max(2.3), cat_gold_eye(), tf);
            }
            EyeStyle::Spiral => {
                let sign = if idx == 0 { 1.0 } else { -1.0 };
                draw_spiral_eye(pixmap, ex, ey, total_time * 8.5 * sign, cat_gold_eye(), tf);
            }
            EyeStyle::Normal | EyeStyle::Wide => {
                if skel.eye_open < 0.25 {
                    draw_sleepy_arc(pixmap, ex, ey + 0.4, rx.max(2.2), cat_gold_eye(), tf);
                } else {
                    let h = (ry * skel.eye_open).max(1.0);
                    draw_hollow_gold_eye(pixmap, ex, ey, rx, h, 1.45, tf);
                }
            }
        }
    }

    // Open cute pink oval mouth ONLY when meowing (keeps idle/walk sleek & iconic!)
    if skel.mouth_open > 0.12 {
        let mouth_norm = rotate_head_vec(Vec3::new(1.0, 0.0, -0.1), skel.head_yaw, skel.head_pitch, skel.head_roll);
        let (_, _, m_facing) = proj.project_dir(mouth_norm);
        if m_facing > 0.05 {
            let mouth_3d = skel.head.add(rotate_head_vec(
                Vec3::new(12.2, 0.0, -4.6),
                skel.head_yaw,
                skel.head_pitch,
                skel.head_roll,
            ));
            let (mx, my, _) = proj.project(mouth_3d);
            let mrx = 2.6 * (0.5 + 0.5 * m_facing) * skel.mouth_open;
            let mry = 3.0 * skel.mouth_open;
            if let Some(m) = oval_path(mx, my, mrx, mry) {
                fill_shape(pixmap, &m, cat_mouth_pink(), tf);
            }
            if let Some(tongue) = oval_path(mx, my + mry * 0.42, mrx * 0.68, mry * 0.42) {
                fill_shape(pixmap, &tongue, rgba(255, 178, 194, 255), tf);
            }
        }
    }
}

/// Iconic @bitan_builds glowing hollow golden ring eye!
fn draw_hollow_gold_eye(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    ring_w: f32,
    tf: Transform,
) {
    if let Some(p) = oval_path(x, y, rx, ry) {
        fill_shape(pixmap, &p, cat_black(), tf);
        stroke_round(pixmap, &p, cat_gold_eye(), ring_w, tf);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_unified_pass(
    pixmap: &mut Pixmap,
    filled: &[&Path],
    spine: &[(Path, f32)],
    legs: &[(Path, f32)],
    tail: &[(Path, f32)],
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
        if pad > 0.01 {
            pixmap.stroke_path(p, &paint, &outline_stroke, tf, None);
        }
    }

    for list in [spine, legs, tail] {
        for (p, w) in list {
            let st = Stroke {
                width: w + pad * 2.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(p, &paint, &st, tf, None);
        }
    }
}

/// Optional color-coded skeletal debug overlay (matches the `Show bones` view!).
#[allow(clippy::too_many_arguments)]
fn draw_debug_bones(
    pixmap: &mut Pixmap,
    pelvis: (f32, f32, f32),
    waist: (f32, f32, f32),
    chest: (f32, f32, f32),
    neck: (f32, f32, f32),
    head: (f32, f32, f32),
    legs: &[((f32, f32, f32), (f32, f32, f32), (f32, f32, f32)); 4],
    tail: &[(f32, f32, f32); TAIL_JOINTS],
    proj: &Projector,
    skel: &ResolvedSkeleton,
    tf: Transform,
) {
    let spine_col = rgba(250, 198, 66, 235);
    let ear_col = rgba(102, 224, 134, 235);
    let front_col = rgba(246, 114, 152, 235);
    let back_col = rgba(84, 186, 250, 235);
    let tail_col = rgba(182, 132, 252, 235);

    draw_polyline(
        pixmap,
        &[(pelvis.0, pelvis.1), (waist.0, waist.1), (chest.0, chest.1), (neck.0, neck.1), (head.0, head.1)],
        spine_col,
        1.5,
        tf,
    );
    let ear_tip = proj.project(skel.head.add(rotate_head_vec(
        Vec3::new(-1.8, 0.0, 20.0),
        skel.head_yaw,
        skel.head_pitch,
        skel.head_roll,
    )));
    draw_polyline(pixmap, &[(head.0, head.1), (ear_tip.0, ear_tip.1)], ear_col, 1.5, tf);

    for (i, &(p0, p1, p2)) in legs.iter().enumerate() {
        let c = if i < 2 { front_col } else { back_col };
        draw_polyline(pixmap, &[(p0.0, p0.1), (p1.0, p1.1), (p2.0, p2.1)], c, 1.4, tf);
        for pt in [p0, p1, p2] {
            if let Some(d) = circle_path(pt.0, pt.1, 1.4) {
                fill_shape(pixmap, &d, Color::WHITE, tf);
            }
        }
    }

    let tpts: Vec<(f32, f32)> = tail.iter().map(|p| (p.0, p.1)).collect();
    draw_polyline(pixmap, &tpts, tail_col, 1.5, tf);
    for &(tx, ty) in &tpts {
        if let Some(d) = circle_path(tx, ty, 1.3) {
            fill_shape(pixmap, &d, Color::WHITE, tf);
        }
    }
}

fn draw_ground_shadow(pixmap: &mut Pixmap, cx: f32, cy: f32, rx: f32, ry: f32, tf: Transform) {
    let layers = [(1.0, 20u8), (0.76, 24u8), (0.48, 22u8)];
    for (k, alpha) in layers {
        if let Some(p) = oval_path(cx, cy, rx * k, ry * k) {
            fill_shape(pixmap, &p, rgba(16, 20, 32, alpha), tf);
        }
    }
}

fn draw_paw_pad(pixmap: &mut Pixmap, x: f32, y: f32, lift: f32, tf: Transform) {
    let a = (lift.clamp(0.0, 1.0) * 240.0) as u8;
    let col = rgba(244, 152, 174, a);
    if let Some(main_pad) = oval_path(x, y + 0.6, 2.0, 1.6) {
        fill_shape(pixmap, &main_pad, col, tf);
    }
    for (ox, oy) in [(-1.8, -1.4), (0.0, -2.0), (1.8, -1.4)] {
        if let Some(bean) = circle_path(x + ox, y + oy, 0.85) {
            fill_shape(pixmap, &bean, col, tf);
        }
    }
}

fn draw_swat_arcs(pixmap: &mut Pixmap, x: f32, y: f32, dx: f32, dy: f32, lift: f32, tf: Transform) {
    let len = (dx * dx + dy * dy).sqrt().max(0.01);
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let alpha = (lift * 215.0) as u8;
    let col = rgba(252, 198, 68, alpha);
    for i in 0..2 {
        let off = 6.5 + i as f32 * 4.2;
        let cx = x + ux * off;
        let cy = y + uy * off;
        let mut pb = PathBuilder::new();
        pb.move_to(cx - px * 5.2, cy - py * 5.2);
        pb.quad_to(cx + ux * 4.0, cy + uy * 4.0, cx + px * 5.2, cy + py * 5.2);
        if let Some(p) = pb.finish() {
            stroke_round(pixmap, &p, col, 1.85, tf);
        }
    }
}

fn draw_happy_arc(pixmap: &mut Pixmap, x: f32, y: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x - r, y + r * 0.25);
    pb.quad_to(x, y - r * 0.95, x + r, y + r * 0.25);
    if let Some(p) = pb.finish() {
        stroke_round(pixmap, &p, color, 1.85, tf);
    }
}

fn draw_sleepy_arc(pixmap: &mut Pixmap, x: f32, y: f32, r: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x - r, y - r * 0.15);
    pb.quad_to(x, y + r * 0.85, x + r, y - r * 0.15);
    if let Some(p) = pb.finish() {
        stroke_round(pixmap, &p, color, 1.75, tf);
    }
}

fn draw_spiral_eye(pixmap: &mut Pixmap, x: f32, y: f32, phase: f32, color: Color, tf: Transform) {
    let mut pb = PathBuilder::new();
    let steps = 18;
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let a = phase + u * TAU * 1.65;
        let r = 0.55 + u * 2.9;
        let px = x + a.cos() * r;
        let py = y + a.sin() * r;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    if let Some(p) = pb.finish() {
        stroke_round(pixmap, &p, color, 1.35, tf);
    }
}

fn draw_loading_spinner(pixmap: &mut Pixmap, cx: f32, cy: f32, t: f32, tf: Transform) {
    if let Some(bg) = circle_path(cx, cy, 9.5) {
        fill_shape(pixmap, &bg, rgba(255, 255, 255, 238), tf);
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
            stroke_round(pixmap, &p, rgba(26, 28, 36, alpha), 2.0, tf);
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
    stroke_round(pixmap, &pill, Color::WHITE, 4.4, btf);
    fill_shape(pixmap, &pill, rgba(255, 252, 240, 255), btf);
    stroke_round(pixmap, &pill, rgba(24, 26, 34, 255), 1.8, btf);

    let ink = rgba(24, 26, 34, 255);
    let y0 = cy - 3.6;
    let y1 = cy + 3.6;
    draw_polyline(pixmap, &[(cx - 15.5, y1), (cx - 15.5, y0), (cx - 12.5, cy + 0.5), (cx - 9.5, y0), (cx - 9.5, y1)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx - 2.6, y0), (cx - 6.2, y0), (cx - 6.2, y1), (cx - 2.6, y1)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx - 6.2, cy), (cx - 3.2, cy)], ink, 1.5, btf);
    if let Some(o) = oval_path(cx + 2.4, cy, 2.7, 3.6) {
        stroke_round(pixmap, &o, ink, 1.5, btf);
    }
    draw_polyline(pixmap, &[(cx + 7.4, y0), (cx + 8.8, y1), (cx + 10.4, cy - 0.5), (cx + 12.0, y1), (cx + 13.4, y0)], ink, 1.5, btf);
    draw_polyline(pixmap, &[(cx + 16.4, y0), (cx + 16.4, cy + 1.2)], rgba(242, 152, 48, 255), 1.7, btf);
    if let Some(dot) = circle_path(cx + 16.4, y1 - 0.2, 1.0) {
        fill_shape(pixmap, &dot, rgba(242, 152, 48, 255), btf);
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
        stroke_round(pixmap, &p, rgba(255, 255, 255, (color.alpha() * 255.0) as u8), 2.4, tf);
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
        stroke_round(pixmap, &p, Color::WHITE, 2.2, tf);
        fill_shape(pixmap, &p, color, tf);
    }
}

fn fill_shape(pixmap: &mut Pixmap, path: &Path, color: Color, tf: Transform) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(path, &paint, FillRule::Winding, tf, None);
}

fn stroke_round(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32, tf: Transform) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, tf, None);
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
        stroke_round(pixmap, &p, color, width, tf);
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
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
