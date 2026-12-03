//! Documents the file manager asks the running Lámina to open, and the macOS quit event.
//!
//! Finder double-clicks, Open With, drops on the Dock icon and `open -a Lámina deck.pptx` reach
//! macOS apps as a `kAEOpenDocuments` Apple event rather than as arguments, and on Linux and
//! Windows a second launch that only names files should open them in the window already running.
//! Both arrive through `nodalia-open` (nodalia-design), shared by every Nodalia app; its
//! Objective-C interop is isolated in that crate, so this workspace keeps `unsafe` forbidden.

use lamina_ui_egui::SlideApp;
use nodalia_open::{Inbox, Request};

/// Open the documents and act on the quit requests that arrived since the last frame.
pub fn poll(inbox: &Inbox, app: &mut SlideApp, ctx: &egui::Context) {
    for e in inbox.drain() {
        match e {
            Request::Open(paths) => {
                for p in paths.iter().filter_map(|p| p.to_str()) {
                    if let Err(e) = app.open_path(p) {
                        let safe_p = p.replace(['\r', '\n'], " ");
                        log::error!("{safe_p}: {e}");
                        app.set_status(format!("Couldn't open {safe_p}: {e}"));
                    }
                }
            }
            Request::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}
