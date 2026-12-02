//! Renders the whole Lámina window offscreen (wgpu, no window) to a PNG, so the interface can be
//! looked at in light and dark without a display.
//!
//! `cargo run -p lamina-ui-egui --example snapshot -- [--sample] [--dark] [--size 1440x900]
//!  [--scale 1] out.png`

use lamina_engine::Session;
use lamina_ui_egui::{Services, SlideApp};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut sample = false;
    let mut dark = false;
    let mut size = (1440.0f32, 900.0f32);
    let mut scale = 1.0f32;
    let mut out = "snapshot.png".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sample" => sample = true,
            "--dark" => dark = true,
            "--size" => {
                i += 1;
                if let Some((w, h)) = args.get(i).and_then(|s| s.split_once('x')) {
                    size = (w.parse().unwrap_or(size.0), h.parse().unwrap_or(size.1));
                }
            }
            "--scale" => {
                i += 1;
                scale = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(scale);
            }
            other => out = other.to_string(),
        }
        i += 1;
    }
    let mut session = Session::with_new();
    if sample && let Err(e) = lamina_engine::sample::open_sample(&mut session) {
        eprintln!("sample: {e}");
    }
    let mut harness =
        egui_kittest::Harness::builder().with_size(egui::vec2(size.0, size.1)).with_pixels_per_point(scale).with_max_steps(12).wgpu().build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            {
                let mut app = SlideApp::new(session, Services::default());
                if dark {
                    app.ui.brightness = lamina_ui_egui::theme::Brightness::Dark;
                }
                app
            },
        );
    harness.run_steps(8);
    let img = harness.render().expect("render");
    img.save(&out).expect("save png");
    eprintln!("wrote {out} ({}x{})", img.width(), img.height());
}
