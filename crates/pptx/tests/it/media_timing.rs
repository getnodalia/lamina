//! Media settings PowerPoint keeps in the timing tree, spliced into an exported deck and read back.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use lamina_geom::Xfrm;
use lamina_model::anim::{AnimClass, AnimStart, Animation};
use lamina_model::{MediaClip, ShapeId, ShapeKind, defaults};

fn node(tag: &str, attrs: &str, spid: u32, media: &str, ctn: &str) -> String {
    format!(
        r#"<p:par><p:cTn id="2" fill="hold"><p:childTnLst><p:{tag}{attrs}><p:cMediaNode{media}><p:cTn id="3"{ctn}/><p:tgtEl><p:spTgt spid="{spid}"/></p:tgtEl></p:cMediaNode></p:{tag}></p:childTnLst></p:cTn></p:par>"#
    )
}

fn clips(nodes: impl Fn(u32, u32) -> String) -> Vec<MediaClip> {
    let mut p = defaults::new_presentation(None);
    let video = p.add_media("clip.mp4", "video/mp4", b"video".to_vec()).expect("media");
    let audio = p.add_media("clip.m4a", "audio/mp4", b"audio".to_vec()).expect("media");
    let mut ids = vec![];
    for (media, is_video) in [(video, true), (audio, false)] {
        let id = ShapeId(p.alloc_id().expect("id"));
        ids.push(id.0);
        let s = lamina_model::Shape {
            id,
            name: "Clip".into(),
            xfrm: Some(Xfrm::new(40.0, 40.0, 200.0, 100.0)),
            kind: ShapeKind::Media(MediaClip { media, video: is_video, volume: 1.0, ..Default::default() }),
            ..Default::default()
        };
        Arc::make_mut(&mut p.slides[0]).shapes.push(s);
    }
    let timing = format!(
        r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst>{}</p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#,
        nodes(ids[0], ids[1])
    );
    let bytes = lamina_pptx::export(&p).expect("export");
    let mut z = zip::ZipArchive::new(Cursor::new(&bytes)).expect("zip");
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).expect("entry");
        let mut d = vec![];
        f.read_to_end(&mut d).expect("read");
        if f.name().expect("valid zip entry name") == "ppt/slides/slide1.xml" {
            let mut s = String::from_utf8(d).expect("utf8");
            // The export writes its own media nodes; the test splices a hand-written tree instead.
            if let (Some(a), Some(b)) = (s.find("<p:timing"), s.find("</p:timing>")) {
                s.replace_range(a..b + "</p:timing>".len(), "");
            }
            let end = s.rfind("</p:sld>").expect("end");
            d = format!("{}{timing}{}", &s[..end], &s[end..]).into_bytes();
        }
        out.start_file(f.name().expect("valid zip entry name"), zip::write::SimpleFileOptions::default()).expect("start");
        out.write_all(&d).expect("write");
    }
    let q = lamina_pptx::import(&out.finish().expect("finish").into_inner()).expect("import");
    q.slides[0]
        .shapes
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::Media(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn video_settings_are_read_from_the_timing_tree() {
    let c = clips(|v, _| node("video", r#" fullScrn="1""#, v, r#" vol="80000" showWhenStopped="0""#, r#" repeatCount="indefinite""#));
    assert_eq!((c[0].volume, c[0].hide_while_not_playing, c[0].loop_play, c[0].full_screen), (0.8, true, true, true));
    // The sound next to it has no node: defaults stay.
    assert_eq!((c[1].volume, c[1].hide_while_not_playing, c[1].loop_play, c[1].full_screen), (1.0, false, false, false));
}

#[test]
fn muted_audio_has_no_volume_and_other_clips_keep_theirs() {
    let c = clips(|_, a| node("audio", "", a, r#" vol="50000" mute="1""#, ""));
    assert_eq!(c[0].volume, 1.0);
    assert_eq!((c[1].volume, c[1].loop_play, c[1].full_screen), (0.0, false, false));
}

#[test]
fn playback_options_survive_an_export_and_import_without_animations() {
    let mut p = defaults::new_presentation(None);
    let video = p.add_media("clip.mp4", "video/mp4", b"video".to_vec()).expect("media");
    let audio = p.add_media("clip.m4a", "audio/mp4", b"audio".to_vec()).expect("media");
    let mut names = vec![];
    for (media, is_video, volume, looped) in [(video, true, 0.6, true), (audio, false, 1.0, false)] {
        let id = ShapeId(p.alloc_id().expect("id"));
        names.push(id);
        let s = lamina_model::Shape {
            id,
            name: "Clip".into(),
            xfrm: Some(Xfrm::new(40.0, 40.0, 200.0, 100.0)),
            kind: ShapeKind::Media(MediaClip {
                media,
                video: is_video,
                volume,
                loop_play: looped,
                hide_while_not_playing: is_video,
                full_screen: is_video,
                ..Default::default()
            }),
            ..Default::default()
        };
        Arc::make_mut(&mut p.slides[0]).shapes.push(s);
    }
    let q = lamina_pptx::import(&lamina_pptx::export(&p).expect("export")).expect("import");
    let c: Vec<&MediaClip> = q.slides[0]
        .shapes
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::Media(m) => Some(m),
            _ => None,
        })
        .collect();
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].volume, c[0].loop_play, c[0].hide_while_not_playing, c[0].full_screen), (0.6, true, true, true));
    assert_eq!((c[1].volume, c[1].loop_play, c[1].hide_while_not_playing, c[1].full_screen), (1.0, false, false, false));
}

/// A one-slide deck with one clip per `clips` entry (a sound for each), and the clips' shape ids.
fn deck(clips: Vec<MediaClip>) -> (lamina_model::Presentation, Vec<ShapeId>) {
    let mut p = defaults::new_presentation(None);
    let mut ids = vec![];
    for clip in clips {
        let media = p.add_media("clip.m4a", "audio/mp4", b"audio".to_vec()).expect("media");
        let id = ShapeId(p.alloc_id().expect("id"));
        ids.push(id);
        Arc::make_mut(&mut p.slides[0]).shapes.push(lamina_model::Shape {
            id,
            name: "Clip".into(),
            xfrm: Some(Xfrm::new(40.0, 40.0, 200.0, 100.0)),
            kind: ShapeKind::Media(MediaClip { media, ..clip }),
            ..Default::default()
        });
    }
    (p, ids)
}

/// Save and open, twice: what the second save writes must still be what the first one did.
fn twice(p: &lamina_model::Presentation) -> lamina_model::Presentation {
    let once = lamina_pptx::import(&lamina_pptx::export(p).expect("export")).expect("import");
    lamina_pptx::import(&lamina_pptx::export(&once).expect("export")).expect("import")
}

fn options(p: &lamina_model::Presentation) -> Vec<(bool, bool, bool)> {
    p.slides[0]
        .shapes
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::Media(m) => Some((m.autoplay, m.play_across_slides, m.rewind)),
            _ => None,
        })
        .collect()
}

fn effects(p: &lamina_model::Presentation) -> Vec<(&str, AnimStart)> {
    p.slides[0].animations.iter().map(|a| (a.effect.as_str(), a.start)).collect()
}

fn anim(shape: ShapeId, class: AnimClass, effect: &str, start: AnimStart) -> Animation {
    Animation { shape, class, effect: effect.into(), start, duration_ms: if class == AnimClass::Media { 0 } else { 500 }, ..Default::default() }
}

#[test]
fn each_start_across_and_rewind_option_survives_on_its_own() {
    let on = MediaClip { volume: 1.0, ..Default::default() };
    let (p, _) = deck(vec![
        MediaClip { autoplay: true, ..on.clone() },
        MediaClip { play_across_slides: true, ..on.clone() },
        MediaClip { rewind: true, ..on.clone() },
        on,
    ]);
    let q = twice(&p);
    assert_eq!(options(&q), [(true, false, false), (false, true, false), (false, false, true), (false, false, false)]);
    assert_eq!(effects(&q), [], "starting automatically is the clip's option, not an effect in the Animation Pane");
}

#[test]
fn a_clip_at_volume_zero_keeps_starting_automatically() {
    let (p, _) = deck(vec![MediaClip { volume: 0.0, autoplay: true, ..Default::default() }]);
    assert_eq!(options(&twice(&p)), [(true, false, false)]);
}

#[test]
fn clips_that_start_automatically_leave_the_slides_effects_as_they_were() {
    for start in [AnimStart::OnClick, AnimStart::WithPrevious, AnimStart::AfterPrevious] {
        let on = MediaClip { volume: 1.0, autoplay: true, ..Default::default() };
        let (mut p, ids) = deck(vec![on.clone(), on]);
        Arc::make_mut(&mut p.slides[0]).animations =
            vec![anim(ids[1], AnimClass::Entrance, "fade", start), anim(ids[0], AnimClass::Media, "pause", AnimStart::OnClick)];
        let q = twice(&p);
        assert_eq!(options(&q), [(true, false, false); 2]);
        assert_eq!(effects(&q), [("fade", start), ("pause", AnimStart::OnClick)]);
    }
}

#[test]
fn a_play_effect_that_waits_its_turn_stays_in_the_animation_pane() {
    let cases = [
        // On a click.
        (vec![AnimStart::OnClick], 0),
        // At the start of the slide, but late.
        (vec![AnimStart::AfterPrevious], 2000),
    ];
    for (starts, delay_ms) in cases {
        let (mut p, ids) = deck(vec![MediaClip { volume: 1.0, ..Default::default() }]);
        Arc::make_mut(&mut p.slides[0]).animations =
            starts.iter().map(|s| Animation { delay_ms, ..anim(ids[0], AnimClass::Media, "play", *s) }).collect();
        let q = twice(&p);
        assert_eq!(options(&q), [(false, false, false)]);
        assert_eq!(effects(&q), [("play", starts[0])]);
        assert_eq!(q.slides[0].animations[0].delay_ms, delay_ms);
    }
    // After another effect of the slide.
    let (mut p, ids) = deck(vec![MediaClip { volume: 1.0, ..Default::default() }]);
    Arc::make_mut(&mut p.slides[0]).animations =
        vec![anim(ids[0], AnimClass::Entrance, "fade", AnimStart::AfterPrevious), anim(ids[0], AnimClass::Media, "play", AnimStart::AfterPrevious)];
    let q = twice(&p);
    assert_eq!(options(&q), [(false, false, false)]);
    assert_eq!(effects(&q), [("fade", AnimStart::AfterPrevious), ("play", AnimStart::AfterPrevious)]);
}
