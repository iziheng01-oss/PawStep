use std::f32::consts::PI;
use std::path::Path;

use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::render::{render_cat, render_tray_icon, CANVAS_LOGICAL};
use crate::state::{CatAnim, CatState, ClickRipple, RippleKind};

/// Generates a rich 4x5 visual verification sheet of the 3D-rigged black cat:
/// - Row 0: 8-direction turntable preview (E, SE, S, SW, W)
/// - Row 1: Remaining angles + Show Bones view (NW, N, NE, Side + Bones, Front + Bones)
/// - Row 2: Interactive clicks & reactions (LeftPaw, BothPaws, Meow, Purr, Loading)
/// - Row 3: Motion & resting poses (Run, Sit, Stretch, Dizzy, Sleep) — dark tiles verify sticker pop!
pub fn generate_preview_sheet(out_path: &Path) -> Result<(), String> {
    let cell = 160u32;
    let cols = 5u32;
    let rows = 4u32;
    let width = cols * cell;
    let height = rows * cell;

    let mut sheet = Pixmap::new(width, height).ok_or("failed to allocate sheet")?;

    for y in 0..height {
        for x in 0..width {
            let row = y / cell;
            let col = x / cell;
            let dark_tile = row == 3 && (col % 2 == 1);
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

    // Row 0: Walk turntable (W, SW, S, SE, E)
    let row0_yaws = [PI, PI * 0.75, PI * 0.5, PI * 0.25, 0.0];
    for (c, &yaw) in row0_yaws.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = CatAnim::Walk;
        st.walk_cycle = 1.15;
        st.total_time = 0.4;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, false);
        blit(&mut sheet, &tile, c as u32, 0, cell);
    }

    // Row 1: Back angles + Show Bones verification (NW, N, NE, Left+Bones, Front+Bones)
    let row1_specs = [
        (-PI * 0.75, CatAnim::Walk, false),
        (-PI * 0.5, CatAnim::Walk, false),
        (-PI * 0.25, CatAnim::Walk, false),
        (PI, CatAnim::Walk, true),
        (PI * 0.5, CatAnim::Sit, true),
    ];
    for (c, &(yaw, anim, bones)) in row1_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = anim;
        st.walk_cycle = 1.15;
        st.total_time = 0.4;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, bones);
        blit(&mut sheet, &tile, c as u32, 1, cell);
    }

    // Row 2: Clicks & reactions
    let row2_specs: [(CatAnim, f32, f32, bool); 5] = [
        (CatAnim::LeftPaw, 0.14, PI * 0.78, true),
        (CatAnim::BothPaws, 0.15, PI * 0.22, true),
        (CatAnim::Meow, 0.18, PI * 0.34, false),
        (CatAnim::Purr, 0.35, PI * 0.65, false),
        (CatAnim::Loading, 0.45, PI * 0.42, false),
    ];
    for (c, &(anim, at, yaw, ripple)) in row2_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = anim;
        st.anim_time = at;
        st.state_duration = 0.35;
        st.total_time = 0.8;
        if ripple {
            let rx = yaw.cos() * 24.0;
            let ry = yaw.sin() * 10.0 - 8.0;
            st.ripples.push(ClickRipple {
                x: rx,
                y: ry,
                age: 0.12,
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
        blit(&mut sheet, &tile, c as u32, 2, cell);
    }

    // Row 3: Dynamic motion & resting poses (Run, Roll, Stretch, Dizzy, Sleep)
    let row3_specs: [(CatAnim, f32, f32); 5] = [
        (CatAnim::Run, PI, 1.5),
        (CatAnim::Roll, 0.0, 0.28),
        (CatAnim::Stretch, 0.0, 0.38),
        (CatAnim::Dizzy, PI * 0.2, 0.55),
        (CatAnim::Sleep, PI * 0.25, 0.8),
    ];
    for (c, &(anim, yaw, at)) in row3_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.yaw = yaw;
        st.anim = anim;
        st.anim_time = at;
        st.state_duration = 0.8;
        st.walk_cycle = 1.3;
        st.total_time = 1.2;
        st.snap_pose_for_preview();
        render_cat(&mut tile, &st, scale, 0.0, 0.0, false, false);
        blit(&mut sheet, &tile, c as u32, 3, cell);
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

/// Exports a multi-resolution (32x32 + 64x64) PNG-in-ICO file for Windows Explorer executable icon.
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
