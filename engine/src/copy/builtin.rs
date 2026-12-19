use super::{es, ja, key, zh_hans};

pub const BUILTIN_TAGS: &[&str] = &["en-US", "ja", "zh-Hans", "es"];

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

pub(super) fn entries(tag: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match tag {
        "ja" => Some(ja::ENTRIES),
        "zh-Hans" => Some(zh_hans::ENTRIES),
        "es" => Some(es::ENTRIES),
        _ => None,
    }
}

fn known(candidate: &str) -> Option<&'static str> {
    match candidate {
        "en-US" => Some("en-US"),
        "ja" => Some("ja"),
        "zh-Hans" => Some("zh-Hans"),
        "es" => Some("es"),
        _ => None,
    }
}
