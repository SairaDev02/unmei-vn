//! Oracle gate for `INV-01` (spec #391): the shipping player's dependency graph
//! stays inside the unique-crate budget and excludes the disabled 3D, audio,
//! gamepad, gizmo, animation, scene and state plugins.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

const TARGET_BUDGETS: [(&str, usize); 2] = [
    ("x86_64-pc-windows-msvc", 510),
    ("x86_64-unknown-linux-gnu", 555),
];

const FORBIDDEN_CRATES: [&str; 9] = [
    "bevy_pbr",
    "bevy_gltf",
    "bevy_audio",
    "rodio",
    "bevy_gilrs",
    "bevy_gizmos",
    "bevy_animation",
    "bevy_scene",
    "bevy_state",
];

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the app crate sits under the workspace root")
        .to_path_buf()
}

fn cargo_tree(target: &str) -> String {
    let output = Command::new(env!("CARGO"))
        .current_dir(workspace_root())
        .args([
            "tree",
            "--locked",
            "-p",
            "unmei-app",
            "--prefix",
            "none",
            "--target",
            target,
        ])
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree (--target {target}) exited with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("cargo tree stdout is UTF-8")
}

fn is_forbidden(name: &str) -> bool {
    FORBIDDEN_CRATES.iter().any(|banned| {
        name == *banned
            || name
                .strip_prefix(banned)
                .is_some_and(|rest| rest.starts_with('_'))
    })
}

#[test]
fn unmei_app_tree_stays_within_the_unique_crate_budget() {
    for (target, budget) in TARGET_BUDGETS {
        let tree = cargo_tree(target);
        let unique = tree.lines().collect::<BTreeSet<_>>();
        assert!(
            unique.len() <= budget,
            "cargo tree --locked -p unmei-app --target {target} holds {} unique lines, budget is {budget}",
            unique.len(),
        );
    }
}

#[test]
fn unmei_app_tree_excludes_forbidden_crates() {
    for (target, _) in TARGET_BUDGETS {
        let tree = cargo_tree(target);
        let offending = tree
            .lines()
            .filter(|line| line.split_whitespace().next().is_some_and(is_forbidden))
            .collect::<BTreeSet<_>>();
        assert!(
            offending.is_empty(),
            "forbidden crates in `cargo tree --locked -p unmei-app --target {target}`:\n{}",
            offending.into_iter().collect::<Vec<_>>().join("\n"),
        );
    }
}
