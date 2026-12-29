//! `INV-08` of spec #391 (Layer 1): speaker matching, banned-word linting and
//! `lang` validation/completeness/staleness return the same findings they do
//! today, and large synthetic packs finish inside a generous linear-work
//! ceiling.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unmei_engine::author::{self, AuthorProfile};
use unmei_engine::finding::{rules, Finding};
use unmei_engine::lang::Completeness;
use unmei_engine::{load_pack, Line, Manifest, Npc, Pack, Scene, Speakers};

const WORK_CEILING: Duration = Duration::from_secs(5);
const PACK_CEILING: Duration = Duration::from_secs(10);

fn npc(id: &str, name: &str) -> Npc {
    Npc {
        id: id.to_string(),
        name: name.to_string(),
        model: None,
        decisions: HashMap::new(),
    }
}

fn row(id: &str, name: &str) -> (String, String) {
    (id.to_string(), name.to_string())
}

fn rows(count: usize) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = (0..count)
        .map(|index| row(&format!("npc-{index:05}"), &format!("Speaker {index:05}")))
        .collect();
    for twin in 0..20 {
        rows.push(row(
            &format!("zz-twin-{twin:02}"),
            &format!("Twin {twin:02}"),
        ));
        rows.push(row(
            &format!("aa-twin-{twin:02}"),
            &format!("Twin {twin:02}"),
        ));
    }
    rows.push(row("Speaker 00007", "Named 00007"));
    rows.push(row("zz-raw", "Zed Zebra"));
    rows
}

fn npc_map(rows: &[(String, String)]) -> HashMap<String, Npc> {
    rows.iter()
        .map(|(id, name)| (id.clone(), npc(id, name)))
        .collect()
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
    fn new(rows: &[(String, String)]) -> Model {
        let mut by_name = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        for (id, name) in rows {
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

fn speaker_queries(rows: &[(String, String)]) -> Vec<String> {
    let mut queries = Vec::new();
    for (id, name) in rows.iter().step_by(7) {
        queries.push(name.clone());
        queries.push(name.to_lowercase());
        queries.push(name.to_uppercase());
        queries.push(id.clone());
        queries.push(id.to_uppercase());
    }
    for raw in [
        "Teacher", "teacher", "TEACHER", "Narrator", "", "Twin 03", "twin 03",
    ] {
        queries.push(raw.to_string());
    }
    queries
}

/// `INV-08` parity: over a synthetic NPC table (duplicate names, an id that
/// another NPC carries as a name, NPCs and raw speakers), `Speakers::npc` and
/// `Speakers::applies` agree with an independent model of S8 and authoring
/// profile §2 on every query, case variant included.
#[test]
fn speaker_matching_matches_the_reference_model() {
    let rows = rows(300);
    let npcs = npc_map(&rows);
    let speakers = Speakers::new(&npcs);
    let model = Model::new(&rows);
    let queries = speaker_queries(&rows);

    for query in &queries {
        assert_eq!(
            speakers.npc(query).map(|npc| npc.id.as_str()),
            model.npc(query),
            "`{query}` names the same NPC"
        );
    }
    for key in &queries {
        for speaker in &queries[..queries.len().min(12)] {
            assert_eq!(
                speakers.applies(key, speaker),
                model.applies(key, speaker),
                "`{key}` against `{speaker}`"
            );
            assert_eq!(
                speakers.applies(key, speaker),
                speakers.applies(speaker, key),
                "`{key}` and `{speaker}` are symmetric"
            );
        }
    }
}

/// `INV-08` scaling: speaker matching is `O(1)` per query amortized, so 6,000
/// NPCs with 6,000 NPC queries and 6,000 key queries finish well inside the
/// ceiling, and the answers stay correct at that size.
#[test]
fn speaker_matching_scales_to_thousands_of_npcs() {
    let rows = rows(6000);
    let npcs = npc_map(&rows);
    let model = Model::new(&rows);
    let queries: Vec<String> = rows
        .iter()
        .take(6000)
        .map(|(_, name)| name.to_lowercase())
        .collect();
    let keys: Vec<String> = rows.iter().take(6000).map(|(id, _)| id.clone()).collect();

    let start = Instant::now();
    let speakers = Speakers::new(&npcs);
    let mut resolved = 0usize;
    for query in &queries {
        if speakers.npc(query).is_some() {
            resolved += 1;
        }
    }
    for (key, speaker) in keys.iter().zip(queries.iter()) {
        if speakers.applies(key, speaker) {
            resolved += 1;
        }
    }
    let elapsed = start.elapsed();

    assert_eq!(resolved, 12_000, "every query resolved to its NPC");
    for probe in [
        "speaker 00001",
        "SPEAKER 00001",
        "twin 03",
        "Twin 03",
        "Teacher",
    ] {
        assert_eq!(
            speakers.npc(probe).map(|npc| npc.id.as_str()),
            model.npc(probe),
            "`{probe}` still names the model's NPC"
        );
    }
    assert!(
        elapsed < WORK_CEILING,
        "6000 NPCs and 12000 queries took {elapsed:?}; the ceiling is {WORK_CEILING:?}"
    );
}

fn say(speaker: &str, text: &str) -> Line {
    Line::Say {
        speaker: speaker.to_string(),
        text: text.to_string(),
    }
}

fn pack_of(lines: &[Line]) -> Pack {
    let scene = Scene {
        id: "main".to_string(),
        line_numbers: (1..=lines.len()).collect(),
        labels: HashMap::new(),
        lines: lines.to_vec(),
    };
    Pack {
        manifest: Manifest {
            name: "lint".to_string(),
            entry: "main".to_string(),
            language: "en-US".to_string(),
            tagline: None,
            title_backdrop: None,
            scenes: Vec::new(),
        },
        state: HashMap::new(),
        scenes: HashMap::from([("main".to_string(), scene)]),
        npcs: HashMap::from([("ace".to_string(), npc("ace", "Ace"))]),
        root: PathBuf::new(),
    }
}

fn loaded(ron: &str, pack: &Pack) -> AuthorProfile {
    let source = author::MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let outcome = author::load_from(&source, Some(pack));
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

fn banned_words() -> Vec<String> {
    let mut words = vec!["gamma".to_string(), "Alpha".to_string(), "beta".to_string()];
    words.extend((0..150).map(|index| format!("padword{index:04}")));
    words
}

fn banned_profile(words: &[String]) -> String {
    let list: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
    format!(
        "(format_version: 1, rules: [\
            (kind: \"banned\", words: [{}]), \
            (kind: \"banned\", words: [\"Zed\"], case_sensitive: true), \
            (kind: \"banned\", words: [\"mid\"], whole_words: false)])",
        list.join(", ")
    )
}

const SAY_COUNT: usize = 2000;

fn lint_pack() -> Pack {
    let mut lines: Vec<Line> = (0..SAY_COUNT)
        .map(|index| {
            say(
                "Narrator",
                &format!("Line {index:04} has nothing forbidden inside it."),
            )
        })
        .collect();
    lines[100] = say("Ace", "We say alpha and beta here.");
    lines[200] = say("Narrator", "A GAMMA ray strikes the yard.");
    lines[300] = say("Teacher", "Only Zed counts.");
    lines[400] = say("Teacher", "only zed counts.");
    lines[500] = say("Narrator", "Swimming amidst the tide.");
    lines[600] = say("Narrator", "A midway marker.");
    lines[700] = say("Narrator", "An alphaish word.");
    lines[800] = say("Ace", "Alpha is here.");
    lines[900] = say("Ace", "The last word is padword0149.");
    pack_of(&lines)
}

/// `INV-08` parity: a large pack linted by three `banned` rules reports exactly
/// the planted breaks, with the profile's own spelling and the rule's ordering,
/// and finishes inside the ceiling.
#[test]
fn banned_lint_over_a_large_pack_reports_exactly_the_planted_breaks() {
    let pack = lint_pack();
    let profile = loaded(&banned_profile(&banned_words()), &pack);

    let start = Instant::now();
    let findings = author::findings(&profile, &pack);
    let elapsed = start.elapsed();

    let expected: Vec<(&str, usize, &str)> = vec![
        (
            "scenes/main.unmei",
            101,
            "the line contains the banned entry `Alpha`",
        ),
        (
            "scenes/main.unmei",
            201,
            "the line contains the banned entry `gamma`",
        ),
        (
            "scenes/main.unmei",
            301,
            "the line contains the banned entry `Zed`",
        ),
        (
            "scenes/main.unmei",
            501,
            "the line contains the banned entry `mid`",
        ),
        (
            "scenes/main.unmei",
            601,
            "the line contains the banned entry `mid`",
        ),
        (
            "scenes/main.unmei",
            801,
            "the line contains the banned entry `Alpha`",
        ),
        (
            "scenes/main.unmei",
            901,
            "the line contains the banned entry `padword0149`",
        ),
    ];
    let observed: Vec<(&str, usize, &str)> = findings
        .iter()
        .map(|finding| {
            (
                finding.file.as_str(),
                finding.path.line().expect("a line finding"),
                finding.message.as_str(),
            )
        })
        .collect();
    assert_eq!(observed, expected);
    assert!(
        findings
            .iter()
            .all(|finding| finding.rule == rules::AUTHOR_LINT_BANNED),
        "every finding is a banned-entry break"
    );
    assert!(
        elapsed < PACK_CEILING,
        "2000 lines against 153 banned entries took {elapsed:?}; the ceiling is {PACK_CEILING:?}"
    );
}

struct LangFixture {
    name: String,
    pack_name: Option<String>,
    tagline: Option<String>,
    speakers: BTreeMap<String, String>,
    values: BTreeMap<String, BTreeMap<String, String>>,
    say: BTreeMap<(String, String), String>,
    choices: BTreeMap<String, String>,
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn lang_ron(fixture: &LangFixture) -> String {
    let mut fields = vec![
        "format_version: 1".to_string(),
        format!("name: {}", quoted(&fixture.name)),
    ];
    if let Some(pack_name) = &fixture.pack_name {
        fields.push(format!("pack_name: {}", quoted(pack_name)));
    }
    if let Some(tagline) = &fixture.tagline {
        fields.push(format!("tagline: {}", quoted(tagline)));
    }
    if !fixture.speakers.is_empty() {
        let speakers: Vec<String> = fixture
            .speakers
            .iter()
            .map(|(key, value)| format!("{}: {}", quoted(key), quoted(value)))
            .collect();
        fields.push(format!("speakers: {{{}}}", speakers.join(", ")));
    }
    if !fixture.values.is_empty() {
        let values: Vec<String> = fixture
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

fn scene_ron(fixture: &LangFixture) -> String {
    let say: Vec<String> = fixture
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
    let choices: Vec<String> = fixture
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

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::write(path, text).expect("the file");
}

fn write_pack(
    manifest: &str,
    state: &str,
    scene: &str,
    npcs: &[(&str, &str)],
    fixture: &LangFixture,
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    write(dir.path(), "pack.ron", manifest);
    write(dir.path(), "state.ron", state);
    write(dir.path(), "scenes/main.unmei", scene);
    for (id, name) in npcs {
        write(
            dir.path(),
            &format!("npcs/{id}.ron"),
            &format!("(id: \"{id}\", name: \"{name}\", decisions: {{}})"),
        );
    }
    write(dir.path(), "lang/fr/lang.ron", &lang_ron(fixture));
    write(dir.path(), "lang/fr/scenes/main.ron", &scene_ron(fixture));
    dir
}

fn listing(findings: &[Finding]) -> Vec<(String, String, String, String)> {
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

fn row_of(file: &str, path: &str, rule: &str, message: &str) -> (String, String, String, String) {
    (
        file.to_string(),
        path.to_string(),
        rule.to_string(),
        message.to_string(),
    )
}

fn naive_speaker_id(model: &Model, speaker: &str) -> (u8, String) {
    match model.npc(speaker) {
        Some(id) => (0, id.to_string()),
        None => (1, speaker.to_lowercase()),
    }
}

fn naive_completeness(
    model: &Model,
    say_lines: &[(String, String, String)],
    choice_options: &[(String, String)],
    tagline: Option<&str>,
    fixture: &LangFixture,
) -> (usize, usize) {
    let mut total = 1usize;
    let mut translated = 0usize;
    if fixture
        .pack_name
        .as_deref()
        .is_some_and(|name| !name.is_empty())
    {
        translated += 1;
    }
    if tagline.is_some() {
        total += 1;
        if fixture.tagline.is_some() {
            translated += 1;
        }
    }

    let say_entries: BTreeSet<(String, String, String)> = say_lines.iter().cloned().collect();
    let choice_entries: BTreeSet<(String, String)> = choice_options.iter().cloned().collect();
    let mut speakers: BTreeSet<(u8, String)> = BTreeSet::new();
    for (_, speaker, _) in &say_entries {
        if model.applies("Narrator", speaker) {
            continue;
        }
        speakers.insert(naive_speaker_id(model, speaker));
    }
    for (scene, speaker, text) in &say_entries {
        total += 1;
        let present = scene == "main"
            && fixture
                .say
                .get(&(speaker.clone(), text.clone()))
                .is_some_and(|value| !value.is_empty());
        if present {
            translated += 1;
        }
    }
    for (scene, text) in &choice_entries {
        total += 1;
        let present = scene == "main"
            && fixture
                .choices
                .get(text)
                .is_some_and(|value| !value.is_empty());
        if present {
            translated += 1;
        }
    }
    for (_, text) in &speakers {
        total += 1;
        let present = fixture
            .speakers
            .iter()
            .any(|(key, value)| !value.is_empty() && model.applies(key, text));
        if present {
            translated += 1;
        }
    }
    (translated, total)
}

fn naive_percent(translated: usize, total: usize) -> u8 {
    if total == 0 || translated >= total {
        return 100;
    }
    u8::try_from((translated * 100) / total)
        .unwrap_or(99)
        .min(99)
}

/// `INV-08` parity: a pack whose language folder holds translated lines, stale
/// say and choice entries, a stale speaker key and a stale value key reports
/// exactly the expected findings and the expected completeness.
#[test]
fn lang_validation_and_completeness_match_the_expected_findings() {
    let scene = "Ace: Greetings {mood} friend.\n\
        Ace: The gate is closed.\n\
        Narrator: The rain stops.\n\
        choice\n  \"Stay silent\" -> done\n  \"Answer honestly\" -> done\nend\n\
        label done\n\
        Narrator: The end.\n";
    let fixture = LangFixture {
        name: "Français".to_string(),
        pack_name: Some("Parité".to_string()),
        tagline: None,
        speakers: BTreeMap::from([
            ("ace".to_string(), "Ace FR".to_string()),
            ("ghost".to_string(), "Fantôme".to_string()),
        ]),
        values: BTreeMap::from([
            (
                "mood".to_string(),
                BTreeMap::from([("cold".to_string(), "froid".to_string())]),
            ),
            (
                "missing".to_string(),
                BTreeMap::from([("x".to_string(), "y".to_string())]),
            ),
        ]),
        say: BTreeMap::from([
            (
                ("Ace".to_string(), "Greetings {mood} friend.".to_string()),
                "Salut {mood} ami.".to_string(),
            ),
            (
                ("Ace".to_string(), "The gate is closed.".to_string()),
                "La porte est fermée.".to_string(),
            ),
            (
                ("Narrator".to_string(), "The rain stops.".to_string()),
                "La pluie s'arrête.".to_string(),
            ),
            (
                ("Ace".to_string(), "A line that is gone.".to_string()),
                "Une ligne disparue.".to_string(),
            ),
        ]),
        choices: BTreeMap::from([
            ("Stay silent".to_string(), "Rester silencieux".to_string()),
            (
                "A choice that is gone".to_string(),
                "Un choix disparu".to_string(),
            ),
        ]),
    };
    let dir = write_pack(
        "(name: \"Parity\", entry: \"main\", tagline: \"A tagline\")",
        "(mood: \"cold\", met_ace: false,)",
        scene,
        &[("ace", "Ace")],
        &fixture,
    );

    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(loaded.warnings, [], "the pack itself warns about nothing");
    let outcome = &loaded.lang;
    let mut expected = vec![
        row_of(
            "lang/fr/lang.ron",
            "",
            rules::LANG_PARTIAL,
            "fr is partial: 6/9 entries translated (66%)",
        ),
        row_of(
            "lang/fr/lang.ron",
            "speakers.ghost",
            rules::LANG_STALE,
            "no say-line is spoken by `ghost`",
        ),
        row_of(
            "lang/fr/lang.ron",
            "values.missing",
            rules::LANG_STALE,
            "`missing` is not a declared String state key in state.ron",
        ),
        row_of(
            "lang/fr/scenes/main.ron",
            "say[\"Ace\", \"A line that is gone.\"]",
            rules::LANG_STALE,
            "no say-line `Ace: A line that is gone.` is in scene `main`",
        ),
        row_of(
            "lang/fr/scenes/main.ron",
            "choices[\"A choice that is gone\"]",
            rules::LANG_STALE,
            "no choice option `A choice that is gone` is in scene `main`",
        ),
    ];
    expected.sort();
    assert_eq!(listing(outcome.findings()), expected);

    let language = outcome.language("fr").expect("the French pack loads");
    assert_eq!(
        language.completeness,
        Completeness {
            translated: 6,
            total: 9,
            percent: 66,
        }
    );
    assert!(language.completeness.is_partial());
    assert_eq!(
        language.say("main", "Ace", "Greetings {mood} friend."),
        Some("Salut {mood} ami.")
    );
    assert_eq!(
        language.choice("main", "Stay silent"),
        Some("Rester silencieux")
    );
    assert_eq!(language.say("main", "Narrator", "The end."), None);
    assert_eq!(language.value("mood", "cold"), Some("froid"));
}

const LARGE_LINES: usize = 4000;

/// `INV-08` parity and scaling: a 4,000-line pack with 3,998 translated lines
/// reports the one planted stale entry and the exact completeness a naive model
/// computes, inside the ceiling.
#[test]
fn lang_completeness_and_staleness_scale_to_thousands_of_lines() {
    let texts: Vec<String> = (0..LARGE_LINES)
        .map(|index| format!("Line {index:05} speaks of the weather."))
        .collect();
    let scene: String = texts
        .iter()
        .map(|text| format!("Ace: {text}\n"))
        .collect::<String>()
        + "choice\n  \"Stay silent\" -> done\n  \"Answer honestly\" -> done\nend\nlabel done\n";

    let mut say = BTreeMap::new();
    for text in &texts[..LARGE_LINES - 2] {
        say.insert(
            ("Ace".to_string(), text.clone()),
            format!("Traduction de {text}"),
        );
    }
    say.insert(
        ("Ace".to_string(), "A stale line.".to_string()),
        "Une ligne périmée.".to_string(),
    );
    let fixture = LangFixture {
        name: "Français".to_string(),
        pack_name: Some("Grand".to_string()),
        tagline: Some("Un".to_string()),
        speakers: BTreeMap::from([("ace".to_string(), "Ace FR".to_string())]),
        values: BTreeMap::from([(
            "mood".to_string(),
            BTreeMap::from([("cold".to_string(), "froid".to_string())]),
        )]),
        say,
        choices: BTreeMap::from([("Stay silent".to_string(), "Rester silencieux".to_string())]),
    };
    let npc_rows = vec![row("ace", "Ace")];
    let model = Model::new(&npc_rows);
    let say_lines: Vec<(String, String, String)> = texts
        .iter()
        .map(|text| ("main".to_string(), "Ace".to_string(), text.clone()))
        .collect();
    let choice_options = vec![
        ("main".to_string(), "Stay silent".to_string()),
        ("main".to_string(), "Answer honestly".to_string()),
    ];
    let (translated, total) = naive_completeness(
        &model,
        &say_lines,
        &choice_options,
        Some("A tagline"),
        &fixture,
    );
    assert_eq!((translated, total), (4002, 4005));

    let dir = write_pack(
        "(name: \"Large\", entry: \"main\", tagline: \"A tagline\")",
        "(mood: \"cold\",)",
        &scene,
        &[("ace", "Ace")],
        &fixture,
    );

    let start = Instant::now();
    let loaded = load_pack(dir.path()).expect("the pack loads");
    let elapsed = start.elapsed();

    let expected = vec![
        row_of(
            "lang/fr/lang.ron",
            "",
            rules::LANG_PARTIAL,
            &format!(
                "fr is partial: {translated}/{total} entries translated ({}%)",
                naive_percent(translated, total)
            ),
        ),
        row_of(
            "lang/fr/scenes/main.ron",
            "say[\"Ace\", \"A stale line.\"]",
            rules::LANG_STALE,
            "no say-line `Ace: A stale line.` is in scene `main`",
        ),
    ];
    assert_eq!(listing(loaded.lang.findings()), expected);

    let language = loaded.lang.language("fr").expect("the French pack loads");
    assert_eq!(language.completeness, Completeness::new(translated, total));
    assert_eq!(
        language.completeness.percent,
        naive_percent(translated, total)
    );
    assert_eq!(language.completeness.percent, 99);
    let first = format!("Traduction de {}", texts[0]);
    assert_eq!(language.say("main", "Ace", &texts[0]), Some(first.as_str()));
    assert_eq!(language.say("main", "Ace", &texts[LARGE_LINES - 1]), None);
    assert!(
        elapsed < PACK_CEILING,
        "a {LARGE_LINES}-line pack with as many translations took {elapsed:?}; the ceiling is {PACK_CEILING:?}"
    );
}
