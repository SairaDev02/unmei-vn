use std::borrow::Borrow;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageTag(String);

impl LanguageTag {
    pub fn parse(text: &str) -> Option<LanguageTag> {
        if is_valid_tag(text) {
            Some(LanguageTag(text.to_string()))
        } else {
            None
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Borrow<str> for LanguageTag {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl FromStr for LanguageTag {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        LanguageTag::parse(text).ok_or_else(|| invalid_tag_message(text))
    }
}

pub fn is_valid_tag(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    match bytes.len() {
        2 => lower(&bytes[0..2]),
        5 => lower(&bytes[0..2]) && bytes[2] == b'-' && upper(&bytes[3..5]),
        7 => {
            lower(&bytes[0..2])
                && bytes[2] == b'-'
                && bytes[3].is_ascii_uppercase()
                && lower(&bytes[4..7])
        }
        10 => {
            lower(&bytes[0..2])
                && bytes[2] == b'-'
                && bytes[3].is_ascii_uppercase()
                && lower(&bytes[4..7])
                && bytes[7] == b'-'
                && upper(&bytes[8..10])
        }
        _ => false,
    }
}

pub fn invalid_tag_message(tag: &str) -> String {
    format!(
        "`{tag}` is not a language tag; use `ll`, `ll-RR`, `ll-Ssss` or `ll-Ssss-RR` in canonical casing"
    )
}

fn lower(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_lowercase)
}

fn upper(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_forms_parse_and_others_do_not() {
        for valid in [
            "ja",
            "es",
            "en-US",
            "pt-BR",
            "zh-Hans",
            "zh-Hant",
            "zh-Hans-CN",
        ] {
            assert!(LanguageTag::parse(valid).is_some(), "{valid}");
            assert_eq!(LanguageTag::parse(valid).unwrap().as_str(), valid);
        }
        for invalid in [
            "",
            "e",
            "eng",
            "EN",
            "En-US",
            "en-us",
            "en_US",
            "zh-hans",
            "zh-Hans-cn",
            "zh-Hans-CN-x",
            "en-US-extra",
            "zh-Han",
            "zh-Hanss",
            "en-USA",
            "en-12",
        ] {
            assert!(LanguageTag::parse(invalid).is_none(), "{invalid}");
        }
    }
}
