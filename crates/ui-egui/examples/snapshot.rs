//! Renders the whole Lámina window offscreen (wgpu, no window) to a PNG, so the interface can be
//! looked at in light and dark without a display.
//!
//! `cargo run -p lamina-ui-egui --example snapshot -- [--sample] [--dark] [--spanish] [--tab View] [--file-page info] [--dialog id] [--size 1440x900]
//!  [--scale 1] [--app 'id={json}']… [--cmd 'id={json}']… [--click 'label']… [--recent file]… out.png`
//! (each `--app` runs an app command, e.g. `app.preferences={"pane":"editing"}`; each `--cmd` runs an engine command first; each
//! `--click` clicks the widget with that accessible label once the window is drawn; each `--recent` lists a recent file)

use lamina_engine::Session;
use lamina_ui_egui::{Services, SlideApp};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut sample = false;
    let mut dark = false;
    let mut tab: Option<String> = None;
    let mut dialog: Option<String> = None;
    let mut file_page: Option<String> = None;
    let mut spanish = false;
    let mut size = (1440.0f32, 900.0f32);
    let mut scale = 1.0f32;
    let mut out = "snapshot.png".to_string();
    let mut cmds: Vec<String> = Vec::new();
    let mut clicks: Vec<String> = Vec::new();
    let mut app_cmds: Vec<String> = Vec::new();
    let mut recent: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sample" => sample = true,
            "--dark" => dark = true,
            "--tab" => {
                i += 1;
                tab = args.get(i).cloned();
            }
            "--file-page" => {
                i += 1;
                file_page = args.get(i).cloned();
            }
            "--spanish" => spanish = true,
            "--dialog" => {
                i += 1;
                dialog = args.get(i).cloned();
            }
            "--size" => {
                i += 1;
                if let Some((w, h)) = args.get(i).and_then(|s| s.split_once('x')) {
                    size = (w.parse().unwrap_or(size.0), h.parse().unwrap_or(size.1));
                }
            }
            "--cmd" => {
                i += 1;
                cmds.extend(args.get(i).cloned());
            }
            "--click" => {
                i += 1;
                clicks.extend(args.get(i).cloned());
            }
            "--recent" => {
                i += 1;
                recent.extend(args.get(i).cloned());
            }
            "--app" => {
                i += 1;
                app_cmds.extend(args.get(i).cloned());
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
    for cmd in &cmds {
        let (id, params) = cmd.split_once('=').unwrap_or((cmd, "{}"));
        match serde_json::from_str(params) {
            Ok(params) => {
                if let Err(e) = session.execute(id, &params) {
                    eprintln!("{id}: {e}");
                }
            }
            Err(e) => eprintln!("{id}: {e}"),
        }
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
                    app.ui.system_theme = false;
                }
                app.ui.recent = recent.clone();
                if let Some(tab) = tab {
                    app.ui.tab = tab;
                }
                if spanish {
                    app.ui.language = Some(lamina_ui_egui::i18n::Language::Es);
                }
                if let Some(code) = std::env::var("LAMINA_LANG").ok().map(|c| lamina_ui_egui::i18n::Language::from_locale(&c)) {
                    app.ui.language = Some(code);
                }
                if let Some(page) = file_page
                    && let Err(e) = app.run("app.backstage", serde_json::json!({ "page": page }))
                {
                    eprintln!("app.backstage: {e}");
                }
                if let Some(id) = dialog {
                    app.dialog = Some(lamina_ui_egui::dialogs::Dialog::new(&id));
                }
                for cmd in &app_cmds {
                    let (id, params) = cmd.split_once('=').unwrap_or((cmd, "{}"));
                    let params = serde_json::from_str(params).unwrap_or_default();
                    if let Err(e) = app.run(id, params) {
                        eprintln!("{id}: {e}");
                    }
                }
                app
            },
        );
    harness.run_steps(8);
    // The thumbnails of the recent files are drawn on another thread.
    for _ in &recent {
        std::thread::sleep(std::time::Duration::from_millis(700));
        harness.run_steps(2);
    }
    for label in &clicks {
        use egui_kittest::kittest::Queryable as _;
        match harness.query_by_label(label) {
            Some(node) => node.click(),
            None => eprintln!("--click: nothing is labelled {label:?}"),
        }
        harness.run_steps(8);
    }
    let img = harness.render().expect("render");
    img.save(&out).expect("save png");
    eprintln!("wrote {out} ({}x{})", img.width(), img.height());
}
