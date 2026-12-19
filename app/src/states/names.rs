//! The preview's one file-name rule for its extra frames: the speaker frames
//! and the stage background frames share it (sounds and speaker style spec §10;
//! stage plugin spec §12).

/// The stems for `keys`, in order: `prefix-<key>`, lowercased with every
/// character outside `a`–`z` and `0`–`9` becoming `-`, and a repeated name
/// taking `-2`, `-3` and so on until it is free.
pub(crate) fn frame_stems_for(prefix: &str, keys: &[String]) -> Vec<String> {
    let mut used = std::collections::BTreeSet::new();
    keys.iter()
        .map(|key| {
            let base = format!("{prefix}-{}", slug(key));
            let mut name = base.clone();
            let mut suffix = 2;
            while !used.insert(name.clone()) {
                name = format!("{base}-{suffix}");
                suffix += 1;
            }
            name
        })
        .collect()
}

fn slug(key: &str) -> String {
    key.to_lowercase()
        .chars()
        .map(|character| match character {
            'a'..='z' | '0'..='9' => character,
            _ => '-',
        })
        .collect()
}
