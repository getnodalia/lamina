//! Macro-enabled files keep their VBA project byte for byte; other formats leave it out.
use std::sync::Arc;

use lamina_model::{Presentation, VbaPart};

fn part(name: &str, content_type: &str, rel_type: &str, owner: &str, data: &[u8]) -> VbaPart {
    VbaPart { name: name.into(), content_type: content_type.into(), rel_type: rel_type.into(), owner: owner.into(), data: Arc::new(data.to_vec()) }
}

fn macro_deck() -> Presentation {
    Presentation {
        vba: vec![
            part(
                "ppt/vbaProject.bin",
                "application/vnd.ms-office.vbaProject",
                "http://schemas.microsoft.com/office/2006/relationships/vbaProject",
                "ppt/presentation.xml",
                b"\xD0\xCF\x11\xE0 synthetic project \x00\xFF",
            ),
            part(
                "ppt/vbaProjectSignature.bin",
                "application/vnd.ms-office.vbaProjectSignature",
                "http://schemas.microsoft.com/office/2006/relationships/vbaProjectSignature",
                "ppt/vbaProject.bin",
                b"synthetic signature",
            ),
        ],
        ..Default::default()
    }
}

#[test]
fn macro_formats_keep_the_project_and_its_signature() {
    let p = macro_deck();
    for ext in ["pptm", "potm", "ppsm"] {
        let bytes = lamina_pptx::export_as(&p, ext).expect("export");
        let back = lamina_pptx::import(&bytes).expect("import");
        assert_eq!(back.vba, p.vba, "{ext}");
        // And a second save keeps them too.
        let again = lamina_pptx::import(&lamina_pptx::export_as(&back, ext).expect("export")).expect("import");
        assert_eq!(again.vba, p.vba, "{ext}");
    }
}

#[test]
fn formats_without_macros_leave_the_project_out() {
    let p = macro_deck();
    for ext in ["pptx", "potx", "ppsx"] {
        let back = lamina_pptx::import(&lamina_pptx::export_as(&p, ext).expect("export")).expect("import");
        assert!(back.vba.is_empty(), "{ext}");
    }
}

#[test]
fn a_part_name_that_could_overwrite_the_deck_is_not_written() {
    let mut p = macro_deck();
    p.vba[0].name = "ppt/presentation.xml".into();
    p.vba[1].name = "ppt/vba/../slides/slide1.bin".into();
    let back = lamina_pptx::import(&lamina_pptx::export_as(&p, "pptm").expect("export")).expect("import");
    assert!(back.vba.is_empty());
    assert_eq!(back.slides.len(), p.slides.len());
}
