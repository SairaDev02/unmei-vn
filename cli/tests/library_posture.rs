//! Guard for `cli_internal_library_surface`: every public export in
//! `cli/src/lib.rs` is `#[doc(hidden)]`, and `release-plz.toml` keeps
//! `version_group = "unmei"` while disabling `semver_check` only on `unmei`.

use std::fs;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the cli crate sits under the workspace root")
        .to_path_buf()
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_double {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_double && !in_single {
            return line[..idx].trim();
        }
    }
    line.trim()
}

fn toml_kv(line: &str) -> Option<(&str, &str)> {
    let clean = strip_toml_comment(line);
    let (key, value) = clean.split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn section_has(lines: &[&str], key: &str, expected: &str) -> bool {
    lines
        .iter()
        .filter_map(|line| toml_kv(line))
        .any(|(k, v)| k == key && v == expected)
}

fn package_section<'a>(toml: &'a str, name: &str) -> Vec<&'a str> {
    let quoted_double = format!("\"{name}\"");
    let quoted_single = format!("'{name}'");
    let mut current: Vec<&str> = Vec::new();
    let mut in_package = false;

    for raw in toml.lines() {
        let clean = strip_toml_comment(raw);
        if clean.starts_with('[') && clean.ends_with(']') {
            if in_package
                && (section_has(&current, "name", &quoted_double)
                    || section_has(&current, "name", &quoted_single))
            {
                return current;
            }
            current.clear();
            in_package = clean == "[[package]]";
            continue;
        }
        if in_package {
            current.push(raw);
        }
    }
    if in_package
        && (section_has(&current, "name", &quoted_double)
            || section_has(&current, "name", &quoted_single))
    {
        return current;
    }
    panic!("missing [[package]] section for {name} in release-plz.toml");
}

#[test]
fn every_pub_export_in_cli_lib_rs_is_doc_hidden() {
    let lib_rs =
        fs::read_to_string(workspace_root().join("cli/src/lib.rs")).expect("read cli/src/lib.rs");
    let mut pending_attrs: Vec<&str> = Vec::new();
    let mut pub_items = 0usize;
    let mut missing_doc_hidden: Vec<String> = Vec::new();

    for (index, raw_line) in lib_rs.lines().enumerate() {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        while line.starts_with("#[") {
            if let Some(end) = line.find(']') {
                pending_attrs.push(&line[..=end]);
                line = line[end + 1..].trim_start();
            } else {
                break;
            }
        }
        if line.is_empty() {
            continue;
        }
        if line.starts_with("pub ") {
            pub_items += 1;
            let has_doc_hidden = pending_attrs.contains(&"#[doc(hidden)]");
            if !has_doc_hidden {
                missing_doc_hidden.push(format!("line {}: {line}", index + 1));
            }
        }
        pending_attrs.clear();
    }

    assert!(
        pub_items > 0,
        "expected at least one pub export in cli/src/lib.rs"
    );
    assert!(
        missing_doc_hidden.is_empty(),
        "pub exports in cli/src/lib.rs missing #[doc(hidden)]:\n{}",
        missing_doc_hidden.join("\n"),
    );
}

#[test]
fn release_plz_disables_semver_check_only_for_unmei_and_keeps_version_group() {
    let toml = fs::read_to_string(workspace_root().join("release-plz.toml"))
        .expect("read release-plz.toml");
    let workspace: Vec<&str> = toml
        .lines()
        .take_while(|line| {
            let clean = strip_toml_comment(line);
            clean == "[workspace]" || !(clean.starts_with('[') && clean.ends_with(']'))
        })
        .collect();
    assert!(
        section_has(&workspace, "semver_check", "true"),
        "[workspace] in release-plz.toml must keep semver_check = true",
    );

    let engine = package_section(&toml, "unmei-engine");
    assert!(
        section_has(&engine, "version_group", "\"unmei\""),
        "unmei-engine must stay in version_group = \"unmei\"",
    );
    assert!(
        !section_has(&engine, "semver_check", "false"),
        "unmei-engine must not disable semver_check",
    );

    let cli = package_section(&toml, "unmei");
    assert!(
        section_has(&cli, "version_group", "\"unmei\""),
        "unmei must stay in version_group = \"unmei\"",
    );
    assert!(
        section_has(&cli, "semver_check", "false"),
        "unmei must set semver_check = false",
    );
}
