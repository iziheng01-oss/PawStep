#![allow(dead_code)]
mod clips;
mod controller;
mod pose;
mod rig;
fn main() {
    let mut cat = controller::CatController::new(300., 500., 1.16);
    cat.set_bounds_rect(0., 0., 2000., 1200.);
    cat.set_dpi_scale(1.25);
    for i in 0..240 {
        let ms = i as f64 / 120. * 1000.;
        let x = 900. - 600. * (std::f32::consts::PI * i as f32 / 56.).cos();
        cat.pointer_move(x, 500., Some(ms));
        let out = cat.update(1. / 120., Some(ms));
        println!("{} {} {:?}", out.x.to_bits(), out.y.to_bits(), out.state);
    }
}
