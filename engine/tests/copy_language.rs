use std::collections::{BTreeMap, BTreeSet};

use unmei_engine::copy;
use unmei_engine::lang::{Completeness, LanguagePack, LanguageTag};

#[test]
fn builtin_lookup_matches_bcp47_prefixes() {
    for (requested, selected) in [
        ("en-US", "en-US"),
        ("en", "en-US"),
        ("ja", "ja"),
        ("ja-JP", "ja"),
        ("ja-Jpan", "ja"),
        ("zh-Hans", "zh-Hans"),
        ("zh-Hans-CN", "zh-Hans"),
        ("zh-Hant", "en-US"),
        ("zh-CN", "en-US"),
        ("es", "es"),
        ("es-MX", "es"),
        ("es-Latn-MX", "es"),
        ("en-GB", "en-US"),
        ("fr", "en-US"),
        ("fr-CA", "en-US"),
        ("tl", "en-US"),
        ("tl-PH", "en-US"),
    ] {
        assert_eq!(copy::builtin_tag(requested), selected, "{requested}");
    }
}

#[test]
fn the_en_us_table_is_the_copy_table_baseline() {
    for key in copy::KEYS {
        assert_eq!(
            copy::builtin_text("en-US", key.id),
            Some(key.text),
            "{}",
            key.id
        );
    }
}

#[test]
fn an_unknown_copy_key_has_no_builtin_text() {
    assert_eq!(copy::builtin_text("en-US", "play.no-such-key"), None);
    assert_eq!(copy::builtin_text("ja", "play.no-such-key"), None);
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, tail)) = after.split_once('}') else {
            panic!("{text:?} has a `{{` no `}}` closes");
        };
        found.insert(name.to_string());
        rest = tail;
    }
    found
}

#[test]
fn every_builtin_table_covers_every_key_with_exact_placeholders() {
    assert_eq!(copy::BUILTIN_TAGS, ["en-US", "ja", "zh-Hans", "es"]);
    for tag in copy::BUILTIN_TAGS {
        for key in copy::KEYS {
            let text = copy::builtin_text(tag, key.id)
                .unwrap_or_else(|| panic!("{tag} has no text for {}", key.id));
            assert!(!text.is_empty(), "{tag} {} is empty", key.id);
            let expected: BTreeSet<String> = key
                .placeholders
                .iter()
                .map(|placeholder| (*placeholder).to_string())
                .collect();
            assert_eq!(
                placeholders(text),
                expected,
                "{tag} {} placeholders",
                key.id
            );
        }
    }
}

#[test]
fn each_shipped_language_has_its_own_builtin_text() {
    for (tag, id, text) in [
        ("en-US", "title.row.continue", "Continue"),
        ("ja", "title.row.continue", "続ける"),
        ("zh-Hans", "title.row.continue", "继续"),
        ("es", "title.row.continue", "Continuar"),
        ("ja", "settings.control.language", "言語"),
        ("zh-Hans", "settings.control.language", "语言"),
        ("es", "settings.control.language", "Idioma"),
        (
            "ja",
            "settings.language.partial",
            "{name} · 一部 ({percent}%)",
        ),
        (
            "zh-Hans",
            "settings.language.partial",
            "{name} · 部分翻译 ({percent}%)",
        ),
        (
            "es",
            "settings.language.partial",
            "{name} · Parcial ({percent}%)",
        ),
    ] {
        assert_eq!(copy::builtin_text(tag, id), Some(text), "{tag} {id}");
    }
}

fn language(tag: &str, copy_entries: &[(&str, &str)]) -> LanguagePack {
    LanguagePack {
        tag: LanguageTag::parse(tag).expect("a valid tag"),
        name: tag.to_string(),
        pack_name: None,
        tagline: None,
        speakers: BTreeMap::new(),
        values: BTreeMap::new(),
        copy: overrides(copy_entries),
        scenes: BTreeMap::new(),
        completeness: Completeness::new(0, 0),
    }
}

fn overrides(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(id, text)| ((*id).to_string(), (*text).to_string()))
        .collect()
}

#[test]
fn source_language_copy_uses_plugin_override_then_source_builtin_then_en_us() {
    let plugin = overrides(&[
        ("play.deciding", "Plugin {npc}"),
        ("title.row.continue", "Resume"),
    ]);
    let resolver = copy::CopyResolver::new("en-US", Some(&plugin), None);
    assert_eq!(resolver.text(None, "play.deciding"), "Plugin {npc}");
    assert_eq!(resolver.text(Some("en-US"), "title.row.continue"), "Resume");
    assert_eq!(resolver.text(None, "settings.control.language"), "Language");

    let ja_resolver = copy::CopyResolver::new("ja", Some(&plugin), None);
    assert_eq!(ja_resolver.text(None, "title.row.continue"), "Resume");
    assert_eq!(ja_resolver.text(None, "settings.control.language"), "言語");

    let fr_resolver = copy::CopyResolver::new("fr", None, None);
    assert_eq!(fr_resolver.text(None, "title.row.continue"), "Continue");
}

#[test]
fn translation_copy_uses_lang_override_then_tag_builtin_and_never_plugin_copy() {
    let plugin = overrides(&[
        ("play.deciding", "Plugin {npc}"),
        ("title.row.continue", "Resume"),
    ]);
    let mut languages = BTreeMap::new();
    languages.insert(
        LanguageTag::parse("ja").unwrap(),
        language(
            "ja",
            &[
                ("play.deciding", "{npc}は考え中だ"),
                ("settings.control.language", "言語設定"),
            ],
        ),
    );
    languages.insert(LanguageTag::parse("es").unwrap(), language("es", &[]));
    let resolver = copy::CopyResolver::new("en-US", Some(&plugin), Some(&languages));

    assert_eq!(
        resolver.text(Some("ja"), "play.deciding"),
        "{npc}は考え中だ"
    );
    assert_eq!(
        resolver.text(Some("ja"), "settings.control.language"),
        "言語設定"
    );
    assert_eq!(resolver.text(Some("ja"), "title.row.continue"), "続ける");
    assert_eq!(
        resolver.text(Some("es"), "play.deciding"),
        "{npc} está decidiendo…"
    );
    assert_eq!(resolver.text(Some("es"), "title.row.continue"), "Continuar");
    assert_eq!(resolver.text(Some("fr"), "title.row.continue"), "Continue");
}

#[test]
fn resolver_render_fills_the_resolved_text() {
    let plugin = overrides(&[("play.deciding", "Plugin {npc}")]);
    let resolver = copy::CopyResolver::new("en-US", Some(&plugin), None);
    assert_eq!(
        resolver.render(None, "play.deciding", &[("npc", "Ace")]),
        "Plugin Ace"
    );
    let ja = copy::CopyResolver::new("ja", None, None);
    assert_eq!(
        ja.render(None, "play.deciding", &[("npc", "エース")]),
        "エースは考えている…"
    );
}

#[test]
#[should_panic(expected = "unknown copy key")]
fn resolver_text_panics_on_an_unknown_key() {
    let resolver = copy::CopyResolver::new("en-US", None, None);
    resolver.text(None, "play.no-such-key");
}
