use super::*;
use bevy::asset::Assets;
use bevy::text::{
    ComputedTextBlock, Font, FontCx, Justify, LayoutCx, LetterSpacing, LineBreak, LineHeight,
    TextBounds, TextFont, TextPipeline, TextPlugin,
};
use parley::fontique::{Collection, CollectionOptions, FallbackKey, Language, Script};
use parley::{FontFamily, Layout, PositionedLayoutItem, StyleProperty};

use crate::presentation::fallback_fonts::{
    NOTO_SANS_ARABIC, NOTO_SANS_CJK_JP, NOTO_SANS_CJK_KR, NOTO_SANS_CJK_SC, NOTO_SANS_CJK_TC,
    NOTO_SANS_DEVANAGARI, NOTO_SANS_REGULAR, NOTO_SANS_THAI,
};
use crate::presentation::style::{
    embed_text_faces, TextFaces, FIRAMONO_MEDIUM, FIRAMONO_REGULAR, IBMPLEXSANS_BOLD,
    IBMPLEXSANS_REGULAR, IBMPLEXSANS_SEMIBOLD,
};

struct TextApp {
    app: App,
    faces: TextFaces,
    _dir: tempfile::TempDir,
}

fn system_free_text_app(with_fallbacks: bool) -> TextApp {
    let dir = tempfile::tempdir().unwrap();
    let asset_root = dir.path().join("no-such-assets");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: asset_root.to_string_lossy().into_owned(),
            ..default()
        })
        .add_plugins(TextPlugin);
    {
        let mut font_cx = app.world_mut().resource_mut::<FontCx>();
        font_cx.context.collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
    }
    let faces = if with_fallbacks {
        embed_text_faces(&mut app);
        app.world().resource::<TextFaces>().clone()
    } else {
        let faces = {
            let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
            TextFaces::embed(&mut fonts)
        };
        app.insert_resource(faces.clone());
        faces
    };
    app.update();
    TextApp {
        app,
        faces,
        _dir: dir,
    }
}

fn face_name(bytes: &[u8]) -> &'static str {
    if bytes == IBMPLEXSANS_REGULAR {
        "IBM Plex Sans Regular"
    } else if bytes == IBMPLEXSANS_SEMIBOLD {
        "IBM Plex Sans SemiBold"
    } else if bytes == IBMPLEXSANS_BOLD {
        "IBM Plex Sans Bold"
    } else if bytes == FIRAMONO_REGULAR {
        "Fira Mono Regular"
    } else if bytes == FIRAMONO_MEDIUM {
        "Fira Mono Medium"
    } else if bytes == NOTO_SANS_REGULAR {
        "Noto Sans"
    } else if bytes == NOTO_SANS_CJK_JP {
        "Noto Sans JP"
    } else if bytes == NOTO_SANS_CJK_SC {
        "Noto Sans SC"
    } else if bytes == NOTO_SANS_CJK_TC {
        "Noto Sans TC"
    } else if bytes == NOTO_SANS_CJK_KR {
        "Noto Sans KR"
    } else if bytes == NOTO_SANS_THAI {
        "Noto Sans Thai"
    } else if bytes == NOTO_SANS_DEVANAGARI {
        "Noto Sans Devanagari"
    } else if bytes == NOTO_SANS_ARABIC {
        "Noto Sans Arabic"
    } else {
        "unknown face"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GlyphSnapshot {
    id: u32,
    x: u32,
    y: u32,
    advance: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunSnapshot {
    face: &'static str,
    glyphs: Vec<GlyphSnapshot>,
}

fn snapshot_run(
    font: &parley::FontData,
    glyphs: impl Iterator<Item = parley::Glyph>,
) -> RunSnapshot {
    RunSnapshot {
        face: face_name(font.data.as_ref()),
        glyphs: glyphs
            .map(|glyph| GlyphSnapshot {
                id: glyph.id,
                x: glyph.x.to_bits(),
                y: glyph.y.to_bits(),
                advance: glyph.advance.to_bits(),
            })
            .collect(),
    }
}

fn shape_runs(fixture: &mut TextApp, font: &TextFont, text: &str) -> Vec<RunSnapshot> {
    let mut pipeline = TextPipeline::default();
    let mut computed = ComputedTextBlock::default();
    let entity = fixture.app.world_mut().spawn_empty().id();
    let mut font_cx = fixture
        .app
        .world_mut()
        .remove_resource::<FontCx>()
        .expect("TextPlugin registers FontCx");
    let mut layout_cx = fixture
        .app
        .world_mut()
        .remove_resource::<LayoutCx>()
        .expect("TextPlugin registers LayoutCx");
    let runs = {
        let fonts = fixture.app.world().resource::<Assets<Font>>();
        pipeline
            .update_buffer(
                fonts,
                std::iter::once((
                    entity,
                    0,
                    text,
                    font,
                    Color::WHITE,
                    LineHeight::default(),
                    LetterSpacing::default(),
                )),
                LineBreak::NoWrap,
                Justify::Left,
                TextBounds::default(),
                1.0,
                &mut computed,
                &mut font_cx,
                &mut layout_cx,
                Vec2::new(1280.0, 720.0),
                16.0,
            )
            .expect("the text shapes");
        computed
            .buffer()
            .lines()
            .flat_map(|line| line.items())
            .filter_map(|item| match item {
                PositionedLayoutItem::GlyphRun(run) => {
                    Some(snapshot_run(run.run().font(), run.glyphs()))
                }
                PositionedLayoutItem::InlineBox(_) => None,
            })
            .collect()
    };
    fixture.app.world_mut().insert_resource(font_cx);
    fixture.app.world_mut().insert_resource(layout_cx);
    runs
}

fn shape_runs_with_locale(fixture: &mut TextApp, text: &str, locale: &str) -> Vec<RunSnapshot> {
    let mut font_cx = fixture
        .app
        .world_mut()
        .remove_resource::<FontCx>()
        .expect("TextPlugin registers FontCx");
    let mut layout_cx = fixture
        .app
        .world_mut()
        .remove_resource::<LayoutCx>()
        .expect("TextPlugin registers LayoutCx");
    let mut layout = Layout::<bevy::text::TextBrush>::new();
    let mut builder = layout_cx.0.ranged_builder(&mut font_cx, text, 1.0, true);
    builder.push_default(StyleProperty::FontFamily(FontFamily::named(
        "IBM Plex Sans",
    )));
    builder.push_default(StyleProperty::FontSize(24.0));
    builder.push_default(StyleProperty::Locale(Some(
        Language::parse(locale).expect("a valid locale"),
    )));
    builder.build_into(&mut layout, text);
    layout.break_all_lines(None);
    let runs = layout
        .lines()
        .flat_map(|line| line.items())
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(run) => {
                Some(snapshot_run(run.run().font(), run.glyphs()))
            }
            PositionedLayoutItem::InlineBox(_) => None,
        })
        .collect();
    fixture.app.world_mut().insert_resource(font_cx);
    fixture.app.world_mut().insert_resource(layout_cx);
    runs
}

fn assert_rendered(runs: &[RunSnapshot], expected_face: &str, text: &str) {
    assert!(!runs.is_empty(), "{text} drew no run");
    for run in runs {
        assert_eq!(run.face, expected_face, "{text}");
        assert!(!run.glyphs.is_empty(), "{text} drew no glyph");
        assert!(
            run.glyphs.iter().all(|glyph| glyph.id != 0),
            "{text} drew a missing-glyph box: {:?}",
            run.glyphs
        );
    }
}

#[test]
fn embedded_noto_fallbacks_render_each_supported_script_without_os_fonts() {
    let mut fixture = system_free_text_app(true);
    let sans = fixture.faces.sans(24.0);
    for (text, face) in [
        ("Tiếng Việt", "IBM Plex Sans Regular"),
        ("ƀƁ", "Noto Sans"),
        ("Ͱͱ", "Noto Sans"),
        ("Ѡѡ", "Noto Sans"),
        ("こんにちは世界", "Noto Sans JP"),
        ("专业", "Noto Sans SC"),
        ("안녕하세요세계", "Noto Sans KR"),
        ("สวัสดีครับ", "Noto Sans Thai"),
        ("नमस्ते", "Noto Sans Devanagari"),
        ("مرحبا", "Noto Sans Arabic"),
    ] {
        let runs = shape_runs(&mut fixture, &sans, text);
        assert_rendered(&runs, face, text);
    }
}

#[test]
fn traditional_chinese_uses_its_own_face_when_the_locale_asks_for_it() {
    let mut fixture = system_free_text_app(true);
    let runs = shape_runs_with_locale(&mut fixture, "歡迎光臨", "zh-TW");
    assert_rendered(&runs, "Noto Sans TC", "traditional Chinese");
    let runs = shape_runs_with_locale(&mut fixture, "专业", "zh-Hans");
    assert_rendered(&runs, "Noto Sans SC", "simplified Chinese");
    let runs = shape_runs_with_locale(&mut fixture, "こんにちは", "ja");
    assert_rendered(&runs, "Noto Sans JP", "Japanese");
    let runs = shape_runs_with_locale(&mut fixture, "안녕하세요", "ko");
    assert_rendered(&runs, "Noto Sans KR", "Korean");
}

#[test]
fn bundled_primary_faces_keep_precedence_and_latin_renders_are_unchanged() {
    let mut without_noto = system_free_text_app(false);
    let mut with_noto = system_free_text_app(true);
    for (sans_text, mono_text) in [
        ("Continue · New Game — 100% ←↑↓", "► Settings · F1 Help — …"),
        (
            "Tiếng Việt — Γειά σου Κόσμε Привет мир",
            "sk-nano-…a1b2 · 1280×720",
        ),
    ] {
        let without_font = without_noto.faces.sans(24.0);
        let with_font = with_noto.faces.sans(24.0);
        let before = shape_runs(&mut without_noto, &without_font, sans_text);
        let after = shape_runs(&mut with_noto, &with_font, sans_text);
        assert_rendered(&after, "IBM Plex Sans Regular", sans_text);
        assert_eq!(before, after, "sans Latin render changed: {sans_text}");

        let without_font = without_noto.faces.mono(24.0);
        let with_font = with_noto.faces.mono(24.0);
        let before = shape_runs(&mut without_noto, &without_font, mono_text);
        let after = shape_runs(&mut with_noto, &with_font, mono_text);
        assert_rendered(&after, "Fira Mono Medium", mono_text);
        assert_eq!(before, after, "mono Latin render changed: {mono_text}");
    }
}

fn assert_registered_fallbacks(app: &mut App) {
    let mut font_cx = app
        .world_mut()
        .get_resource_mut::<FontCx>()
        .expect("FontCx");
    let collection = &mut font_cx.context.collection;
    let ids: Vec<_> = [
        "Noto Sans",
        "Noto Sans JP",
        "Noto Sans SC",
        "Noto Sans TC",
        "Noto Sans KR",
        "Noto Sans Thai",
        "Noto Sans Devanagari",
        "Noto Sans Arabic",
    ]
    .into_iter()
    .map(|name| {
        collection
            .family_id(name)
            .unwrap_or_else(|| panic!("{name} is registered"))
    })
    .collect();
    let expected: [(&str, Option<&str>, &[usize]); 16] = [
        ("Latn", None, &[0]),
        ("Grek", None, &[0]),
        ("Cyrl", None, &[0]),
        ("Zyyy", None, &[0]),
        ("Thai", None, &[5]),
        ("Deva", None, &[6]),
        ("Arab", None, &[7]),
        ("Hani", None, &[1, 2, 3, 4]),
        ("Hira", None, &[1]),
        ("Kana", None, &[1]),
        ("Hang", None, &[4]),
        ("Hani", Some("ja"), &[1]),
        ("Hani", Some("ko"), &[4]),
        ("Hani", Some("zh-TW"), &[3]),
        ("Hani", Some("zh-HK"), &[3]),
        ("Hani", Some("zh-MO"), &[3]),
    ];
    for (script, locale, families) in expected {
        let script = Script::parse(script).expect("valid script");
        let locale = locale.map(|tag| Language::parse(tag).expect("valid locale"));
        let actual: Vec<_> = collection
            .fallback_families(FallbackKey::new(script, locale.as_ref()))
            .collect();
        let wanted: Vec<_> = families.iter().map(|index| ids[*index]).collect();
        assert_eq!(actual, wanted, "{script:?} {locale:?}");
    }
}

#[test]
fn the_player_compositions_register_the_noto_fallbacks() {
    let mut schedule =
        crate::composition::schedule_app(RuntimeConfig::new(PathBuf::from("unused-pack"), None));
    assert_registered_fallbacks(&mut schedule);

    let mut keiko = crate::composition::keiko_app(
        RuntimeConfig::new(PathBuf::from("unused-pack"), None),
        crate::failure::SessionLogResult::NotAttempted,
        crate::credentials::ClipboardPort::Memory(None),
        crate::KeyCheckChannel::default(),
        crate::DecisionFactory { builder: None },
        Arc::new(std::sync::RwLock::new(
            crate::keiko::assets::AssetFaults::default(),
        )),
    );
    assert_registered_fallbacks(&mut keiko);
}

#[test]
fn embedded_font_faces_wrap_the_static_slices_zero_copy() {
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: false,
    });
    crate::presentation::fallback_fonts::register_in(&mut collection);
    for (name, bytes) in [
        ("Noto Sans", NOTO_SANS_REGULAR),
        ("Noto Sans JP", NOTO_SANS_CJK_JP),
        ("Noto Sans SC", NOTO_SANS_CJK_SC),
        ("Noto Sans TC", NOTO_SANS_CJK_TC),
        ("Noto Sans KR", NOTO_SANS_CJK_KR),
        ("Noto Sans Thai", NOTO_SANS_THAI),
        ("Noto Sans Devanagari", NOTO_SANS_DEVANAGARI),
        ("Noto Sans Arabic", NOTO_SANS_ARABIC),
    ] {
        let family = collection
            .family_by_name(name)
            .unwrap_or_else(|| panic!("{name} is registered"));
        let face = family.fonts().first().expect("the family holds a face");
        let blob = face.load(None).expect("the embedded face loads");
        assert_eq!(
            blob.data().as_ptr(),
            bytes.as_ptr(),
            "{name} copies the embedded slice onto the heap"
        );
    }

    let mut fonts = Assets::<Font>::default();
    let faces = TextFaces::embed(&mut fonts);
    for (name, handle, bytes) in [
        (
            "IBM Plex Sans Regular",
            &faces.sans_regular,
            IBMPLEXSANS_REGULAR,
        ),
        (
            "IBM Plex Sans SemiBold",
            &faces.sans_semibold,
            IBMPLEXSANS_SEMIBOLD,
        ),
        ("IBM Plex Sans Bold", &faces.sans_bold, IBMPLEXSANS_BOLD),
        ("Fira Mono Regular", &faces.mono_regular, FIRAMONO_REGULAR),
        ("Fira Mono Medium", &faces.mono_medium, FIRAMONO_MEDIUM),
    ] {
        let font = fonts.get(handle).expect("the embedded face is an asset");
        assert_eq!(
            font.data.data().as_ptr(),
            bytes.as_ptr(),
            "{name} copies the embedded slice onto the heap"
        );
    }
}

/// The showcase pack's Japanese translation shapes with the embedded Noto CJK
/// fallback face in a system-font-free collection, so `--preview --lang ja`
/// renders its CJK lines through the embedded face rather than OS fonts.
#[test]
fn the_showcase_pack_translation_shapes_with_the_embedded_noto_faces() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/language-pack-showcase");
    let loaded = unmei_engine::load_pack(&root).expect("the showcase pack loads");
    let ja = loaded
        .lang
        .language("ja")
        .expect("the complete Japanese pack");
    let line = ja
        .say("arrival", "Narrator", "Rain drums on the station roof.")
        .expect("the translated say-line");
    assert_eq!(line, "雨が駅の屋根を打っている。");
    let speaker = ja.speakers.get("ace").expect("the translated speaker");
    assert_eq!(speaker, "エース");
    let name = ja.pack_name.as_deref().expect("the translated pack name");
    assert_eq!(name, "雨の門");

    let mut fixture = system_free_text_app(true);
    let sans = fixture.faces.sans(24.0);
    for text in [line, speaker, name] {
        let runs = shape_runs(&mut fixture, &sans, text);
        assert_rendered(&runs, "Noto Sans JP", text);
    }
}
