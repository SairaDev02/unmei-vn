//! Keiko: end-to-end testing from the player's side (spec §1, §8, §10).
//!
//! Each entry point replays a case on the headless shipping player in its own
//! sandbox, prints an observation and returns the run's exit code. The case
//! grammar and its static checks live in `unmei_engine::keiko`; this module is
//! everything that needs the player.

pub mod assert;
pub mod assets;
pub mod controls;
pub mod decide;
pub mod explore;
pub mod finding;
mod labels;
pub mod observe;
mod observe_text;
pub mod output;
pub mod preview;
pub mod render;
pub mod route;
pub mod sandbox;
pub mod sha256;
pub mod steps;
pub mod take;

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use unmei_engine::keiko::{parse_case, validate, Case, Facts, Finding, Location, StepLine};
use unmei_engine::Pack;

use crate::failure::PluginFailure;
use crate::launch::{Format, KeikoMode};

/// Run one Keiko mode. Returns the process exit code (spec §10.3).
pub fn run(mode: &KeikoMode, pack_root: &Path, keep: bool, format: Format) -> u8 {
    match mode {
        // The preview loads the pack itself: §9.3 wants the loader's own
        // findings in the check's shape, not Keiko's one summary of them.
        KeikoMode::Preview(args) => preview::run(args, pack_root, keep, format),
        KeikoMode::Take { ids, live } => with_pack(pack_root, format, |pack, failure| {
            let live = match live_client(*live) {
                Ok(live) => live,
                Err(message) => {
                    eprintln!("unmei-play: {message}");
                    return output::USAGE;
                }
            };
            take(pack_root, pack, ids, keep, format, None, live, failure)
        }),
        KeikoMode::Step { id, step } => with_pack(pack_root, format, |pack, failure| {
            append_step(pack_root, pack, id, step, keep, format, failure)
        }),
        // `--observe` reports one case with the same document as `--step`
        // (spec §10.1), not under "takes".
        KeikoMode::Observe { id } => with_pack(pack_root, format, |pack, failure| {
            observe_one(pack_root, pack, id, keep, format, failure)
        }),
        KeikoMode::Explore {
            budget,
            from,
            menus,
        } => with_pack(pack_root, format, |pack, failure| {
            explore(
                pack_root,
                pack,
                *budget,
                from.as_deref(),
                *menus,
                keep,
                format,
                failure,
            )
        }),
    }
}

/// Run one mode on the shared load, or report a pack that will not load as one
/// finding and fail. Every mode but the preview runs here.
///
/// The pack's look is judged once per run, through the boot's own function, and
/// every take the mode runs draws the reference plugin when it failed (ui-plugin
/// spec §10). A failed look never fails a take on its own: the pack plays, so its
/// cases pass (rule 17).
fn with_pack(
    pack_root: &Path,
    format: Format,
    run: impl FnOnce(&Pack, Option<&PluginFailure>) -> u8,
) -> u8 {
    let loaded = match unmei_engine::load_pack(pack_root) {
        Ok(loaded) => loaded,
        Err(errors) => {
            let detail = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            let finding = Finding::new(
                pack_root.display().to_string(),
                Location::File,
                unmei_engine::keiko::rules::CASE_REFERENCE,
                format!("pack: {detail}"),
            );
            if output::is_json(format) {
                println!(
                    "{}",
                    json!({ "findings": [output::finding_json(&finding)] })
                );
            } else {
                output::print_finding(&finding);
            }
            return output::FAIL;
        }
    };
    let failure = crate::layout::judge_pack(pack_root);
    run(&loaded.pack, failure.as_ref())
}

/// The `--observe` run: one case, reported as one document.
fn observe_one(
    pack_root: &Path,
    pack: &Pack,
    id: &str,
    keep: bool,
    format: Format,
    failure: Option<&PluginFailure>,
) -> u8 {
    let path = pack_root.join("tests").join(format!("{id}.keiko"));
    if !path.is_file() {
        eprintln!("unmei-play: no case `{id}` at {}", path.display());
        return output::FAIL;
    }
    announce_look(failure, format);
    let mut session = take::Session::new();
    let mut run = run_one(
        &mut session,
        pack_root,
        pack,
        id,
        &path,
        keep,
        None,
        None,
        1,
        failure.is_some(),
    );
    run.case = id.to_string();
    if output::is_json(format) {
        println!(
            "{}",
            json!({
                "result": if run.result.is_ok() { "pass" } else { "fail" },
                "failure": run.result.as_ref().err().map(output::finding_json),
                "observation": run.observation.to_json(),
                "plugin": plugin_json(failure),
            })
        );
    } else {
        output::print_case(&run);
    }
    if run.result.is_ok() {
        output::PASS
    } else {
        output::FAIL
    }
}

/// The `--take` run: every named case, or every case under `tests/`.
#[allow(clippy::too_many_arguments)]
fn take(
    pack_root: &Path,
    pack: &Pack,
    ids: &[String],
    keep: bool,
    format: Format,
    extra: Option<StepLine>,
    live: Option<take::Live>,
    failure: Option<&PluginFailure>,
) -> u8 {
    let files = match case_files(pack_root, ids) {
        Ok(files) => files,
        Err(message) => {
            eprintln!("unmei-play: {message}");
            return output::FAIL;
        }
    };
    if files.is_empty() {
        if !ids.is_empty() {
            eprintln!("unmei-play: no case named by the given ids");
            return output::FAIL;
        }
        println!("no cases under tests/");
        return output::PASS;
    }

    announce_look(failure, format);
    let mut runs = Vec::new();
    let mut session = take::Session::new();
    for (index, (id, path)) in files.into_iter().enumerate() {
        // Takes are numbered within the run, so each gets its own
        // `take-<n>` folder under one sandbox root (spec §4.2).
        let mut run = run_one(
            &mut session,
            pack_root,
            pack,
            &id,
            &path,
            keep,
            extra.as_ref(),
            live.clone(),
            index + 1,
            failure.is_some(),
        );
        run.case = id;
        if output::is_json(format) {
            runs.push(run);
        } else {
            output::print_case(&run);
            runs.push(run);
        }
    }
    if output::is_json(format) {
        let plugin = failure.map(|failure| failure.errors()).unwrap_or_default();
        println!("{}", output::takes_json(&runs, &plugin));
    }
    if runs.iter().all(|run| run.result.is_ok()) {
        output::PASS
    } else {
        output::FAIL
    }
}

/// Parse, validate and replay one case.
#[allow(clippy::too_many_arguments)]
fn run_one(
    session: &mut take::Session,
    pack_root: &Path,
    pack: &Pack,
    id: &str,
    path: &Path,
    keep: bool,
    extra: Option<&StepLine>,
    live: Option<take::Live>,
    take_index: usize,
    reference_look: bool,
) -> output::CaseRun {
    let case_file = format!("tests/{id}.keiko");
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            return invalid(id, format!("cannot read the case: {error}"));
        }
    };
    let mut case = match parse_case(&case_file, &text) {
        Ok(case) => case,
        Err(finding) => {
            return output::CaseRun {
                case: id.to_string(),
                result: Err(finding),
                observation: observe::empty(),
                live: false,
                kept: None,
            }
        }
    };
    if let Some(extra) = extra {
        case.steps.push(extra.clone());
    }
    let findings = validate_case(pack_root, pack, &case, &case_file);
    if !findings.is_empty() {
        return output::CaseRun {
            case: id.to_string(),
            result: Err(findings[0].clone()),
            observation: observe::empty(),
            live: false,
            kept: None,
        };
    }

    let result = session.run(take::TakeRequest {
        case: &case,
        case_file: case_file.clone(),
        original_pack: pack_root,
        pack,
        take_index,
        keep,
        live,
        frames: None,
        reference_look,
        layout: false,
        draw: false,
        sample: None,
        stage_background: None,
        stage_positions: None,
    });
    output::CaseRun {
        case: id.to_string(),
        result: result.outcome,
        observation: result.observation,
        live: result.live,
        kept: result.kept,
    }
}

/// A dropped look's errors as the `plugin` array each JSON document carries
/// (ui-plugin spec §10): the same findings the text form prints.
fn plugin_json(failure: Option<&PluginFailure>) -> Value {
    let findings = failure.map(|failure| failure.errors()).unwrap_or_default();
    Value::Array(findings.iter().map(output::finding_json).collect())
}

/// Report a dropped look once per run, before the cases (ui-plugin spec §10):
/// the findings that dropped it, then the consequence, because a PASS drawn from
/// the reference plugin is not evidence of the pack's own look. The JSON document
/// carries the same errors under `plugin`.
fn announce_look(failure: Option<&PluginFailure>, format: Format) {
    let Some(failure) = failure else {
        return;
    };
    if output::is_json(format) {
        return;
    }
    println!("plugin: the pack's look failed to load, so every take draws the reference plugin");
    for finding in failure.errors() {
        output::print_finding(&finding);
    }
}

fn invalid(id: &str, message: String) -> output::CaseRun {
    output::CaseRun {
        case: id.to_string(),
        result: Err(Finding::new(
            format!("tests/{id}.keiko"),
            Location::File,
            unmei_engine::keiko::rules::CASE_SYNTAX,
            message,
        )),
        observation: observe::empty(),
        live: false,
        kept: None,
    }
}

/// Every static check a case must pass before a take (spec §2.2, §10.2).
pub fn validate_case(pack_root: &Path, pack: &Pack, case: &Case, case_file: &str) -> Vec<Finding> {
    let settings = crate::settings::setting_keys();
    let keys = steps::key_names();
    let tests_dir = pack_root.join("tests");
    let facts = Facts {
        pack,
        settings_keys: &settings,
        key_names: &keys,
        tests_dir: Some(&tests_dir),
    };
    validate(case, case_file, &facts)
}

/// The case files a run names, as `(id, path)` pairs in byte order of their
/// relative paths (spec §1). The check asks for every case with no ids.
pub(crate) fn case_files(
    pack_root: &Path,
    ids: &[String],
) -> Result<Vec<(String, PathBuf)>, String> {
    let tests = pack_root.join("tests");
    if ids.is_empty() {
        let mut files = Vec::new();
        collect_cases(&tests, &tests, &mut files)?;
        files.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        return Ok(files);
    }
    let mut out = Vec::new();
    for id in ids {
        let path = tests.join(format!("{id}.keiko"));
        let text =
            std::fs::read_to_string(&path).map_err(|error| format!("case `{id}`: {error}"))?;
        let _ = text;
        out.push((id.clone(), path));
    }
    Ok(out)
}

fn collect_cases(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = entry.map_err(|error| format!("tests/: {error}"))?;
        let path = entry.path();
        if entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            collect_cases(root, &path, out)?;
            continue;
        }
        if path
            .extension()
            .is_none_or(|extension| extension != "keiko")
        {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let mut id = relative.to_string_lossy().replace('\\', "/");
        id.truncate(id.len().saturating_sub(".keiko".len()));
        out.push((id, path));
    }
    Ok(())
}

/// `--step ID STEP`: replay, apply, and append only when it passed (spec §8).
///
/// The candidate file is `existing + STEP`; it is parsed, validated and taken
/// exactly as a case would be, and written back only when the take passed. A
/// missing case starts as its version line, and a header is accepted only while
/// the case has no steps.
fn append_step(
    pack_root: &Path,
    pack: &Pack,
    id: &str,
    step: &str,
    keep: bool,
    format: Format,
    failure: Option<&PluginFailure>,
) -> u8 {
    let case_file = format!("tests/{id}.keiko");
    let path = pack_root.join(&case_file);
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            let finding = Finding::new(
                &case_file,
                Location::File,
                unmei_engine::keiko::rules::CASE_SYNTAX,
                format!("cannot read the case: {error}"),
            );
            output::print_finding(&finding);
            return output::FAIL;
        }
    };

    let mut candidate = existing.clone().unwrap_or_else(|| {
        format!(
            "keiko {}
",
            unmei_engine::keiko::CASE_VERSION
        )
    });
    if !candidate.ends_with(NEWLINE) {
        candidate.push(NEWLINE);
    }
    candidate.push_str(step);
    candidate.push(NEWLINE);

    let case = match parse_case(&case_file, &candidate) {
        Ok(case) => case,
        Err(finding) => {
            output::print_finding(&finding);
            return output::FAIL;
        }
    };
    if is_header_line(step) && existing_has_steps(&existing) {
        let finding = Finding::new(
            &case_file,
            Location::File,
            unmei_engine::keiko::rules::CASE_HEADER_ORDER,
            "a header line must come before the first step",
        );
        output::print_finding(&finding);
        return output::FAIL;
    }
    let findings = validate_case(pack_root, pack, &case, &case_file);
    if let Some(finding) = findings.first() {
        output::print_finding(finding);
        return output::FAIL;
    }

    announce_look(failure, format);
    let mut session = take::Session::new();
    let result = session.run(take::TakeRequest {
        case: &case,
        case_file: case_file.clone(),
        original_pack: pack_root,
        pack,
        take_index: 1,
        keep,
        live: None,
        frames: None,
        reference_look: failure.is_some(),
        layout: false,
        draw: false,
        sample: None,
        stage_background: None,
        stage_positions: None,
    });
    let run = output::CaseRun {
        case: id.to_string(),
        result: result.outcome,
        observation: result.observation,
        live: result.live,
        kept: result.kept,
    };
    if output::is_json(format) {
        println!(
            "{}",
            json!({
                "result": if run.result.is_ok() { "pass" } else { "fail" },
                "failure": run.result.as_ref().err().map(output::finding_json),
                "observation": run.observation.to_json(),
                "plugin": plugin_json(failure),
            })
        );
    } else {
        output::print_case(&run);
    }
    if run.result.is_err() {
        return output::FAIL;
    }
    // A pack with no `tests/` folder yet still accepts its first case (spec §8).
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            eprintln!("unmei-play: cannot create {}: {error}", parent.display());
            return output::FAIL;
        }
    }
    if let Err(error) = std::fs::write(&path, candidate) {
        eprintln!("unmei-play: cannot write {case_file}: {error}");
        return output::FAIL;
    }
    output::PASS
}

/// The one line ending the stepper adds.
const NEWLINE: char = '\n';

/// Whether the file already holds a step, so a header cannot be appended.
fn existing_has_steps(existing: &Option<String>) -> bool {
    existing
        .as_deref()
        .and_then(|text| parse_case("case", text).ok())
        .is_some_and(|case| !case.steps.is_empty())
}

fn is_header_line(step: &str) -> bool {
    let first = step.split_whitespace().next().unwrap_or_default();
    matches!(
        first,
        "decide" | "setting" | "fixture" | "fault" | "dev" | "start" | "state"
    )
}

/// `--explore`: the bounded walk (spec §9).
#[allow(clippy::too_many_arguments)]
fn explore(
    pack_root: &Path,
    pack: &Pack,
    budget: u32,
    from: Option<&str>,
    menus: bool,
    keep: bool,
    format: Format,
    failure: Option<&PluginFailure>,
) -> u8 {
    let reference_look = failure.is_some();
    let report = if menus {
        explore::menus::run(pack_root, pack, budget, from, keep, true, reference_look)
    } else {
        explore::run(pack_root, pack, budget, from, keep, reference_look)
    };
    announce_look(failure, format);
    if output::is_json(format) {
        let mut document = report.to_json();
        document["plugin"] = plugin_json(failure);
        println!("{document}");
    } else {
        report.print();
    }
    if report.findings.is_empty() {
        output::PASS
    } else {
        output::FAIL
    }
}

/// The live client, or the usage message that stops a live run with no key.
fn live_client(live: bool) -> Result<Option<take::Live>, String> {
    if !live {
        return Ok(None);
    }
    let key = std::env::var(crate::credentials::ENV_KEY)
        .ok()
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "--live needs {} in the environment; the credential file is never read",
                crate::credentials::ENV_KEY
            )
        })?;
    let endpoint = std::env::var(unmei_engine::decision::client::ENDPOINT_ENV)
        .unwrap_or_else(|_| unmei_engine::DEFAULT_ENDPOINT.to_string());
    Ok(Some(take::Live { key, endpoint }))
}

/// The landing action a `decide` header names, in the question's own terms.
pub fn landing_action(action: &str) -> String {
    action.to_string()
}

/// The question id the decision seam sees: the question alone.
pub fn question_of(point: &str) -> String {
    point
        .split_once('.')
        .map(|(_, question)| question.to_string())
        .unwrap_or_else(|| point.to_string())
}
