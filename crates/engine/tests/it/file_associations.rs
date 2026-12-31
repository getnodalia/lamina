//! The files Lámina opens are the files its installers say it opens: the Linux MIME package and
//! desktop entry, the macOS document types and the Windows registrations name the same
//! extensions, and each of them really opens.

use std::path::Path;

use lamina_engine::Session;
use lamina_engine::cmd::base64_encode;
use lamina_engine::cmd::file::{format_for_path, save_bytes, writable_format_for_path};
use serde_json::json;

/// What a double-click in the file manager is meant to open, with the MIME type the desktop
/// entry declares for it.
const ASSOCIATED: &[(&str, &str)] = &[
    ("lam", "application/x-lamina"),
    ("lamina", "application/x-lamina"),
    ("pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    ("potx", "application/vnd.openxmlformats-officedocument.presentationml.template"),
    ("ppsx", "application/vnd.openxmlformats-officedocument.presentationml.slideshow"),
];

fn packaging(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging").join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

#[test]
fn every_installer_names_every_associated_extension() {
    let mime = packaging("linux/dev.danielmiguelt.Lamina.mime.xml");
    let plist = packaging("macos/Info.plist.in");
    let wix = packaging("windows/lamina.wxs");
    for (ext, _) in ASSOCIATED {
        // The Linux package defines only Lámina's own type; Office's come with shared-mime-info.
        if matches!(*ext, "lam" | "lamina") {
            assert!(mime.contains(&format!("pattern=\"*.{ext}\"")), "mime.xml: .{ext}");
        }
        assert!(plist.contains(&format!("<string>{ext}</string>")), "Info.plist.in: .{ext}");
        assert!(wix.contains(&format!("Name=\".{ext}\"")), "lamina.wxs: .{ext}");
    }
}

#[test]
fn the_desktop_entry_lists_the_mime_type_of_every_associated_extension() {
    let desktop = packaging("linux/dev.danielmiguelt.Lamina.desktop");
    let line = desktop.lines().find_map(|l| l.strip_prefix("MimeType=")).expect("MimeType=");
    for (ext, mime) in ASSOCIATED {
        assert!(line.split(';').any(|m| m == *mime), ".{ext}: {mime}");
    }
}

#[test]
fn every_associated_format_opens_again_with_its_slides() {
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    let slides = s.doc().unwrap().doc.slides.len();
    assert!(slides >= 3, "{slides}");

    for (ext, _) in ASSOCIATED {
        let name = format!("deck.{ext}");
        // Both native extensions are written by the one native format.
        let format = if *ext == "lam" { "lamina" } else { ext };
        assert_eq!(format_for_path(&name), format, "{name} is written as itself");
        assert_eq!(writable_format_for_path(&name), Some(format), "{name} can be saved to");
        let bytes = save_bytes(&s.doc().unwrap().doc, format).unwrap_or_else(|e| panic!(".{ext}: {e}"));
        let mut reopened = Session::new();
        reopened.execute("file.openBytes", &json!({"name": name, "data": base64_encode(&bytes)})).unwrap_or_else(|e| panic!(".{ext}: {e}"));
        assert_eq!(reopened.doc().unwrap().doc.slides.len(), slides, ".{ext}");
    }
}
