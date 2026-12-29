//! The embedded Noto fallback faces and their per-script registration in the
//! player's Parley/Fontique collection (`docs/language-pack-spec.md` §7).

use std::sync::Arc;

use bevy::prelude::*;
use bevy::text::FontCx;
use parley::fontique::{Blob, Collection, FallbackKey, FamilyId, Language, Script};

pub(crate) static NOTO_SANS_REGULAR: &[u8] =
    include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");
pub(crate) static NOTO_SANS_CJK_JP: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansJP-Regular.otf");
pub(crate) static NOTO_SANS_CJK_SC: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf");
pub(crate) static NOTO_SANS_CJK_TC: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansTC-Regular.otf");
pub(crate) static NOTO_SANS_CJK_KR: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansKR-Regular.otf");
pub(crate) static NOTO_SANS_THAI: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansThai-Regular.ttf");
pub(crate) static NOTO_SANS_DEVANAGARI: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansDevanagari-Regular.ttf");
pub(crate) static NOTO_SANS_ARABIC: &[u8] =
    include_bytes!("../../assets/fonts/NotoSansArabic-Regular.ttf");

/// Register the embedded Noto faces into [`FontCx`]'s collection as
/// per-script fallbacks, keeping every bundled and plugin-shipped face primary.
pub(crate) fn register(app: &mut App) {
    let mut font_cx = app.world_mut().resource_mut::<FontCx>();
    register_in(&mut font_cx.context.collection);
}

pub(crate) fn register_in(collection: &mut Collection) {
    let sans = register_family(collection, NOTO_SANS_REGULAR);
    let cjk_jp = register_family(collection, NOTO_SANS_CJK_JP);
    let cjk_sc = register_family(collection, NOTO_SANS_CJK_SC);
    let cjk_tc = register_family(collection, NOTO_SANS_CJK_TC);
    let cjk_kr = register_family(collection, NOTO_SANS_CJK_KR);
    let thai = register_family(collection, NOTO_SANS_THAI);
    let devanagari = register_family(collection, NOTO_SANS_DEVANAGARI);
    let arabic = register_family(collection, NOTO_SANS_ARABIC);

    for tag in ["Latn", "Grek", "Cyrl", "Zyyy"] {
        set_default(collection, parse_script(tag), &[sans]);
    }
    set_default(collection, parse_script("Thai"), &[thai]);
    set_default(collection, parse_script("Deva"), &[devanagari]);
    set_default(collection, parse_script("Arab"), &[arabic]);
    set_default(
        collection,
        parse_script("Hani"),
        &[cjk_jp, cjk_sc, cjk_tc, cjk_kr],
    );
    for tag in ["Hira", "Kana"] {
        set_default(collection, parse_script(tag), &[cjk_jp]);
    }
    set_default(collection, parse_script("Hang"), &[cjk_kr]);

    for (locale, family) in [
        ("ja", cjk_jp),
        ("ko", cjk_kr),
        ("zh-TW", cjk_tc),
        ("zh-HK", cjk_tc),
        ("zh-MO", cjk_tc),
    ] {
        set_locale(collection, parse_script("Hani"), locale, &[family]);
    }
}

pub(super) fn static_blob(bytes: &'static [u8]) -> Blob<u8> {
    Blob::new(Arc::new(bytes))
}

fn register_family(collection: &mut Collection, bytes: &'static [u8]) -> FamilyId {
    collection
        .register_fonts(static_blob(bytes), None)
        .into_iter()
        .next()
        .map(|(family, _)| family)
        .expect("an embedded Noto face registers a font family")
}

fn parse_script(tag: &str) -> Script {
    Script::parse(tag).expect("a valid ISO 15924 script tag")
}

fn set_default(collection: &mut Collection, script: Script, families: &[FamilyId]) {
    let applied =
        collection.set_fallbacks(FallbackKey::new(script, None), families.iter().copied());
    debug_assert!(applied, "the {script} fallback is tracked");
}

fn set_locale(collection: &mut Collection, script: Script, locale: &str, families: &[FamilyId]) {
    let language = Language::parse(locale).expect("a valid language tag");
    let applied = collection.set_fallbacks(
        FallbackKey::new(script, Some(&language)),
        families.iter().copied(),
    );
    debug_assert!(applied, "the {script} {locale} fallback is tracked");
}
