use super::*;
use crate::failure::{DefensiveHold, Notice};
use bevy::text::TextEdit;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use unmei_engine::{DecisionConfig, ResolvedDecision, StateValue};

fn temp_root() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn the_file_name_is_the_helpers_never_a_callers() {
    let dir = temp_root();
    assert_eq!(
        credentials_path_in(dir.path()),
        dir.path().join("credentials")
    );
}

#[test]
fn windows_derives_appdata_and_unix_prefers_xdg_then_home() {
    let env = ConfigEnv {
        appdata: Some(OsString::from(r"C:\Users\player\AppData\Roaming")),
        xdg_config_home: Some(OsString::from("/home/player/.config")),
        home: Some(OsString::from("/home/player")),
    };
    assert_eq!(
        config_dir_from(ConfigPlatform::Windows, &env),
        Some(PathBuf::from(r"C:\Users\player\AppData\Roaming").join("unmei"))
    );
    assert_eq!(
        config_dir_from(ConfigPlatform::Unix, &env),
        Some(PathBuf::from("/home/player/.config").join("unmei"))
    );

    let home_only = ConfigEnv {
        appdata: None,
        xdg_config_home: None,
        home: Some(OsString::from("/home/player")),
    };
    assert_eq!(
        config_dir_from(ConfigPlatform::Unix, &home_only),
        Some(PathBuf::from("/home/player/.config").join("unmei"))
    );
}

#[test]
fn a_missing_base_variable_or_a_relative_xdg_derives_nothing() {
    let empty = ConfigEnv::default();
    assert_eq!(config_dir_from(ConfigPlatform::Windows, &empty), None);
    assert_eq!(config_dir_from(ConfigPlatform::Unix, &empty), None);

    let relative_xdg = ConfigEnv {
        appdata: None,
        xdg_config_home: Some(OsString::from("relative/config")),
        home: Some(OsString::from("/home/player")),
    };
    assert_eq!(
        config_dir_from(ConfigPlatform::Unix, &relative_xdg),
        Some(PathBuf::from("/home/player/.config").join("unmei")),
        "a relative XDG value is invalid and falls back to $HOME"
    );
}

#[test]
fn the_shape_check_follows_the_settled_table() {
    assert!(!shape_ok(""), "empty rejects");
    assert!(!shape_ok("   "), "whitespace rejects");
    assert!(
        shape_ok(&format!("sk-nano-{}", "a".repeat(60))),
        "an NanoGPT-shaped key accepts"
    );
    assert!(!shape_ok("sk-nano-abc def"), "an internal space rejects");
    assert!(!shape_ok("sk-nano-abc\ndef"), "an internal newline rejects");
    assert!(!shape_ok("fifteen-char-ok"), "a 15-character value rejects");
    assert!(
        !shape_ok("sk-nano-\u{00e9}\u{00e9}\u{00e9}"),
        "non-ASCII rejects"
    );
    assert!(
        shape_ok(&"p".repeat(400)),
        "a 400-character printable value accepts; the ping decides"
    );
}

#[test]
fn another_key_shows_at_most_two_then_two() {
    let key = "ab-v1-0123456789abcdef";
    let shown = fingerprint(key);
    assert_eq!(shown, "ab\u{2026}ef");
    assert_eq!(shown.len(), 2 + "\u{2026}".len() + 2);
    assert_eq!(fingerprint("0123456789abcdef"), "01\u{2026}ef");
}

#[test]
fn a_nanogpt_key_shows_exactly_its_prefix_then_the_last_four() {
    let key = "sk-nano-0123456789abcdef";
    assert_eq!(fingerprint(key), "sk-nano-\u{2026}cdef");
    let uuid = "sk-nano-7d444e84-6f4e-4d3b-9a77-0123456789ab";
    assert_eq!(fingerprint(uuid), "sk-nano-\u{2026}89ab");
    assert!(!fingerprint(uuid).contains("7d44"));
    assert_eq!(
        fingerprint("7d444e84-6f4e-4d3b-9a77-0123456789ab"),
        "7d\u{2026}ab"
    );
}

#[test]
fn a_short_value_fingerprints_without_panicking() {
    assert_eq!(fingerprint("a"), "a\u{2026}");
    assert_eq!(fingerprint("abc"), "ab\u{2026}c");
    assert_eq!(fingerprint("short"), "sh\u{2026}rt");
    assert_eq!(fingerprint(""), "\u{2026}");
}

#[test]
fn the_fingerprint_slices_on_character_boundaries() {
    // Three multibyte characters: the suffix is one character, and a byte
    // slice here would panic mid-codepoint.
    assert_eq!(
        fingerprint("\u{00e9}\u{00e9}\u{00e9}"),
        "\u{00e9}\u{00e9}\u{2026}\u{00e9}"
    );
    assert_eq!(
        fingerprint(
            "\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}"
        ),
        "\u{00e9}\u{00e9}\u{2026}\u{00e9}\u{00e9}"
    );
}

#[test]
fn the_row_state_lines_follow_the_settled_table() {
    let fingerprint = fingerprint("sk-nano-0123456789abcdef");
    assert_eq!(KeyRow::NotSet.state_line(), "Not set");
    assert_eq!(
        KeyRow::Set {
            fingerprint: fingerprint.clone(),
        }
        .state_line(),
        format!("Set \u{2014} {fingerprint}")
    );
    assert_eq!(
        KeyRow::SetUnchecked {
            fingerprint: fingerprint.clone(),
        }
        .state_line(),
        format!("Set \u{2014} {fingerprint} \u{00b7} not checked (see the log)")
    );
    assert_eq!(KeyRow::Checking.state_line(), "Checking\u{2026}");
    assert_eq!(
        KeyRow::Invalid.state_line(),
        "Invalid \u{2014} does not look like a key"
    );
    assert_eq!(
        KeyRow::Rejected { fingerprint }.state_line(),
        "Invalid \u{2014} rejected by NanoGPT"
    );
    assert_eq!(
        KeyRow::OpenRouterKey.state_line(),
        "Invalid \u{2014} an OpenRouter key; enter a NanoGPT key"
    );
    assert_eq!(
        KeyRow::FromEnvironmentOpenRouter.state_line(),
        "From environment \u{2014} Invalid, an OpenRouter key"
    );
    assert_eq!(
        KeyRow::FromEnvironmentOpenRouter.row_text(),
        format!("From environment \u{2014} Invalid, an OpenRouter key\n{ENV_NOTE}")
    );
    assert!(KeyRow::FromEnvironmentOpenRouter.is_from_environment());
    assert!(!KeyRow::OpenRouterKey.is_from_environment());
}

#[test]
fn the_settled_copy_is_exact() {
    assert_eq!(KEY_PLACEHOLDER, "Paste or type a NanoGPT key");
    assert_eq!(
        ENV_NOTE,
        "NANOGPT_API_KEY overrides the stored key. Unset it and relaunch to use the stored key."
    );
    assert_eq!(ENV_KEY, "NANOGPT_API_KEY");
}

#[test]
fn a_stored_openrouter_key_builds_no_resolver_and_is_left_on_disk() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let stored = format!("sk-or-v1-{}", "q".repeat(60));
    std::fs::write(credentials_path_in(&config), &stored).unwrap();

    let launch = resolve_launch(Some(&config), None, |_| {
        panic!("an OpenRouter key must not build a resolver")
    });
    assert_eq!(launch.state.row, KeyRow::OpenRouterKey);
    assert!(launch.resolver.is_none());
    let warning = launch.warning.expect("one warning");
    assert!(warning.contains("credential file"), "{warning}");
    assert!(warning.contains("only NanoGPT keys"), "{warning}");
    assert!(!warning.contains("sk-or"), "{warning}");
    assert!(!warning.contains(&stored[..12]), "{warning}");
    assert_eq!(
        std::fs::read_to_string(credentials_path_in(&config)).unwrap(),
        stored,
        "the file is never changed"
    );
}

#[test]
fn an_openrouter_key_in_the_variable_wins_builds_nothing_and_names_the_variable() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let good = format!("sk-nano-{}", "g".repeat(60));
    std::fs::write(credentials_path_in(&config), &good).unwrap();
    let env = format!("  sk-or-v1-{}  ", "e".repeat(60));

    let launch = resolve_launch(Some(&config), Some(&env), |_| {
        panic!("an OpenRouter key must not build a resolver, nor may the file behind it")
    });
    assert_eq!(launch.state.row, KeyRow::FromEnvironmentOpenRouter);
    assert!(launch.resolver.is_none());
    let warning = launch.warning.expect("one warning");
    assert!(warning.contains("NANOGPT_API_KEY"), "{warning}");
    assert!(warning.contains("only NanoGPT keys"), "{warning}");
    assert!(!warning.contains("sk-or"), "{warning}");
    assert!(!warning.contains("eeee"), "{warning}");
    assert_eq!(
        std::fs::read_to_string(credentials_path_in(&config)).unwrap(),
        good
    );
}

#[test]
fn the_fingerprint_helper_reads_only_set_like_rows() {
    let fingerprint = fingerprint("sk-nano-0123456789abcdef");
    assert_eq!(
        KeyRow::Set {
            fingerprint: fingerprint.clone(),
        }
        .fingerprint(),
        Some(fingerprint.as_str())
    );
    assert_eq!(
        KeyRow::SetUnchecked {
            fingerprint: fingerprint.clone(),
        }
        .fingerprint(),
        Some(fingerprint.as_str())
    );
    assert_eq!(
        KeyRow::Rejected {
            fingerprint: fingerprint.clone(),
        }
        .fingerprint(),
        Some(fingerprint.as_str())
    );
    assert!(KeyRow::NotSet.fingerprint().is_none());
    assert!(KeyRow::Checking.fingerprint().is_none());
    assert!(KeyRow::Invalid.fingerprint().is_none());
}

#[test]
fn the_paste_trim_removes_only_surrounding_ascii_whitespace() {
    assert_eq!(trim_ascii_whitespace("  key\n"), "key");
    assert_eq!(trim_ascii_whitespace("\tkey\r\n"), "key");
    assert_eq!(
        trim_ascii_whitespace("key\nmore"),
        "key\nmore",
        "an internal newline survives to be rejected by the filter"
    );
    assert_eq!(trim_ascii_whitespace("key"), "key");
    assert_eq!(trim_ascii_whitespace(""), "");
}

#[test]
fn a_paste_is_replaced_by_the_trimmed_insert_and_an_empty_one_inserts_nothing() {
    let mut edits = vec![TextEdit::Paste];
    substitute_paste_edits(&mut edits, Some("  sk-nano-abc\n"));
    assert_eq!(edits, vec![TextEdit::Insert("sk-nano-abc".into())]);

    let mut edits = vec![TextEdit::Paste];
    substitute_paste_edits(&mut edits, Some("   \n\t"));
    assert!(edits.is_empty(), "an all-whitespace paste inserts nothing");

    let mut edits = vec![
        TextEdit::Insert("x".into()),
        TextEdit::Paste,
        TextEdit::Backspace,
    ];
    substitute_paste_edits(&mut edits, Some("mid"));
    assert_eq!(
        edits,
        vec![
            TextEdit::Insert("x".into()),
            TextEdit::Insert("mid".into()),
            TextEdit::Backspace,
        ]
    );

    let mut edits = vec![TextEdit::Insert("x".into())];
    substitute_paste_edits(&mut edits, Some("ignored"));
    assert_eq!(
        edits,
        vec![TextEdit::Insert("x".into())],
        "an edit list with no paste is left alone"
    );
}

fn config_dir_with(dir: &Path) -> PathBuf {
    let config = dir.join("unmei");
    std::fs::create_dir_all(&config).unwrap();
    config
}

#[test]
fn a_missing_or_whitespace_only_file_is_not_set_and_writes_nothing() {
    for contents in [None, Some("   \n\t\n"), Some("")] {
        let root = temp_root();
        let config = config_dir_with(root.path());
        if let Some(contents) = contents {
            std::fs::write(credentials_path_in(&config), contents).unwrap();
        }
        let before = std::fs::read_dir(&config).unwrap().count();

        let read = read(Some(&config), None);
        assert_eq!(read.state.row, KeyRow::NotSet, "{contents:?}");
        assert!(read.warning.is_none(), "{contents:?} must not warn");
        assert!(read.usable_stored().is_none());
        assert_eq!(
            std::fs::read_dir(&config).unwrap().count(),
            before,
            "a read creates nothing"
        );
    }
}

#[test]
fn a_trailing_newline_and_surrounding_whitespace_are_trimmed() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let key = format!("sk-nano-{}", "a".repeat(60));
    std::fs::write(credentials_path_in(&config), format!("  {key}\n\n")).unwrap();

    let read = read(Some(&config), None);
    assert_eq!(
        read.state.row,
        KeyRow::Set {
            fingerprint: fingerprint(&key)
        }
    );
    assert_eq!(read.usable_stored(), Some(key.as_str()));
}

#[test]
fn an_internal_space_or_newline_fails_the_shape_check_and_keeps_the_bytes() {
    for value in ["sk-nano-abc def", "sk-nano-abc\ndef"] {
        let root = temp_root();
        let config = config_dir_with(root.path());
        let bytes = format!("{value}\n");
        std::fs::write(credentials_path_in(&config), &bytes).unwrap();

        let read = read(Some(&config), None);
        assert_eq!(read.state.row, KeyRow::Invalid, "{value:?}");
        assert!(read.warning.is_some(), "{value:?} warns");
        assert!(read.usable_stored().is_none());
        assert_eq!(
            std::fs::read_to_string(credentials_path_in(&config)).unwrap(),
            bytes,
            "the bytes are untouched"
        );
    }
}

#[test]
fn the_warning_never_quotes_the_value() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let secret = "sk-nano-this-is-a-secret-with-a space";
    std::fs::write(credentials_path_in(&config), secret).unwrap();

    let read = read(Some(&config), None);
    let warning = read.warning.expect("a shape failure warns");
    assert!(!warning.contains("secret"), "{warning}");
    assert!(!warning.contains("sk-or"), "{warning}");
}

#[test]
fn an_unreadable_file_is_not_set_warns_and_leaves_the_bytes() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    // A directory where the file should be: every platform's read fails.
    std::fs::create_dir(credentials_path_in(&config)).unwrap();

    let read = read(Some(&config), None);
    assert_eq!(read.state.row, KeyRow::NotSet);
    let warning = read.warning.expect("an IO failure warns");
    assert!(warning.contains("credentials"), "{warning}");
    assert!(
        credentials_path_in(&config).is_dir(),
        "the bytes (here a directory) are untouched"
    );
}

#[test]
fn a_missing_config_directory_warns_and_is_not_set() {
    let read = read(None, None);
    assert_eq!(read.state.row, KeyRow::NotSet);
    assert!(read.warning.is_some(), "an underivable directory degrades");
}

#[test]
fn an_environment_key_wins_reads_the_file_and_leaves_the_stored_bytes() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let stored = format!("sk-nano-{}", "b".repeat(60));
    std::fs::write(credentials_path_in(&config), &stored).unwrap();
    let bytes = std::fs::read(credentials_path_in(&config)).unwrap();

    let env = "sk-nano-0123456789abcdef";
    let read = read(Some(&config), Some(env));
    assert_eq!(
        read.state.row,
        KeyRow::FromEnvironment {
            fingerprint: fingerprint(env)
        }
    );
    assert!(
        read.usable_stored().is_none(),
        "no resolver may be built from the file while the variable wins"
    );
    assert_eq!(
        std::fs::read(credentials_path_in(&config)).unwrap(),
        bytes,
        "the stored bytes are untouched"
    );
}

#[test]
fn an_empty_or_whitespace_variable_is_unset_and_the_stored_key_is_used() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let stored = format!("sk-nano-{}", "c".repeat(60));
    std::fs::write(credentials_path_in(&config), &stored).unwrap();

    for env in ["", "   ", "\n"] {
        let read = read(Some(&config), Some(env));
        assert_eq!(
            read.state.row,
            KeyRow::Set {
                fingerprint: fingerprint(&stored)
            },
            "{env:?} is unset"
        );
        assert_eq!(read.usable_stored(), Some(stored.as_str()));
    }
}

struct FakeResolver;

impl DecisionResolver for FakeResolver {
    fn resolve<'a>(
        &'a self,
        _model: &'a str,
        _question_id: &'a str,
        _config: &'a DecisionConfig,
        _state: &'a HashMap<String, StateValue>,
    ) -> Pin<Box<dyn Future<Output = ResolvedDecision> + Send + 'a>> {
        Box::pin(std::future::ready(ResolvedDecision {
            action: "fake".to_string(),
            model: None,
            confidence: None,
            fallback_reason: None,
        }))
    }
}

#[test]
fn launch_resolution_is_env_then_stored_then_none() {
    let root = temp_root();
    let config = config_dir_with(root.path());

    let used = std::cell::RefCell::new(Vec::new());
    let launch = resolve_launch(Some(&config), None, |key| {
        used.borrow_mut().push(key.to_string());
        Arc::new(FakeResolver) as Arc<dyn DecisionResolver>
    });
    assert!(launch.resolver.is_none());
    assert!(used.borrow().is_empty());

    let stored = format!("sk-nano-{}", "d".repeat(60));
    write(&config, &stored).unwrap();
    let launch = resolve_launch(Some(&config), None, |key| {
        used.borrow_mut().push(key.to_string());
        Arc::new(FakeResolver) as Arc<dyn DecisionResolver>
    });
    assert!(launch.resolver.is_some());
    assert_eq!(used.borrow().as_slice(), [stored.as_str()]);

    let env = "sk-nano-env-wins-over-stored-0000";
    let launch = resolve_launch(Some(&config), Some(env), |key| {
        used.borrow_mut().push(key.to_string());
        Arc::new(FakeResolver) as Arc<dyn DecisionResolver>
    });
    assert!(launch.resolver.is_some());
    assert_eq!(used.borrow().last().map(String::as_str), Some(env));
}

#[test]
fn a_shape_invalid_stored_value_logs_once_and_builds_none() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    std::fs::write(credentials_path_in(&config), "not a real key").unwrap();

    let mut built = 0;
    let launch = resolve_launch(Some(&config), None, |_key| {
        built += 1;
        Arc::new(FakeResolver) as Arc<dyn DecisionResolver>
    });
    assert!(launch.resolver.is_none());
    assert_eq!(built, 0, "a known-bad key never builds a resolver");
    assert!(
        launch.warning.is_some(),
        "the shape failure is the one logged warning"
    );
}

#[test]
fn a_successful_write_creates_the_file_atomically_and_leaves_no_temp() {
    let root = temp_root();
    let config = root.path().join("unmei");
    let key = format!("sk-nano-{}", "e".repeat(60));

    write(&config, &key).unwrap();

    let path = credentials_path_in(&config);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), key);
    assert!(!temp_path(&path).exists(), "credentials.tmp is gone");
}

#[test]
fn a_stale_temp_is_removed_before_the_new_write() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let path = credentials_path_in(&config);
    std::fs::write(temp_path(&path), "stale leftover").unwrap();

    let key = format!("sk-nano-{}", "f".repeat(60));
    write(&config, &key).unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), key);
    assert!(!temp_path(&path).exists());
}

#[test]
fn a_failed_rename_removes_the_temp_and_leaves_no_partial_file() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let path = credentials_path_in(&config);
    // The target is a directory, so the rename cannot land.
    std::fs::create_dir(&path).unwrap();

    let error = write(&config, &format!("sk-nano-{}", "g".repeat(60))).unwrap_err();
    assert!(error.to_string().contains("credentials"), "{error}");
    assert!(
        !temp_path(&path).exists(),
        "the temp is removed best-effort"
    );
}

#[test]
fn a_failed_write_leaves_no_partial_file_and_keeps_the_row() {
    let root = temp_root();
    let config = config_dir_with(root.path());
    let path = credentials_path_in(&config);
    // The temp path is a directory, so the create fails before any bytes.
    std::fs::create_dir(temp_path(&path)).unwrap();

    let state = CredentialsState {
        config_dir: Some(config.clone()),
        path: Some(path.clone()),
        row: KeyRow::NotSet,
    };
    let mut notice = Notice::default();
    let mut hold = DefensiveHold::default();

    store(
        &state,
        &format!("sk-nano-{}", "h".repeat(60)),
        &mut FailureOutlets::untapped(&mut notice, &mut hold),
    );

    assert!(!path.exists(), "no partial credential file");
    assert_eq!(state.row, KeyRow::NotSet, "the row is left as it was");
    assert_eq!(state.path, Some(path), "and so is the path");
    assert!(notice.is_showing());
    assert_eq!(notice.text.as_deref(), Some("Could not save the key"));
    assert!(!hold.is_held());
}

#[test]
fn a_store_success_lands_the_file_and_leaves_the_row_to_the_commit_flow() {
    let root = temp_root();
    let config = root.path().join("unmei");
    let key = format!("sk-nano-{}", "z".repeat(60));
    let state = CredentialsState {
        config_dir: Some(config.clone()),
        path: None,
        row: KeyRow::NotSet,
    };
    let mut notice = Notice::default();
    let mut hold = DefensiveHold::default();

    store(
        &state,
        &key,
        &mut FailureOutlets::untapped(&mut notice, &mut hold),
    );

    assert!(!notice.is_showing(), "a success notices nothing");
    assert_eq!(
        std::fs::read_to_string(credentials_path_in(&config)).unwrap(),
        key
    );
    assert_eq!(
        state.row,
        KeyRow::NotSet,
        "the row transition is the commit flow's"
    );
}

#[test]
fn a_store_without_a_directory_reports_the_write_row() {
    let state = CredentialsState::default();
    let mut notice = Notice::default();
    let mut hold = DefensiveHold::default();

    store(
        &state,
        "sk-nano-0123456789abcdef",
        &mut FailureOutlets::untapped(&mut notice, &mut hold),
    );

    assert!(notice.is_showing());
    assert_eq!(notice.text.as_deref(), Some("Could not save the key"));
}

#[cfg(unix)]
#[test]
fn a_read_only_directory_fails_the_write_and_leaves_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let root = temp_root();
    let config = config_dir_with(root.path());
    let path = credentials_path_in(&config);
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = write(&config, &format!("sk-nano-{}", "j".repeat(60)));
    // Restore so the temp dir can be cleaned up.
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert!(result.is_err(), "a read-only directory fails the write");
    assert!(!path.exists(), "no partial file");
    assert!(!temp_path(&path).exists(), "no temp left behind");
}

#[cfg(unix)]
#[test]
fn unix_modes_are_private_from_the_first_byte() {
    use std::os::unix::fs::PermissionsExt;

    let root = temp_root();
    let config = root.path().join("unmei");
    write(&config, &format!("sk-nano-{}", "i".repeat(60))).unwrap();

    let dir_mode = std::fs::metadata(&config).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700, "the unmei/ directory is private");
    let file_mode = std::fs::metadata(credentials_path_in(&config))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(file_mode, 0o600, "the file is private");
}
