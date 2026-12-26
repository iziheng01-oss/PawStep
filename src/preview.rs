use std::f32::consts::PI;
use std::path::Path;

use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::clips::{eval_clip, ClipId, DEFAULT_HEADING};
use crate::render::{render_tray_icon, CatRenderer, DrawOpts};
use crate::rig::CoatKind;

/// Generates a crisp 5x5 contact sheet matching `cat-cursor-xi.vercel.app` style:
/// - Row 0: Black cat Walk (5 phases facing left, col 2 with Show Bones)
/// - Row 1: Black cat Run (5 phases facing left, col 1 with Show Bones)
/// - Row 2: Black cat Roll (5 phases)
/// - Row 3: Black cat LeftPaw windup, LeftPaw hit, BothPaws hit, Meow!, Loading (forehead spinner)
/// - Row 4: Black cat Purr360, SpinFall (stars+spiral), Sleep (Zzz), Orange cat Walk, Orange cat Sit
pub fn generate_preview_sheet(out_path: &Path) -> Result<(), String> {
    let cell = 200u32;
    let cols = 5u32;
    let rows = 5u32;
    let width = cols * cell;
    let height = rows * cell;

    let mut sheet = Pixmap::new(width, height).ok_or("failed to allocate sheet")?;

    // Background matches `#EAEAEA` / subtle checkerboard of `cat-cursor-xi.vercel.app`
    for y in 0..height {
        for x in 0..width {
            let row = y / cell;
            let col = x / cell;
            let bg = if (row + col) % 2 == 0 {
                Color::from_rgba8(0xEA, 0xEA, 0xEA, 255)
            } else {
                Color::from_rgba8(0xE1, 0xE1, 0xDE, 255)
            };
            sheet.pixels_mut()[(y * width + x) as usize] = bg.premultiply().to_color_u8();
        }
    }

    let mut tile = Pixmap::new(cell, cell).ok_or("failed to allocate tile")?;
    let mut renderer = CatRenderer::new();
    let yaw_left = -PI * 0.5;

    let mut draw_cell = |col: u32,
                         row: u32,
                         clip: ClipId,
                         q: f32,
                         yaw: f32,
                         coat: CoatKind,
                         scale: f32,
                         debug: bool| {
        tile.fill(Color::TRANSPARENT);
        let mut pose = eval_clip(clip, q, yaw);
        pose.root.yaw += yaw;
        renderer.draw(
            &mut tile,
            &pose,
            DrawOpts {
                x: cell as f32 * 0.5,
                y: cell as f32 * 0.78,
                scale,
                coat,
                debug,
                view: Some([0.0, 0.0, cell as f32, cell as f32]),
                ..DrawOpts::default()
            },
            Transform::identity(),
        );
        blit(&mut sheet, &tile, col, row, cell);
    };

    // Row 0: Walk (facing left, col 2 = Show Bones)
    for c in 0..5u32 {
        draw_cell(c, 0, ClipId::Walk, c as f32 / 5.0, yaw_left, CoatKind::Black, 1.48, c == 2);
    }

    // Row 1: Run (facing left, col 1 = Show Bones)
    for c in 0..5u32 {
        draw_cell(c, 1, ClipId::Run, c as f32 / 5.0, yaw_left, CoatKind::Black, 1.32, c == 1);
    }

    // Row 2: Roll (facing left)
    for c in 0..5u32 {
        draw_cell(c, 2, ClipId::Roll, c as f32 / 5.0, yaw_left, CoatKind::Black, 1.45, false);
    }

    // Row 3: PawLeft windup, PawLeft slap, PawBoth slam, Meow!, Loading (forehead spinner)
    draw_cell(0, 3, ClipId::PawLeft, 0.24, DEFAULT_HEADING, CoatKind::Black, 1.35, false);
    draw_cell(1, 3, ClipId::PawLeft, 0.42, DEFAULT_HEADING, CoatKind::Black, 1.35, false);
    draw_cell(2, 3, ClipId::PawBoth, 0.42, DEFAULT_HEADING, CoatKind::Black, 1.35, false);
    draw_cell(3, 3, ClipId::Meow, 0.40, DEFAULT_HEADING, CoatKind::Black, 1.18, false);
    draw_cell(4, 3, ClipId::Loading, 0.25, DEFAULT_HEADING, CoatKind::Black, 1.45, false);

    // Row 4: Purr360, SpinFall, Sleep, Orange striped cat Walk, Orange striped cat Sit
    draw_cell(0, 4, ClipId::Purr360, 0.38, DEFAULT_HEADING, CoatKind::Black, 1.32, false);
    draw_cell(1, 4, ClipId::SpinFall, 0.72, DEFAULT_HEADING, CoatKind::Black, 1.25, false);
    draw_cell(2, 4, ClipId::Sleep, 0.40, DEFAULT_HEADING, CoatKind::Black, 1.42, false);
    draw_cell(3, 4, ClipId::Walk, 0.30, DEFAULT_HEADING, CoatKind::Orange, 1.45, false);
    draw_cell(4, 4, ClipId::Sit, 0.0, DEFAULT_HEADING, CoatKind::Orange, 1.45, false);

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
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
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
