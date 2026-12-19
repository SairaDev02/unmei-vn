use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use unmei_engine::author::AuthorProfile;
use unmei_engine::Pack;

use super::{RunnerError, RunnerOutcome, Terminal};
use crate::gen::{self, TranslateInput, TranslateSession};
use crate::provider::AuthorChat;
use crate::terminal::{discarded, eof_discard, print_exhausted, printable, read_line};
use crate::translate::plan::{merge_meta, merge_scene};
use crate::translate::{self, DraftEntry, TranslatePlan};

pub struct TranslateCommand<'a, C: AuthorChat> {
    pub pack: &'a Pack,
    pub pack_root: &'a Path,
    pub profile: Option<&'a AuthorProfile>,
    pub tag: &'a str,
    pub scene_id: Option<&'a str>,
    pub all: bool,
    pub brief: Option<&'a str>,
    pub interactive: bool,
    pub dry_run: bool,
    pub client: &'a C,
    pub model: &'a str,
}

pub async fn run_translate<C: AuthorChat>(
    command: TranslateCommand<'_, C>,
    terminal: &mut Terminal<'_>,
) -> Result<RunnerOutcome, RunnerError> {
    let plan = match command.scene_id {
        Some(scene_id) => TranslatePlan::Scene(
            translate::plan_scene(
                command.pack,
                scene_id,
                command.tag,
                command.pack_root,
                command.all,
            )
            .map_err(RunnerError::Message)?,
        ),
        None => TranslatePlan::Meta(
            translate::plan_meta(command.pack, command.tag, command.pack_root, command.all)
                .map_err(RunnerError::Message)?,
        ),
    };
    if plan.targets().is_empty() {
        if plan.stale() > 0 && !command.interactive {
            return finish(&command, &plan, &BTreeMap::new(), None, 0, terminal);
        }
        writeln!(
            terminal.out,
            "Nothing to translate for {} — no missing entries.",
            target_label(&plan)
        )?;
        return Ok(RunnerOutcome::Completed);
    }
    if command.interactive {
        interactive(&command, &plan, terminal).await
    } else {
        one_shot(&command, &plan, terminal).await
    }
}

fn target_label(plan: &TranslatePlan) -> String {
    match plan {
        TranslatePlan::Scene(plan) => format!("scene `{}` into `{}`", plan.scene_id, plan.tag),
        TranslatePlan::Meta(plan) => format!("pack metadata into `{}`", plan.tag),
    }
}

async fn one_shot<C: AuthorChat>(
    command: &TranslateCommand<'_, C>,
    plan: &TranslatePlan,
    terminal: &mut Terminal<'_>,
) -> Result<RunnerOutcome, RunnerError> {
    let input = TranslateInput {
        pack: command.pack,
        pack_root: command.pack_root,
        profile: command.profile,
        tag: command.tag,
        scene_id: command.scene_id,
        entries: plan.targets(),
        previous: None,
        brief: command.brief,
        client: command.client,
        model: command.model,
    };
    let mut session = TranslateSession::new();
    let outcome = match gen::translate_with_session(&input, &mut session).await {
        Ok(outcome) => outcome,
        Err(gen::TranslateError::AttemptsExhausted {
            raw_outputs,
            errors,
        }) => {
            print_exhausted(&raw_outputs, &errors, terminal)?;
            return Err(RunnerError::TranslateExhausted);
        }
        Err(gen::TranslateError::Provider(error)) => {
            return Err(RunnerError::TranslateProvider(error));
        }
    };
    write!(
        terminal.out,
        "{}",
        printable(&preview(plan, &outcome.entries))
    )?;
    finish(
        command,
        plan,
        &outcome.entries,
        outcome.name.as_deref(),
        outcome.attempt,
        terminal,
    )
}

fn preview(plan: &TranslatePlan, accepted: &BTreeMap<DraftEntry, String>) -> String {
    let mut out = String::new();
    match plan {
        TranslatePlan::Scene(plan) => {
            let _ = writeln!(
                out,
                "--- translation of `{}` into {} ---",
                plan.scene_id, plan.tag
            );
        }
        TranslatePlan::Meta(plan) => {
            let _ = writeln!(
                out,
                "--- translation of pack metadata into {} ---",
                plan.tag
            );
        }
    }
    for entry in plan.targets() {
        if let Some(text) = accepted.get(entry) {
            let _ = writeln!(out, "{} => {}", entry.label(), text);
        }
    }
    out.push_str("--- end translation ---\n");
    out
}

fn finish<C: AuthorChat>(
    command: &TranslateCommand<'_, C>,
    plan: &TranslatePlan,
    accepted: &BTreeMap<DraftEntry, String>,
    name: Option<&str>,
    attempt: usize,
    terminal: &mut Terminal<'_>,
) -> Result<RunnerOutcome, RunnerError> {
    if command.dry_run {
        writeln!(terminal.out, "--dry-run: nothing written")?;
        return Ok(RunnerOutcome::Completed);
    }
    let path = write_plan(command, plan, accepted, name)?;
    if attempt > 0 {
        writeln!(
            terminal.out,
            "✔ Generated and validated: {} (attempt {attempt})",
            target_label(plan)
        )?;
    }
    writeln!(
        terminal.out,
        "  {} translation(s)",
        accepted
            .iter()
            .filter(|(entry, _)| plan.targets().contains(entry))
            .count()
    )?;
    writeln!(terminal.out, "Wrote {path}")?;
    Ok(RunnerOutcome::Completed)
}

fn write_plan<C: AuthorChat>(
    command: &TranslateCommand<'_, C>,
    plan: &TranslatePlan,
    accepted: &BTreeMap<DraftEntry, String>,
    name: Option<&str>,
) -> Result<String, RunnerError> {
    match plan {
        TranslatePlan::Scene(plan) => {
            let merged = merge_scene(plan, accepted);
            translate::files::write_scene_file(
                command.pack_root,
                &plan.tag,
                &plan.scene_id,
                &merged,
                plan.existing_text.as_deref(),
                !plan.lang_ron_exists,
            )
            .map_err(RunnerError::Message)
        }
        TranslatePlan::Meta(plan) => {
            let merged = merge_meta(plan, accepted, name, command.pack);
            translate::files::write_meta_file(
                command.pack_root,
                &plan.tag,
                &merged,
                plan.existing_text.as_deref(),
            )
            .map_err(RunnerError::Message)
        }
    }
}

async fn interactive<C: AuthorChat>(
    command: &TranslateCommand<'_, C>,
    plan: &TranslatePlan,
    terminal: &mut Terminal<'_>,
) -> Result<RunnerOutcome, RunnerError> {
    let batch_input = TranslateInput {
        pack: command.pack,
        pack_root: command.pack_root,
        profile: command.profile,
        tag: command.tag,
        scene_id: command.scene_id,
        entries: plan.targets(),
        previous: None,
        brief: command.brief,
        client: command.client,
        model: command.model,
    };
    let mut session = TranslateSession::new();
    let outcome = loop {
        match gen::translate_with_session(&batch_input, &mut session).await {
            Ok(outcome) => break outcome,
            Err(gen::TranslateError::AttemptsExhausted {
                raw_outputs,
                errors,
            }) => {
                print_exhausted(&raw_outputs, &errors, terminal)?;
                loop {
                    writeln!(
                        terminal.err,
                        "Give free-text feedback to regenerate, or 'discard' to write nothing:"
                    )?;
                    terminal.err.flush()?;
                    let Some(line) = read_line(terminal)? else {
                        return eof_discard(terminal);
                    };
                    let trimmed = line.trim();
                    if trimmed.eq_ignore_ascii_case("discard") {
                        return discarded(terminal);
                    }
                    if trimmed.eq_ignore_ascii_case("accept") {
                        writeln!(
                            terminal.err,
                            "nothing has passed validation to accept — give feedback to regenerate, or 'discard'"
                        )?;
                        continue;
                    }
                    if trimmed.is_empty() {
                        continue;
                    }
                    session.set_feedback(Some(trimmed.to_string()));
                    break;
                }
            }
            Err(gen::TranslateError::Provider(error)) => {
                return Err(RunnerError::TranslateProvider(error));
            }
        }
    };

    let mut accepted = outcome.entries;
    let total = plan.targets().len();
    let mut accept_rest = false;
    'walk: for (index, entry) in plan.targets().iter().enumerate() {
        let mut valid = accepted.contains_key(entry);
        let mut entry_session = TranslateSession::new();
        loop {
            if valid {
                let candidate = accepted.get(entry).cloned().unwrap_or_default();
                writeln!(
                    terminal.out,
                    "[{}/{}] {}\n  source: {:?}\n  translation: {}\nType 'accept', 'discard', free-text feedback, or 'accept-rest':",
                    index + 1,
                    total,
                    entry.label(),
                    entry.source_text(),
                    printable(&candidate)
                )?;
            } else {
                writeln!(
                    terminal.out,
                    "[{}/{}] {}\n  source: {:?}\nType free-text feedback to regenerate, or 'discard':",
                    index + 1,
                    total,
                    entry.label(),
                    entry.source_text()
                )?;
            }
            terminal.out.flush()?;
            let Some(line) = read_line(terminal)? else {
                return eof_discard(terminal);
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.eq_ignore_ascii_case("accept") {
                if !valid {
                    writeln!(
                        terminal.err,
                        "nothing has passed validation to accept — give feedback to regenerate, or 'discard'"
                    )?;
                    continue;
                }
                break;
            }
            if trimmed.eq_ignore_ascii_case("discard") {
                accepted.remove(entry);
                break;
            }
            if trimmed.eq_ignore_ascii_case("accept-rest") {
                if !valid {
                    accepted.remove(entry);
                }
                accept_rest = true;
                break;
            }
            let previous = accepted.get(entry).cloned();
            let single = [entry.clone()];
            let single_input = TranslateInput {
                pack: command.pack,
                pack_root: command.pack_root,
                profile: command.profile,
                tag: command.tag,
                scene_id: command.scene_id,
                entries: &single,
                previous: previous.as_deref(),
                brief: command.brief,
                client: command.client,
                model: command.model,
            };
            entry_session.set_feedback(Some(trimmed.to_string()));
            match gen::translate_with_session(&single_input, &mut entry_session).await {
                Ok(fresh) => {
                    if let Some(text) = fresh.entries.get(entry).cloned() {
                        accepted.insert(entry.clone(), text);
                        valid = true;
                    }
                }
                Err(gen::TranslateError::AttemptsExhausted {
                    raw_outputs,
                    errors,
                }) => {
                    print_exhausted(&raw_outputs, &errors, terminal)?;
                    accepted.remove(entry);
                    valid = false;
                }
                Err(gen::TranslateError::Provider(error)) => {
                    return Err(RunnerError::TranslateProvider(error));
                }
            }
        }
        if accept_rest {
            break 'walk;
        }
    }

    if accepted.is_empty() {
        return discarded(terminal);
    }
    if command.dry_run {
        writeln!(terminal.out, "--dry-run: nothing written")?;
        return Ok(RunnerOutcome::Completed);
    }
    let path = write_plan(command, plan, &accepted, outcome.name.as_deref())?;
    writeln!(
        terminal.out,
        "✔ Generated and validated: {} (attempt {})",
        target_label(plan),
        outcome.attempt
    )?;
    writeln!(
        terminal.out,
        "  {} translation(s)",
        accepted
            .iter()
            .filter(|(entry, _)| plan.targets().contains(entry))
            .count()
    )?;
    writeln!(terminal.out, "Wrote {path}")?;
    Ok(RunnerOutcome::Completed)
}
