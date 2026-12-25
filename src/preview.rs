use std::f32::consts::{PI, TAU};
use std::path::Path;

use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::render::{render_cat, render_tray_icon, CANVAS_LOGICAL};
use crate::state::{CatAnim, CatState, ClickRipple, RippleKind};

/// Generates a 5x5 motion-strip visual verification sheet so we can inspect EVERY key phase:
/// - Row 0: Walk 5-frame cycle (Facing Left) + frame 2 with Show Bones
/// - Row 1: Run 5-frame bounding gallop (Extension -> Mid -> Tuck -> Push) + frame 2 with Show Bones
/// - Row 2: Roll 5-frame forward sagittal somersault (0 -> 72 -> 144 -> 216 -> 288 deg)
/// - Row 3: LeftPaw 3-phase swat (Wind-up -> Snap Slap -> Recover) + Meow + Loading
/// - Row 4: Multi-angle turntable (SW, Front, SE, Sit, Sleep) on mixed light/dark tiles
pub fn generate_preview_sheet(out_path: &Path) -> Result<(), String> {
    let cell = 160u32;
    let cols = 5u32;
    let rows = 5u32;
    let width = cols * cell;
    let height = rows * cell;

    let mut sheet = Pixmap::new(width, height).ok_or("failed to allocate sheet")?;

    for y in 0..height {
        for x in 0..width {
            let row = y / cell;
            let col = x / cell;
            let dark_tile = row == 4 && (col % 2 == 1);
            let bg = if dark_tile {
                Color::from_rgba8(30, 33, 42, 255)
            } else if (row + col) % 2 == 0 {
                Color::from_rgba8(236, 237, 240, 255)
            } else {
                Color::from_rgba8(226, 228, 233, 255)
            };
            sheet.pixels_mut()[(y * width + x) as usize] = bg.premultiply().to_color_u8();
        }
    }

    let mut tile = Pixmap::new(cell, cell).ok_or("failed to allocate tile")?;
    let scale = cell as f32 / CANVAS_LOGICAL;

    // Row 0: Walk cycle (Facing Left) — col 2 has Show Bones ON so we verify 3-segment feline legs!
    for c in 0..5u32 {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = PI;
        st.anim = CatAnim::Walk;
        st.walk_cycle = c as f32 * (TAU / 5.0);
        st.total_time = 0.4;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, c == 2);
        blit(&mut sheet, &tile, c, 0, cell);
    }

    // Row 1: Run bounding gallop (Facing Left) — col 1 (full extension) has Show Bones ON!
    let run_phases = [0.6f32, PI * 0.5, 2.7, PI * 1.5, 5.5];
    for (c, &ph) in run_phases.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = PI;
        st.anim = CatAnim::Run;
        st.walk_cycle = ph;
        st.total_time = 0.4;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, c == 1);
        blit(&mut sheet, &tile, c as u32, 1, cell);
    }

    // Row 2: Roll forward sagittal somersault strip (Facing Left: 40 -> 110 -> 180 -> 250 -> 320 deg!)
    let roll_angles = [0.7f32, 1.9, PI, 4.4, 5.5];
    for (c, &ang) in roll_angles.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = PI;
        st.anim = CatAnim::Roll;
        st.roll_angle = ang;
        st.total_time = 0.6;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, false);
        blit(&mut sheet, &tile, c as u32, 2, cell);
    }

    // Row 3: LeftPaw 3 phases (wind-up, snap slap + 3 impact lines, recovery) + Meow + Loading
    let row3: [(CatAnim, f32, f32, bool); 5] = [
        (CatAnim::LeftPaw, 0.11, PI, false),
        (CatAnim::LeftPaw, 0.21, PI, true),
        (CatAnim::BothPaws, 0.22, PI * 0.32, true),
        (CatAnim::Meow, 0.22, PI * 0.34, false),
        (CatAnim::Loading, 0.40, PI * 0.42, false),
    ];
    for (c, &(anim, at, yaw, ripple)) in row3.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = anim;
        st.anim_time = at;
        st.state_duration = 0.42;
        st.total_time = 0.8;
        if ripple {
            let rx = yaw.cos() * 21.0;
            let ry = yaw.sin() * 8.0;
            st.ripples.push(ClickRipple {
                x: rx,
                y: ry,
                age: 0.10,
                duration: 0.36,
                kind: if anim == CatAnim::BothPaws {
                    RippleKind::Middle
                } else {
                    RippleKind::Left
                },
            });
        }
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, true, false);
        blit(&mut sheet, &tile, c as u32, 3, cell);
    }

    // Row 4: Angles & resting poses (SW, Front, SE, Stretch, Sleep)
    let row4: [(CatAnim, f32, f32); 5] = [
        (CatAnim::Walk, PI * 0.75, 1.0),
        (CatAnim::Walk, PI * 0.50, 1.0),
        (CatAnim::Sit, PI * 0.35, 0.0),
        (CatAnim::Stretch, PI, 0.39),
        (CatAnim::Sleep, PI * 0.25, 0.8),
    ];
    for (c, &(anim, yaw, phase)) in row4.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = anim;
        st.anim_time = phase;
        st.state_duration = 0.78;
        st.walk_cycle = phase;
        st.total_time = 1.2;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, false);
        blit(&mut sheet, &tile, c as u32, 4, cell);
    }

    sheet
        .save_png(out_path)
        .map_err(|e| format!("failed to save preview PNG: {e}"))?;
    Ok(())
}

fn blit(sheet: &mut Pixmap, tile: &Pixmap, col: u32, row: u32, cell: u32) {
    sheet.draw_pixmap(
        (col * cell) as i32,
        (row * cell) as i32,
        tile.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

pub fn export_app_ico(out_path: &Path) -> Result<(), String> {
    let sizes = [32u32, 64u32];
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for s in sizes {
        let pm = render_tray_icon(s);
        let bytes = pm.encode_png().map_err(|e| format!("encode_png failed: {e}"))?;
        pngs.push((s, bytes));
    }

    let count = pngs.len() as u16;
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + 16u32 * (pngs.len() as u32);
    for (s, bytes) in &pngs {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += bytes.len() as u32;
    }
    for (_, bytes) in &pngs {
        ico.extend_from_slice(bytes);
    }

    std::fs::write(out_path, ico).map_err(|e| format!("failed to write ICO: {e}"))
}
