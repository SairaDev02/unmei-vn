use super::{es, ja, key, zh_hans};

pub const BUILTIN_TAGS: &[&str] = &[TABLES[0].0, TABLES[1].0, TABLES[2].0, TABLES[3].0];

type Entries = &'static [(&'static str, &'static str)];

const TABLES: &[(&str, Option<Entries>)] = &[
    ("en-US", None),
    ("ja", Some(ja::ENTRIES)),
    ("zh-Hans", Some(zh_hans::ENTRIES)),
    ("es", Some(es::ENTRIES)),
];

pub fn builtin_tag(tag: &str) -> &'static str {
    let mut candidate = tag;
    loop {
        if let Some(known) = known(candidate) {
            return known;
        }
        let Some((prefix, _)) = candidate.rsplit_once('-') else {
            return "en-US";
        };
        candidate = prefix;
    }
}

pub fn builtin_text(tag: &str, id: &str) -> Option<&'static str> {
    let Some(entries) = entries(builtin_tag(tag)) else {
        return key(id).map(|key| key.text);
    };
    entries
        .iter()
        .find(|(entry_id, _)| *entry_id == id)
        .map(|(_, text)| *text)
        .or_else(|| key(id).map(|key| key.text))
}

pub(super) fn entries(tag: &str) -> Option<Entries> {
    TABLES
        .iter()
        .find(|(candidate, _)| *candidate == tag)
        .and_then(|(_, entries)| *entries)
}

fn known(candidate: &str) -> Option<&'static str> {
    TABLES
        .iter()
        .find(|(tag, _)| *tag == candidate)
        .map(|(tag, _)| *tag)
}
