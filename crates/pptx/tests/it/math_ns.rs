//! Equations whose math namespace is declared above the equation: on the slide root or on a wrapper.

use std::io::{Cursor, Read, Write};

use lamina_geom::Xfrm;
use lamina_model::text::{Paragraph, Run, RunKind, RunProps, TextBody};
use lamina_model::{Shape, ShapeId, defaults};

const NS_M: &str = r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).expect("entry");
            let mut d = vec![];
            f.read_to_end(&mut d).expect("read");
            (f.name().expect("valid zip entry name").to_string(), d)
        })
        .collect()
}

fn rezip(es: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    for (n, d) in es {
        z.start_file(n.as_str(), o).expect("start");
        z.write_all(d).expect("write");
    }
    z.finish().expect("finish").into_inner()
}

/// Export an equation, move its `xmlns:m` from the equation to the element `host` opens, and
/// return the OMML read back.
fn moved_to(host: &str) -> String {
    let mut p = defaults::new_presentation(None);
    let id = ShapeId(p.alloc_id().expect("id"));
    let omml = format!("<m:oMathPara {NS_M}><m:oMath><m:r><m:t>x=1</m:t></m:r></m:oMath></m:oMathPara>");
    let eq = Shape {
        id,
        name: "Equation".into(),
        xfrm: Some(Xfrm::new(10.0, 10.0, 200.0, 40.0)),
        text: Some(TextBody {
            paragraphs: vec![Paragraph {
                runs: vec![Run { text: "x=1".into(), props: RunProps::default(), kind: RunKind::Math { omml } }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    if let Some(s) = p.slides.first_mut() {
        std::sync::Arc::make_mut(s).shapes = vec![eq];
    }
    let mut es = entries(&lamina_pptx::export(&p).expect("export"));
    let slide = es.iter_mut().find(|(n, _)| n == "ppt/slides/slide1.xml").expect("slide1");
    let xml = String::from_utf8(slide.1.clone()).expect("utf8");
    assert!(xml.contains(host), "{xml}");
    let xml = xml.replacen(&format!(" {NS_M}"), "", 1).replacen(host, &format!("{host}{NS_M} "), 1);
    assert_eq!(xml.matches(NS_M).count(), 1);
    slide.1 = xml.into_bytes();

    let q = lamina_pptx::import(&rezip(&es)).expect("import");
    let shape = q.slides[0].shapes.iter().find(|s| s.name == "Equation").expect("shape");
    let run = shape.text.as_ref().and_then(|t| t.paragraphs.first()).and_then(|p| p.runs.first()).expect("run");
    match &run.kind {
        RunKind::Math { omml } => omml.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn math_namespace_declared_on_the_slide_root_is_kept() {
    let omml = moved_to("<p:sld ");
    assert!(omml.contains(NS_M), "{omml}");
}

#[test]
fn math_namespace_declared_on_an_enclosing_wrapper_is_kept() {
    let omml = moved_to("<mc:Choice ");
    assert!(omml.contains(NS_M), "{omml}");
}

fn math_run(omml: String) -> Run {
    Run { text: "x=1".into(), props: RunProps::default(), kind: RunKind::Math { omml } }
}

/// An equation in a table cell used to be saved as its plain text: the cell's writer never
/// wrote OMML. The frame now goes out twice, as PowerPoint writes it.
#[test]
fn an_equation_in_a_table_cell_survives_a_round_trip() {
    use lamina_model::ShapeKind;
    use lamina_model::table::Table;
    let mut p = defaults::new_presentation(None);
    let id = ShapeId(p.alloc_id().expect("id"));
    let omml = format!("<m:oMath {NS_M}><m:r><m:t>x=1</m:t></m:r></m:oMath>");
    let mut table = Table::new(1, 1, 200.0, 40.0);
    table.rows[0].cells[0].text.paragraphs = vec![Paragraph { runs: vec![math_run(omml.clone())], ..Default::default() }];
    let shape =
        Shape { id, name: "Table".into(), xfrm: Some(Xfrm::new(10.0, 10.0, 200.0, 40.0)), kind: ShapeKind::Table(table), ..Default::default() };
    if let Some(s) = p.slides.first_mut() {
        std::sync::Arc::make_mut(s).shapes = vec![shape];
    }
    let q = lamina_pptx::import(&lamina_pptx::export(&p).expect("export")).expect("import");
    let tables: Vec<_> = q.slides[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Table(_))).collect();
    assert_eq!(tables.len(), 1, "the fallback copy of the frame is not a second table");
    let ShapeKind::Table(t) = &tables[0].kind else { panic!("table") };
    let run = &t.rows[0].cells[0].text.paragraphs[0].runs[0];
    assert!(matches!(&run.kind, RunKind::Math { omml } if omml.contains("<m:t>x=1</m:t>")), "{run:?}");
}

/// PowerPoint keeps an equation's size and colour on the `a:rPr` inside its runs; an equation
/// read without them was drawn at the default size in black.
#[test]
fn an_equation_takes_its_size_and_colour_from_its_runs() {
    let mut p = defaults::new_presentation(None);
    let id = ShapeId(p.alloc_id().expect("id"));
    let omml = format!(
        r#"<m:oMath {NS_M}><m:r><a:rPr sz="1600" i="1"><a:solidFill><a:srgbClr val="42606B"/></a:solidFill><a:latin typeface="Cambria Math"/></a:rPr><m:t>x=1</m:t></m:r></m:oMath>"#
    );
    let eq = Shape {
        id,
        name: "Equation".into(),
        xfrm: Some(Xfrm::new(10.0, 10.0, 200.0, 40.0)),
        text: Some(TextBody { paragraphs: vec![Paragraph { runs: vec![math_run(omml)], ..Default::default() }], ..Default::default() }),
        ..Default::default()
    };
    if let Some(s) = p.slides.first_mut() {
        std::sync::Arc::make_mut(s).shapes = vec![eq];
    }
    let q = lamina_pptx::import(&lamina_pptx::export(&p).expect("export")).expect("import");
    let shape = q.slides[0].shapes.iter().find(|s| s.name == "Equation").expect("shape");
    let run = &shape.text.as_ref().expect("text").paragraphs[0].runs[0];
    assert_eq!(run.props.size, Some(16.0));
    assert!(run.props.fill.is_some(), "{:?}", run.props);
    assert_eq!(run.props.font, None, "the math typeface is the layout's choice");
    assert_eq!(run.props.italic, None);
}
