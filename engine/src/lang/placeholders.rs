use std::collections::BTreeSet;

pub fn placeholders(text: &str) -> Result<BTreeSet<String>, String> {
    let bytes = text.as_bytes();
    let mut found = BTreeSet::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'{' {
            let close = text[index + 1..]
                .find('}')
                .map(|offset| index + 1 + offset)
                .ok_or_else(|| "unterminated `{` in text (missing `}`)".to_string())?;
            let name = &text[index + 1..close];
            if name.is_empty() {
                return Err("empty `{}` variable reference".to_string());
            }
            if !name.chars().all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
            }) {
                return Err(format!(
                    "variable reference `{{{name}}}` is not a valid name"
                ));
            }
            found.insert(name.to_string());
            index = close + 1;
        } else {
            index += 1;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_read_each_well_formed_reference() {
        assert_eq!(
            placeholders("Hello {name}, meet {other} and {name}.").unwrap(),
            BTreeSet::from(["name".to_string(), "other".to_string()])
        );
        assert_eq!(placeholders("no placeholders").unwrap(), BTreeSet::new());
    }

    #[test]
    fn malformed_references_are_errors() {
        for text in ["{unclosed", "{}", "{Bad}", "{bad-name}", "ok {x} {y"] {
            assert!(placeholders(text).is_err(), "{text}");
        }
    }
}
