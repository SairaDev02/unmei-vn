//! The manifest's copy overrides against the copy table (spec §5): a key the
//! table holds, a value that keeps the key's placeholders, and the §7 cap on one
//! override.
//!
//! The placeholder scan mirrors [`crate::copy::render`], the one reader of a
//! placeholder: one `{` at a time up to the next `}`, so a `{` no `}` closes is
//! text. A value may move a placeholder within its sentence; what it may not do
//! is drop one the key declares or name one the key does not, because the engine
//! fills a key's declared placeholders and the rest would reach the screen.

use crate::copy::{self, OverrideRules};
use crate::finding::{rules, Finding};

use super::caps::MAX_COPY_CHARS;
use super::manifest::{self, Manifest};
use super::FOLDER;

/// Judge every override the manifest holds.
pub(super) fn check(manifest: &Manifest, findings: &mut Vec<Finding>) {
    copy::check_overrides(
        &FOLDER.display(manifest::FILE),
        &manifest.copy,
        &OverrideRules {
            unknown: rules::UI_COPY_UNKNOWN,
            cap: rules::UI_CAP,
            placeholder: rules::UI_COPY_PLACEHOLDER,
            max_chars: MAX_COPY_CHARS,
            strict: false,
        },
        findings,
    );
}
