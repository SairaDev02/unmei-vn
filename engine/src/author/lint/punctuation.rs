//! The `punctuation` kind's forms (authoring-profile spec §3's forms table).
//!
//! Each setting names the one allowed form, and a line breaks the rule when it
//! uses another. `quotes` reads the double marks and `apostrophe` the single ones,
//! which they share with apostrophes, so a straight-typed contraction is no
//! quotation mark (spec §3's amendment).

/// The forms a `punctuation` rule forbids, one setting at a time (spec §3's
/// forms table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Punctuation {
    pub(super) ellipsis: Option<Ellipsis>,
    pub(super) dash: Option<Dash>,
    pub(super) quotes: Option<Mark>,
    pub(super) apostrophe: Option<Mark>,
}

impl Punctuation {
    /// The message for the first forbidden form the text uses, in the settings'
    /// table order, so a rule breaks a line once.
    pub(super) fn breaks(&self, text: &str) -> Option<String> {
        if let Some(setting) = self.ellipsis {
            if let Some(form) = setting.forbidden(text) {
                return Some(break_message("ellipsis", setting.name(), form));
            }
        }
        if let Some(setting) = self.dash {
            if let Some(form) = setting.forbidden(text) {
                return Some(break_message("dash", setting.name(), form));
            }
        }
        if let Some(setting) = self.quotes {
            if let Some(form) = forbidden_mark(setting, DOUBLE_MARKS, text) {
                return Some(break_message("quotes", setting.name(), form));
            }
        }
        if let Some(setting) = self.apostrophe {
            if let Some(form) = forbidden_mark(setting, SINGLE_MARKS, text) {
                return Some(break_message("apostrophe", setting.name(), form));
            }
        }
        None
    }

    /// The same rule as a prompt states it (spec §5): each setting names the one
    /// form it allows.
    pub(super) fn instruction(&self) -> String {
        let mut forms: Vec<&str> = Vec::new();
        if let Some(ellipsis) = self.ellipsis {
            forms.push(ellipsis.allows());
        }
        if let Some(dash) = self.dash {
            forms.push(dash.allows());
        }
        if let Some(quotes) = self.quotes {
            forms.push(quotes.quotation_marks());
        }
        if let Some(apostrophe) = self.apostrophe {
            forms.push(apostrophe.apostrophes());
        }
        format!(
            "Use exactly these forms: {}. Never use another form.",
            forms.join("; ")
        )
    }
}

fn break_message(setting: &str, allows: &str, form: &str) -> String {
    format!("the line uses `{form}`; the rule's `{setting}` setting is `{allows}`")
}

/// The ellipsis forms: the character, or a run of three or more full stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ellipsis {
    ThreeDots,
    Character,
}

impl Ellipsis {
    fn name(self) -> &'static str {
        match self {
            Ellipsis::ThreeDots => "three_dots",
            Ellipsis::Character => "character",
        }
    }

    /// The form this setting allows, as a prompt states it (spec §5).
    fn allows(self) -> &'static str {
        match self {
            Ellipsis::ThreeDots => "three full stops (`...`) for an ellipsis",
            Ellipsis::Character => "the `…` character for an ellipsis",
        }
    }

    /// The other form, which this setting forbids (spec §3).
    fn forbidden(self, text: &str) -> Option<&'static str> {
        match self {
            Ellipsis::ThreeDots => text.contains('…').then_some("…"),
            Ellipsis::Character => text.contains("...").then_some("..."),
        }
    }
}

/// The dash forms: an em dash, an en dash between spaces, or two hyphens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dash {
    Em,
    SpacedEn,
    DoubleHyphen,
}

/// Each dash form with the setting that allows it, in spec §3's table order.
const DASH_FORMS: [(&str, Dash); 3] = [
    ("—", Dash::Em),
    (" – ", Dash::SpacedEn),
    ("--", Dash::DoubleHyphen),
];

impl Dash {
    fn name(self) -> &'static str {
        match self {
            Dash::Em => "em",
            Dash::SpacedEn => "spaced_en",
            Dash::DoubleHyphen => "double_hyphen",
        }
    }

    /// The form this setting allows, as a prompt states it (spec §5).
    fn allows(self) -> &'static str {
        match self {
            Dash::Em => "an em dash (`—`) for a dash",
            Dash::SpacedEn => "a spaced en dash (` – `) for a dash",
            Dash::DoubleHyphen => "two hyphens (`--`) for a dash",
        }
    }

    /// The first of the other two forms the text uses (spec §3).
    fn forbidden(self, text: &str) -> Option<&'static str> {
        DASH_FORMS
            .iter()
            .find(|(form, allows)| *allows != self && text.contains(*form))
            .map(|(form, _)| *form)
    }
}

/// A quotation-mark setting. `quotes` reads it over the double marks and
/// `apostrophe` over the single ones, which they share with apostrophes
/// (spec §3's amendment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Straight,
    Curly,
}

/// The double quotation marks: the straight one and the two curly ones.
const DOUBLE_MARKS: (&str, [&str; 2]) = ("\"", ["“", "”"]);

/// The single quotation marks, which apostrophes share.
const SINGLE_MARKS: (&str, [&str; 2]) = ("'", ["’", "‘"]);

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Mark::Straight => "straight",
            Mark::Curly => "curly",
        }
    }

    /// This setting's double quotation marks, as a prompt states them (spec §5).
    fn quotation_marks(self) -> &'static str {
        match self {
            Mark::Straight => "straight double quotation marks (`\"`) for quotations",
            Mark::Curly => "curly double quotation marks (`“ ”`) for quotations",
        }
    }

    /// This setting's apostrophes, as a prompt states them (spec §5).
    fn apostrophes(self) -> &'static str {
        match self {
            Mark::Straight => "straight apostrophes (`'`)",
            Mark::Curly => "curly apostrophes (`’ ‘`)",
        }
    }
}

/// The first mark this setting forbids, which is the other setting's marks, in
/// the table's order.
fn forbidden_mark(
    setting: Mark,
    (straight, curly): (&'static str, [&'static str; 2]),
    text: &str,
) -> Option<&'static str> {
    match setting {
        Mark::Straight => curly.into_iter().find(|mark| text.contains(mark)),
        Mark::Curly => text.contains(straight).then_some(straight),
    }
}
