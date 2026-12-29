//! `INV-08` of spec #391 (Layer 2): property tests with a fixed seed and no
//! regressions file. Speaker matching, banned-word linting and `lang`
//! completeness/staleness agree with independent reference models and are
//! invariant under case changes and duplicated profile entries.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

use unmei_engine::author::{self, AuthorProfile, Linter};
use unmei_engine::finding::{rules, Finding};
use unmei_engine::lang::{self, MemorySource as LangSource};
use unmei_engine::{Line, Manifest, Npc, Pack, Scene, Speakers, StateValue};

fn config() -> Config {
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(0x756e_6d65_6902),
        failure_persistence: None,
        ..Config::default()
    }
}

fn npc(id: &str, name: &str) -> Npc {
    Npc {
        id: id.to_string(),
        name: name.to_string(),
        model: None,
        decisions: HashMap::new(),
    }
}

struct Model {
    by_name: BTreeMap<String, String>,
    by_id: BTreeMap<String, String>,
}

fn insert_pick(map: &mut BTreeMap<String, String>, key: &str, id: &str) {
    let entry = map
        .entry(key.to_lowercase())
        .or_insert_with(|| id.to_string());
    if id < entry.as_str() {
        *entry = id.to_string();
    }
}

impl Model {
    fn new(table: &BTreeMap<String, String>) -> Model {
        let mut by_name = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        for (id, name) in table {
            insert_pick(&mut by_name, name, id);
            insert_pick(&mut by_id, id, id);
        }
        Model { by_name, by_id }
    }

    fn npc(&self, speaker: &str) -> Option<&str> {
        let wanted = speaker.to_lowercase();
        self.by_name
            .get(&wanted)
            .or_else(|| self.by_id.get(&wanted))
            .map(String::as_str)
    }

    fn applies(&self, key: &str, speaker: &str) -> bool {
        match (self.npc(key), self.npc(speaker)) {
            (Some(key), Some(speaker)) => key == speaker,
            (None, None) => key.to_lowercase() == speaker.to_lowercase(),
            _ => false,
        }
    }
}

fn speakers_of(table: &BTreeMap<String, String>) -> HashMap<String, Npc> {
    table
        .iter()
        .map(|(id, name)| (id.clone(), npc(id, name)))
        .collect()
}

fn collision_word() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "a".to_string(),
        "A".to_string(),
        "ace".to_string(),
        "Ace".to_string(),
        "ACE".to_string(),
        "b".to_string(),
        "B".to_string(),
        "ab".to_string(),
        "Ab".to_string(),
    ])
}

fn table() -> impl Strategy<Value = BTreeMap<String, String>> {
    prop::collection::hash_map(collision_word(), collision_word(), 0..=5)
        .prop_map(|map| map.into_iter().collect())
}

fn any_text() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<char>(), 0..=8).prop_map(String::from_iter)
}

fn ascii_text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec!['a', 'A', 'b', 'B', 'e', 'E', ' ', '0', '-']),
        0..=10,
    )
    .prop_map(String::from_iter)
}

fn case_variant(text: &str, mask: u32) -> String {
    text.chars()
        .enumerate()
        .map(|(index, character)| {
            if (mask >> (index % 32)) & 1 == 1 {
                character.to_ascii_uppercase()
            } else {
                character.to_ascii_lowercase()
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(config())]

    /// `Speakers::npc` and `Speakers::applies` agree with an independent model
    /// of S8 and authoring profile §2 for any NPC table and any query text.
    #[test]
    fn speaker_matching_agrees_with_the_reference_model(
        table in table(),
        masks in prop::collection::vec(any::<u32>(), 0..=4),
        noise in prop::collection::vec(any_text(), 0..=3),
    ) {
        let npcs = speakers_of(&table);
        let speakers = Speakers::new(&npcs);
        let model = Model::new(&table);
        let bases: Vec<String> = table
            .iter()
            .flat_map(|(id, name)| [id.clone(), name.clone()])
            .collect();
        let mut queries = Vec::new();
        for (index, mask) in masks.iter().enumerate() {
            if !bases.is_empty() {
                queries.push(case_variant(&bases[index % bases.len()], *mask));
            }
        }
        queries.extend(table.iter().flat_map(|(id, name)| [id.clone(), name.clone()]));
        queries.extend(noise);
        for query in &queries {
            prop_assert_eq!(
                speakers.npc(query).map(|npc| npc.id.clone()),
                model.npc(query).map(str::to_string),
                "npc({:?})",
                query
            );
            for other in &queries {
                prop_assert_eq!(
                    speakers.applies(query, other),
                    model.applies(query, other),
                    "applies({:?}, {:?})",
                    query,
                    other
                );
            }
        }
    }

    /// Every ASCII case variant of a speaker resolves to the same NPC, and a
    /// key written in any case names the same speaker.
    #[test]
    fn case_variants_of_a_speaker_resolve_alike(
        table in table(),
        speaker in prop_oneof![collision_word(), ascii_text()],
        mask in any::<u32>(),
    ) {
        let npcs = speakers_of(&table);
        let speakers = Speakers::new(&npcs);
        let variant = case_variant(&speaker, mask);
        prop_assert_eq!(
            speakers.npc(&speaker).map(|npc| npc.id.clone()),
            speakers.npc(&variant).map(|npc| npc.id.clone()),
            "npc({:?}) against npc({:?})",
            speaker,
            variant
        );
        prop_assert!(
            speakers.applies(&speaker, &variant),
            "{:?} and {:?} name the same speaker",
            speaker,
            variant
        );
    }
}

fn safe_word() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "a".to_string(),
        "ab".to_string(),
        "b".to_string(),
        " e ".to_string(),
        "ba".to_string(),
    ])
}

fn banned_rule(words: &[String], case_sensitive: bool, whole_words: bool) -> String {
    let list: Vec<String> = words.iter().map(|word| format!("{word:?}")).collect();
    format!(
        "(kind: \"banned\", words: [{}], case_sensitive: {case_sensitive}, whole_words: {whole_words})",
        list.join(", ")
    )
}

fn loaded_profile(rules: &[String]) -> AuthorProfile {
    let ron = format!("(format_version: 1, rules: [{}])", rules.join(", "));
    let source = author::MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron.as_str())]);
    let outcome = author::load_from(&source, None);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

fn empty_pack() -> Pack {
    Pack {
        manifest: Manifest {
            name: "properties".to_string(),
            entry: "main".to_string(),
            language: "en-US".to_string(),
            tagline: None,
            title_backdrop: None,
            scenes: Vec::new(),
        },
        state: HashMap::new(),
        scenes: HashMap::new(),
        npcs: HashMap::new(),
        root: PathBuf::new(),
    }
}

fn breaks(profile: &AuthorProfile, pack: &Pack, text: &str) -> Vec<(String, String)> {
    Linter::new(profile, pack)
        .judge("main", "Narrator", text)
        .into_iter()
        .map(|broken| (broken.rule.to_string(), broken.message))
        .collect()
}

proptest! {
    #![proptest_config(proptest::test_runner::Config {
        cases: 96,
        rng_seed: RngSeed::Fixed(0x756e_6d65_6903),
        failure_persistence: None,
        ..proptest::test_runner::Config::default()
    })]

    /// A case-insensitive banned rule breaks the same on a line and on every
    /// ASCII case variant of it, and every reported entry is spelled as the
    /// profile wrote it.
    #[test]
    fn banned_lint_is_invariant_under_case_changes(
        words in prop::collection::vec(safe_word(), 1..=4),
        text in ascii_text(),
        whole_words in any::<bool>(),
        mask in any::<u32>(),
    ) {
        let pack = empty_pack();
        let profile = loaded_profile(&[banned_rule(&words, false, whole_words)]);
        let variant = case_variant(&text, mask);
        let observed = breaks(&profile, &pack, &text);
        prop_assert_eq!(observed.clone(), breaks(&profile, &pack, &variant), "case variant of {:?}", text);
        for (rule, message) in &observed {
            prop_assert_eq!(rule.as_str(), rules::AUTHOR_LINT_BANNED);
            prop_assert!(
                words.iter().any(|word| message.contains(word.as_str())),
                "the message {:?} names a profile entry from {:?}",
                message,
                words
            );
        }
    }

    /// Repeating a profile's banned entries changes neither the break nor the
    /// entry the break names.
    #[test]
    fn banned_lint_is_invariant_under_duplicated_entries(
        words in prop::collection::vec(safe_word(), 1..=4),
        text in ascii_text(),
        case_sensitive in any::<bool>(),
        whole_words in any::<bool>(),
    ) {
        let pack = empty_pack();
        let mut doubled = Vec::new();
        for word in &words {
            doubled.push(word.clone());
            doubled.push(word.clone());
        }
        let single = loaded_profile(&[banned_rule(&words, case_sensitive, whole_words)]);
        let repeated = loaded_profile(&[banned_rule(&doubled, case_sensitive, whole_words)]);
        prop_assert_eq!(breaks(&single, &pack, &text), breaks(&repeated, &pack, &text));
    }
}

fn speaker_key() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "ghost".to_string(),
        "phantom".to_string(),
        "wraith".to_string(),
    ])
}

fn line_speaker() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "ghost".to_string(),
        "phantom".to_string(),
        "Narrator".to_string(),
        "narrator".to_string(),
        "a".to_string(),
        "Ace".to_string(),
    ])
}

fn line_text() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "one".to_string(),
        "two".to_string(),
        "a b".to_string(),
        "b".to_string(),
        "one two".to_string(),
    ])
}

fn translation_value() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "".to_string(),
        "un".to_string(),
        "deux".to_string(),
        "un deux".to_string(),
    ])
}

fn state_key() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "mood".to_string(),
        "time".to_string(),
        "undeclared".to_string(),
    ])
}

#[derive(Clone, Debug, Default)]
struct LangCase {
    pack_name: Option<String>,
    tagline: Option<String>,
    speakers: BTreeMap<String, String>,
    values: BTreeMap<String, BTreeMap<String, String>>,
    say: BTreeMap<(String, String), String>,
    choices: BTreeMap<String, String>,
}

fn quoted(text: &str) -> String {
    format!("{text:?}")
}

fn lang_ron(case: &LangCase) -> String {
    let mut fields = vec![
        "format_version: 1".to_string(),
        "name: \"French\"".to_string(),
    ];
    if let Some(pack_name) = &case.pack_name {
        fields.push(format!("pack_name: {}", quoted(pack_name)));
    }
    if let Some(tagline) = &case.tagline {
        fields.push(format!("tagline: {}", quoted(tagline)));
    }
    if !case.speakers.is_empty() {
        let speakers: Vec<String> = case
            .speakers
            .iter()
            .map(|(key, value)| format!("{}: {}", quoted(key), quoted(value)))
            .collect();
        fields.push(format!("speakers: {{{}}}", speakers.join(", ")));
    }
    if !case.values.is_empty() {
        let values: Vec<String> = case
            .values
            .iter()
            .map(|(key, entries)| {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(entry, value)| format!("{}: {}", quoted(entry), quoted(value)))
                    .collect();
                format!("{}: {{{}}}", quoted(key), entries.join(", "))
            })
            .collect();
        fields.push(format!("values: {{{}}}", values.join(", ")));
    }
    format!("({})", fields.join(", "))
}

fn scene_ron(case: &LangCase) -> String {
    let say: Vec<String> = case
        .say
        .iter()
        .map(|((speaker, source), translated)| {
            format!(
                "({}, {}): {}",
                quoted(speaker),
                quoted(source),
                quoted(translated)
            )
        })
        .collect();
    let choices: Vec<String> = case
        .choices
        .iter()
        .map(|(source, translated)| format!("{}: {}", quoted(source), quoted(translated)))
        .collect();
    format!(
        "(say: {{{}}}, choices: {{{}}})",
        say.join(", "),
        choices.join(", ")
    )
}

fn expected_completeness(
    case: &LangCase,
    lines: &[Line],
    tagline_present: bool,
    model: &Model,
) -> (usize, usize) {
    let mut total = 1usize;
    let mut translated = 0usize;
    if case
        .pack_name
        .as_deref()
        .is_some_and(|name| !name.is_empty())
    {
        translated += 1;
    }
    if tagline_present {
        total += 1;
        if case.tagline.is_some() {
            translated += 1;
        }
    }
    let mut say_entries: BTreeSet<(String, String)> = BTreeSet::new();
    let mut choice_entries: BTreeSet<String> = BTreeSet::new();
    let mut speakers: BTreeSet<(u8, String)> = BTreeSet::new();
    for line in lines {
        match line {
            Line::Say { speaker, text } => {
                say_entries.insert((speaker.clone(), text.clone()));
                if !model.applies("Narrator", speaker) {
                    if let Some(id) = model.npc(speaker) {
                        speakers.insert((0, id.to_string()));
                    } else {
                        speakers.insert((1, speaker.to_lowercase()));
                    }
                }
            }
            Line::Choice(options) => {
                for (text, _) in options {
                    choice_entries.insert(text.clone());
                }
            }
            _ => {}
        }
    }
    for (speaker, text) in &say_entries {
        total += 1;
        if case
            .say
            .get(&(speaker.clone(), text.clone()))
            .is_some_and(|value| !value.is_empty())
        {
            translated += 1;
        }
    }
    for text in &choice_entries {
        total += 1;
        if case
            .choices
            .get(text)
            .is_some_and(|value| !value.is_empty())
        {
            translated += 1;
        }
    }
    for (_, text) in &speakers {
        total += 1;
        if case
            .speakers
            .iter()
            .any(|(key, value)| !value.is_empty() && model.applies(key, text))
        {
            translated += 1;
        }
    }
    (translated, total)
}

fn expected_findings(
    case: &LangCase,
    lines: &[Line],
    tagline_present: bool,
    model: &Model,
    state_keys: &[String],
) -> Vec<(String, String, String, String)> {
    let lang_file = "lang/fr/lang.ron";
    let scene_file = "lang/fr/scenes/main.ron";
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    for (speaker, text) in case.say.keys() {
        let found = lines.iter().any(
            |line| matches!(line, Line::Say { speaker: s, text: t } if s == speaker && t == text),
        );
        if !found {
            rows.push((
                scene_file.to_string(),
                format!("say[{speaker:?}, {text:?}]"),
                rules::LANG_STALE.to_string(),
                format!("no say-line `{speaker}: {text}` is in scene `main`"),
            ));
        }
    }
    for text in case.choices.keys() {
        let found = lines.iter().any(
            |line| matches!(line, Line::Choice(options) if options.iter().any(|(t, _)| t == text)),
        );
        if !found {
            rows.push((
                scene_file.to_string(),
                format!("choices[{text:?}]"),
                rules::LANG_STALE.to_string(),
                format!("no choice option `{text}` is in scene `main`"),
            ));
        }
    }
    let spoken: Vec<&str> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Say { speaker, .. } => Some(speaker.as_str()),
            _ => None,
        })
        .collect();
    for key in case.speakers.keys() {
        if !spoken.iter().any(|speaker| model.applies(key, speaker)) {
            rows.push((
                lang_file.to_string(),
                format!("speakers.{key}"),
                rules::LANG_STALE.to_string(),
                format!("no say-line is spoken by `{key}`"),
            ));
        }
    }
    if case.tagline.is_some() && !tagline_present {
        rows.push((
            lang_file.to_string(),
            "tagline".to_string(),
            rules::LANG_STALE.to_string(),
            "pack.ron sets no tagline".to_string(),
        ));
    }
    for key in case.values.keys() {
        if !state_keys.iter().any(|declared| declared == key) {
            rows.push((
                lang_file.to_string(),
                format!("values.{key}"),
                rules::LANG_STALE.to_string(),
                format!("`{key}` is not a declared String state key in state.ron"),
            ));
        }
    }
    let (translated, total) = expected_completeness(case, lines, tagline_present, model);
    if translated < total {
        let percent = u8::try_from((translated * 100) / total)
            .unwrap_or(99)
            .min(99);
        rows.push((
            lang_file.to_string(),
            String::new(),
            rules::LANG_PARTIAL.to_string(),
            format!("fr is partial: {translated}/{total} entries translated ({percent}%)"),
        ));
    }
    rows.sort();
    rows
}

fn observed_findings(findings: &[Finding]) -> Vec<(String, String, String, String)> {
    let mut rows: Vec<(String, String, String, String)> = findings
        .iter()
        .map(|finding| {
            (
                finding.file.clone(),
                finding.path.to_string(),
                finding.rule.clone(),
                finding.message.clone(),
            )
        })
        .collect();
    rows.sort();
    rows
}

proptest! {
    #![proptest_config(proptest::test_runner::Config {
        cases: 128,
        rng_seed: RngSeed::Fixed(0x756e_6d65_6904),
        failure_persistence: None,
        ..proptest::test_runner::Config::default()
    })]

    /// `lang` completeness and every stale/partial finding match a naive
    /// reference model over a generated pack and language folder.
    #[test]
    fn lang_findings_and_completeness_match_the_reference_model(
        rows in prop::collection::hash_map(collision_word(), collision_word(), 0..=2),
        line_specs in prop::collection::vec((line_speaker(), line_text()), 0..=5),
        options in prop::collection::vec(
            prop::sample::select(vec!["one".to_string(), "two".to_string()]),
            0..=2,
        ),
        say in prop::collection::hash_map(
            (line_speaker(), line_text()),
            translation_value(),
            0..=6,
        ),
        choices in prop::collection::hash_map(line_text(), translation_value(), 0..=3),
        speakers in prop::collection::hash_map(speaker_key(), translation_value(), 0..=2),
        values in prop::collection::hash_map(
            state_key(),
            prop::collection::hash_map(line_text(), translation_value(), 0..=2),
            0..=2,
        ),
        case_pack_name in prop::option::of(safe_word()),
        pack_tagline in prop::option::of(safe_word()),
        case_tagline in prop::option::of(safe_word()),
    ) {
        let table: BTreeMap<String, String> = rows.into_iter().collect();
        let model = Model::new(&table);
        let npcs = speakers_of(&table);

        let mut lines: Vec<Line> = line_specs
            .into_iter()
            .map(|(speaker, text)| Line::Say { speaker, text })
            .collect();
        if !options.is_empty() {
            lines.push(Line::Choice(
                options
                    .into_iter()
                    .map(|text| (text, "done".to_string()))
                    .collect(),
            ));
        }
        let scene = Scene {
            id: "main".to_string(),
            line_numbers: (1..=lines.len()).collect(),
            labels: HashMap::new(),
            lines: lines.clone(),
        };
        let state_keys = vec!["mood".to_string(), "time".to_string()];
        let state: HashMap<String, StateValue> = state_keys
            .iter()
            .map(|key| (key.clone(), StateValue::Str("cold".to_string())))
            .collect();
        let pack = Pack {
            manifest: Manifest {
                name: "properties".to_string(),
                entry: "main".to_string(),
                language: "en-US".to_string(),
                tagline: pack_tagline.clone(),
                title_backdrop: None,
                scenes: vec!["main".to_string()],
            },
            state,
            scenes: HashMap::from([("main".to_string(), scene)]),
            npcs,
            root: PathBuf::new(),
        };
        let case = LangCase {
            pack_name: case_pack_name,
            tagline: case_tagline,
            speakers: speakers.into_iter().collect(),
            values: values
                .into_iter()
                .map(|(key, entries)| (key, entries.into_iter().collect()))
                .collect(),
            say: say.into_iter().collect(),
            choices: choices.into_iter().collect(),
        };
        let source = LangSource::from_text(
            &lang::FOLDER,
            &[
                ("fr/lang.ron", lang_ron(&case).as_str()),
                ("fr/scenes/main.ron", scene_ron(&case).as_str()),
            ],
        );
        let outcome = lang::load_from(&source, Some(&pack));
        let observed = observed_findings(outcome.findings());
        let expected = expected_findings(
            &case,
            &lines,
            pack_tagline.is_some(),
            &model,
            &state_keys,
        );
        prop_assert_eq!(&observed, &expected, "case {:?}", case);
        let language = outcome.language("fr").expect("the language loads");
        let (translated, total) =
            expected_completeness(&case, &lines, pack_tagline.is_some(), &model);
        prop_assert_eq!(
            (language.completeness.translated, language.completeness.total),
            (translated, total),
            "case {:?}",
            case
        );
        let percent = if total == 0 || translated >= total {
            100
        } else {
            u8::try_from((translated * 100) / total).unwrap_or(99).min(99)
        };
        prop_assert_eq!(language.completeness.percent, percent);
    }
}
