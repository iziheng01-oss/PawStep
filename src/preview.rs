use std::f32::consts::PI;
use std::path::Path;

use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::config::Coat;
use crate::render::{render_cat, CANVAS_LOGICAL};
use crate::state::{CatAnim, CatState, ClickRipple, RippleKind};

/// Generates a visual contact sheet PNG showing all 5 cat coats and key animation states.
pub fn generate_preview_sheet(out_path: &Path) -> Result<(), String> {
    let cell = 160u32;
    let cols = 5u32;
    let rows = 4u32;
    let width = cols * cell;
    let height = rows * cell;

    let mut sheet = Pixmap::new(width, height).ok_or("failed to allocate sheet")?;

    // Light neutral studio grid background (alternating subtle light/dark tiles in bottom row to verify sticker contrast!)
    for y in 0..height {
        for x in 0..width {
            let row = y / cell;
            let col = x / cell;
            let dark_tile = row == 3 && (col % 2 == 1);
            let bg = if dark_tile {
                Color::from_rgba8(32, 35, 44, 255)
            } else if (row + col) % 2 == 0 {
                Color::from_rgba8(236, 237, 240, 255)
            } else {
                Color::from_rgba8(226, 228, 233, 255)
            };
            let idx = (y * width + x) as usize;
            sheet.pixels_mut()[idx] = bg.premultiply().to_color_u8();
        }
    }

    let mut tile = Pixmap::new(cell, cell).ok_or("failed to allocate tile")?;
    let scale = cell as f32 / CANVAS_LOGICAL;

    // Row 0: All 5 coats in Walk pose
    for (c_idx, &coat) in Coat::ALL.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.facing_angle = 0.0; // facing right
        st.anim = CatAnim::Walk;
        st.walk_cycle = 1.1;
        st.total_time = 0.4;
        render_cat(&mut tile, &st, coat, scale, false);
        sheet.draw_pixmap(
            (c_idx as u32 * cell) as i32,
            0,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Row 1: Interactive click & action poses (Black cat)
    let row1_specs: [(CatAnim, f32, f32, bool); 5] = [
        (CatAnim::LeftPaw, 0.15, 0.15, true),
        (CatAnim::BothPaws, 0.18, 0.18, true),
        (CatAnim::Meow, 0.30, 0.35, false),
        (CatAnim::Purr, 0.30, 0.45, false),
        (CatAnim::Loading, 0.40, 0.35, false),
    ];
    for (c_idx, &(anim, at, angle, ripple)) in row1_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.facing_angle = angle;
        st.anim = anim;
        st.anim_time = at;
        st.state_duration = 0.35;
        st.total_time = 0.7;
        st.swat_dx = 12.0;
        st.swat_dy = -4.0;
        if ripple {
            st.ripples.push(ClickRipple {
                x: 24.0,
                y: -8.0,
                age: 0.14,
                duration: 0.36,
                kind: if anim == CatAnim::BothPaws {
                    RippleKind::Middle
                } else {
                    RippleKind::Left
                },
            });
        }
        render_cat(&mut tile, &st, Coat::Black, scale, true);
        sheet.draw_pixmap(
            (c_idx as u32 * cell) as i32,
            cell as i32,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Row 2: Special poses (Orange tabby)
    let row2_specs: [(CatAnim, f32); 5] = [
        (CatAnim::Sit, PI * 0.35),
        (CatAnim::Run, 0.0),
        (CatAnim::Roll, 0.0),
        (CatAnim::Dizzy, 0.0),
        (CatAnim::Sleep, 0.0),
    ];
    for (c_idx, &(anim, angle)) in row2_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.facing_angle = angle;
        st.anim = anim;
        st.anim_time = 0.35;
        st.walk_cycle = 1.6;
        st.total_time = 1.2;
        render_cat(&mut tile, &st, Coat::Orange, scale, false);
        sheet.draw_pixmap(
            (c_idx as u32 * cell) as i32,
            (2 * cell) as i32,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Row 3: Multi-direction walk & dark-background sticker check
    let row3_specs: [(Coat, f32, CatAnim); 5] = [
        (Coat::Black, PI, CatAnim::Walk),          // walking left
        (Coat::Black, PI * 0.5, CatAnim::Walk),    // walking down (front view, dark bg)
        (Coat::Calico, -PI * 0.5, CatAnim::Walk),  // walking up (back view)
        (Coat::White, PI * 0.35, CatAnim::Meow),   // white cat on dark bg
        (Coat::Tuxedo, 0.0, CatAnim::Sleep),       // tuxedo sleeping
    ];
    for (c_idx, &(coat, angle, anim)) in row3_specs.iter().enumerate() {
        let mut st = CatState::new(0.0, 0.0);
        st.x = 0.0;
        st.y = 0.0;
        st.facing_angle = angle;
        st.anim = anim;
        st.anim_time = 0.25;
        st.walk_cycle = 0.9;
        st.total_time = 1.1;
        render_cat(&mut tile, &st, coat, scale, false);
        sheet.draw_pixmap(
            (c_idx as u32 * cell) as i32,
            (3 * cell) as i32,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet
        .save_png(out_path)
        .map_err(|e| format!("failed to save preview PNG: {e}"))?;
    Ok(())
}

/// Exports a multi-resolution (32x32 + 64x64) PNG-in-ICO file for Windows Explorer executable icon.
pub fn export_app_ico(out_path: &Path) -> Result<(), String> {
    let sizes = [32u32, 64u32];
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for s in sizes {
        let pm = crate::render::render_tray_icon(Coat::Black, s);
        let bytes = pm.encode_png().map_err(|e| format!("encode_png failed: {e}"))?;
        pngs.push((s, bytes));
    }

    let count = pngs.len() as u16;
    let mut ico = Vec::new();
    // ICONDIR header
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + 16u32 * (pngs.len() as u32);
    for (s, bytes) in &pngs {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        ico.push(dim); // width
        ico.push(dim); // height
        ico.push(0);   // color palette
        ico.push(0);   // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += bytes.len() as u32;
    }
    for (_, bytes) in &pngs {
        ico.extend_from_slice(bytes);
    }

    std::fs::write(out_path, ico).map_err(|e| format!("failed to write ICO: {e}"))
}
