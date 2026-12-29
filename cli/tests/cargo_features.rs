//! Oracle gate for `INV-02` (spec #391): the author CLI's normal dependency
//! graph carries neither `tokio-macros` nor tokio's `rt-multi-thread`/`macros`
//! features, and `unmei-engine` stays off the `network` feature.

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the cli crate sits under the workspace root")
        .to_path_buf()
}

fn normal_feature_tree() -> String {
    let output = Command::new(env!("CARGO"))
        .current_dir(workspace_root())
        .args([
            "tree",
            "--locked",
            "-p",
            "unmei",
            "-e",
            "normal",
            "--prefix",
            "none",
            "-f",
            "{p} FEATURES={f}",
        ])
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree exited with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("cargo tree stdout is UTF-8")
}

fn package_name(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

fn features(line: &str) -> Vec<&str> {
    let Some((_, rest)) = line.split_once(" FEATURES=") else {
        return Vec::new();
    };
    let rest = rest.strip_suffix(" (*)").unwrap_or(rest);
    rest.split(',')
        .map(str::trim)
        .filter(|feature| !feature.is_empty())
        .collect()
}

#[test]
fn tokio_macros_is_absent_from_the_normal_tree() {
    let tree = normal_feature_tree();
    let offending = tree
        .lines()
        .filter(|line| package_name(line) == "tokio-macros")
        .collect::<Vec<_>>();
    assert!(
        offending.is_empty(),
        "tokio-macros appears in `cargo tree --locked -p unmei -e normal`:\n{}",
        offending.join("\n"),
    );
}

#[test]
fn tokio_normal_features_exclude_multi_thread_and_macros() {
    let tree = normal_feature_tree();
    let offending = tree
        .lines()
        .filter(|line| package_name(line) == "tokio")
        .filter(|line| {
            let enabled = features(line);
            enabled.contains(&"rt-multi-thread") || enabled.contains(&"macros")
        })
        .collect::<Vec<_>>();
    assert!(
        offending.is_empty(),
        "tokio enables `rt-multi-thread` or `macros` in `unmei`'s normal tree:\n{}",
        offending.join("\n"),
    );
}

#[test]
fn unmei_engine_normal_features_exclude_network() {
    let tree = normal_feature_tree();
    let offending = tree
        .lines()
        .filter(|line| package_name(line) == "unmei-engine")
        .filter(|line| features(line).contains(&"network"))
        .collect::<Vec<_>>();
    assert!(
        offending.is_empty(),
        "unmei-engine enables `network` in `unmei`'s normal tree:\n{}",
        offending.join("\n"),
    );
}
