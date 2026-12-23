//! Writing a copy of the presentation (PDF, pictures, GIF, PowerPoint…) or the pages to print on
//! another thread: a deck full of photos takes seconds, and the person keeps working meanwhile. The
//! status bar says what is being written and when it is done.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};

use serde_json::Value;

use crate::{SlideApp, i18n};

type Written = Result<Value, String>;

/// A copy being written on its own thread.
pub struct Exporting {
    path: String,
    /// The pages of File › Print, shown in the system's PDF viewer once written.
    preview: Option<PathBuf>,
    rx: Receiver<Written>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Exporting {
    fn name(&self) -> String {
        std::path::Path::new(&self.path).file_name().map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }
}

/// Closing the app waits for the copy: the person asked for that file.
impl Drop for Exporting {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// How long the window waits for a copy, so a small one is done in the same frame.
/// Tests of what an export writes wait for it.
const AT_ONCE: std::time::Duration = if cfg!(test) { std::time::Duration::from_secs(120) } else { std::time::Duration::from_millis(100) };

impl SlideApp {
    /// Runs `file.export` with `params` on another thread, for the path in them. `preview` is a
    /// print preview to open once written. Returns whether the copy is written or being written.
    pub(crate) fn start_export(&mut self, params: Value, preview: Option<PathBuf>) -> bool {
        let path = params.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((doc, slide)) = self.session.active().map(|d| (d.doc.clone(), d.selection.slide)) {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = params.clone();
            let spawned = std::thread::Builder::new().name("lamina-export".into()).stack_size(16 << 20).spawn(move || {
                let run = std::panic::AssertUnwindSafe(|| lamina_engine::cmd::file::export_presentation(&doc, slide, &p));
                let written =
                    std::panic::catch_unwind(run).unwrap_or_else(|_| Err(lamina_engine::EngineError::Internal("file.export".into(), "panic".into())));
                let _ = tx.send(written.map_err(|e| e.to_string()));
            });
            if let Ok(worker) = spawned {
                let job = Exporting { path: path.clone(), preview: preview.clone(), rx, worker: Some(worker) };
                match job.rx.recv_timeout(AT_ONCE) {
                    Ok(written) => return self.exported(&job.path, job.preview.as_deref(), written),
                    Err(RecvTimeoutError::Disconnected) => return self.exported(&job.path, job.preview.as_deref(), Err(stopped(&job))),
                    Err(RecvTimeoutError::Timeout) => {
                        self.set_status(i18n::tf("Exporting {name}…", &[("name", &job.name())]));
                        self.exporting.push(job);
                        return true;
                    }
                }
            }
        }
        let written = self.run("file.export", params);
        self.exported(&path, preview.as_deref(), written)
    }

    /// Takes the copies written since the last frame.
    pub(crate) fn poll_exports(&mut self, ctx: &egui::Context) {
        let mut i = 0;
        while let Some(job) = self.exporting.get(i) {
            let written = match job.rx.try_recv() {
                Ok(written) => written,
                Err(TryRecvError::Disconnected) => Err(stopped(job)),
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
            };
            let job = self.exporting.remove(i);
            self.exported(&job.path, job.preview.as_deref(), written);
        }
        if !self.exporting.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Tells how writing `path` went, and opens it when it is the print `preview`.
    fn exported(&mut self, path: &str, preview: Option<&std::path::Path>, written: Written) -> bool {
        match (written, preview) {
            (Ok(_), None) => self.set_status(i18n::tf("Exported {path}", &[("path", &path)])),
            (Ok(_), Some(_)) => {
                self.open_url(&format!("file:///{}", path.replace('\\', "/").trim_start_matches('/')));
                self.set_status(i18n::t("Opened the presentation as a PDF to print"));
            }
            (Err(e), preview) => {
                if let Some(preview) = preview {
                    self.print_previews.discard(preview);
                }
                // The export dialog and the File screen show the status line, everything else the toast.
                self.set_status(e.clone());
                self.notify(e);
                return false;
            }
        }
        true
    }
}

fn stopped(job: &Exporting) -> String {
    i18n::tf("Writing {name} stopped unexpectedly", &[("name", &job.name())])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use serde_json::json;

    fn message(app: &SlideApp) -> String {
        app.status.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// The window goes on while a copy is written, and says how it ended.
    #[test]
    fn a_long_export_leaves_the_window_free() {
        let mut app = SlideApp::new(lamina_engine::Session::with_new(), crate::Services::default());
        let ctx = egui::Context::default();
        let (tx, rx) = std::sync::mpsc::channel();
        app.exporting.push(Exporting { path: "/decks/Photos.pdf".into(), preview: None, rx, worker: None });
        app.poll_exports(&ctx);
        assert_eq!(app.exporting.len(), 1);
        app.run("slide.new", json!({})).unwrap();
        tx.send(Ok(json!({}))).unwrap();
        app.poll_exports(&ctx);
        assert!(app.exporting.is_empty());
        assert_eq!(message(&app), "Exported /decks/Photos.pdf");

        let (tx, rx) = std::sync::mpsc::channel();
        app.exporting.push(Exporting { path: "/decks/Photos.pdf".into(), preview: None, rx, worker: None });
        drop(tx);
        app.poll_exports(&ctx);
        assert_eq!(message(&app), "Writing Photos.pdf stopped unexpectedly");
    }

    /// The copy is of the presentation as it was when the export started, and closing the app
    /// waits for it.
    #[test]
    fn an_export_is_written_before_the_app_goes() {
        let path = std::env::temp_dir().join(format!("lamina-export-{}.lamina", std::process::id()));
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            std::fs::write(&p, b"written").unwrap();
            let _ = tx.send(Ok(json!({})));
        });
        drop(Exporting { path: String::new(), preview: None, rx, worker: Some(worker) });
        assert_eq!(std::fs::read(&path).unwrap(), b"written");
        std::fs::remove_file(&path).ok();
    }
}
