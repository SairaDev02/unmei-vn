//! The step half of the case grammar: every step form (spec §3). Kept apart
//! from `parse.rs` and `parse_expect.rs` so each file stays under the size
//! limit.

use super::model::{Click, Pick, Step};
use super::parse::{
    bare_at, manual_slot, parse_clock_duration, parse_f32, parse_load_target, parse_write_target,
    quoted_only, syntax, Token, MAX_ADVANCE_COUNT,
};
use super::parse_expect::parse_expect;
use super::rules;
use crate::finding::Finding;

pub(super) fn parse_step(
    verb: &str,
    rest: &[Token],
    file: &str,
    line: usize,
) -> Result<Step, Finding> {
    let step = match verb {
        "new-game" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "new-game"));
            }
            Step::NewGame
        }
        "continue" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "continue"));
            }
            Step::Continue
        }
        "advance" => {
            let count = match rest {
                [] => 1,
                [token] => bare_at(token, file, line)?
                    .parse::<u32>()
                    .map_err(|_| syntax(file, line, "advance takes a whole number"))?,
                _ => return Err(syntax(file, line, "advance [n]")),
            };
            if count > MAX_ADVANCE_COUNT {
                return Err(syntax(
                    file,
                    line,
                    format!("advance takes at most {MAX_ADVANCE_COUNT}"),
                ));
            }
            Step::Advance(count)
        }
        "pick" => Step::Pick(match rest {
            [Token::Quoted(text)] => Pick::Text(text.clone()),
            [Token::Bare(index)] => Pick::Index(
                index
                    .parse::<u32>()
                    .map_err(|_| syntax(file, line, "pick takes an index or a quoted text"))?,
            ),
            _ => return Err(syntax(file, line, "pick <n> or pick \"<text>\"")),
        }),
        "menu" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "menu"));
            }
            Step::Menu
        }
        "activate" => {
            let [id] = rest else {
                return Err(syntax(file, line, "activate <control>"));
            };
            Step::Activate(bare_at(id, file, line)?.to_string())
        }
        "save" => {
            let [slot] = rest else {
                return Err(syntax(file, line, "save <1-3>"));
            };
            Step::Save(manual_slot(bare_at(slot, file, line)?, file, line)?)
        }
        "load" => {
            let [slot] = rest else {
                return Err(syntax(file, line, "load <1-3|autosave>"));
            };
            Step::Load(parse_load_target(bare_at(slot, file, line)?, file, line)?)
        }
        "auto" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "auto"));
            }
            Step::Auto
        }
        "skip" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "skip"));
            }
            Step::Skip
        }
        "press" | "hold" | "release" => {
            let [key] = rest else {
                return Err(syntax(file, line, "press|hold|release <key>"));
            };
            let key = bare_at(key, file, line)?.to_string();
            match verb {
                "press" => Step::Press(key),
                "hold" => Step::Hold(key),
                _ => Step::Release(key),
            }
        }
        "type" => Step::Type(quoted_only(rest, file, line, "type \"<text>\"")?),
        "paste" => Step::Paste(quoted_only(rest, file, line, "paste \"<text>\"")?),
        "wait" => {
            let [duration] = rest else {
                return Err(syntax(file, line, "wait <duration>"));
            };
            Step::Wait(parse_clock_duration(
                bare_at(duration, file, line)?,
                file,
                line,
            )?)
        }
        "release-decision" => {
            let [point] = rest else {
                return Err(syntax(file, line, "release-decision <npc>.<question>"));
            };
            Step::ReleaseDecision(bare_at(point, file, line)?.to_string())
        }
        "release-key-check" => {
            if !rest.is_empty() {
                return Err(syntax(file, line, "release-key-check"));
            }
            Step::ReleaseKeyCheck
        }
        "unblock" => {
            let [target] = rest else {
                return Err(syntax(file, line, "unblock <target>"));
            };
            Step::Unblock(parse_write_target(
                bare_at(target, file, line)?,
                file,
                line,
            )?)
        }
        "frame" => match rest {
            [] => Step::Frame(None),
            [name] => Step::Frame(Some(bare_at(name, file, line)?.to_string())),
            _ => return Err(syntax(file, line, "frame [name]")),
        },
        "click" => match rest {
            [control] => Step::Click(Click::Control(bare_at(control, file, line)?.to_string())),
            [x, y] => Step::Click(Click::Position(
                parse_f32(bare_at(x, file, line)?, file, line)?,
                parse_f32(bare_at(y, file, line)?, file, line)?,
            )),
            _ => return Err(syntax(file, line, "click <control> or click <x> <y>")),
        },
        "expect" => Step::Expect(parse_expect(rest, file, line)?),
        _ => {
            return Err(Finding::at_line(
                file,
                line,
                rules::CASE_SYNTAX,
                format!("unknown verb `{verb}`"),
            ))
        }
    };
    Ok(step)
}
