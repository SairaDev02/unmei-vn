use std::collections::BTreeMap;

use crate::lang::{LanguagePack, LanguageTag};

use super::{builtin_text, fill, key};

/// Resolves a copy key for the active language under L2's precedence.
pub struct CopyResolver<'a> {
    source_language: &'a str,
    plugin_copy: Option<&'a BTreeMap<String, String>>,
    languages: Option<&'a BTreeMap<LanguageTag, LanguagePack>>,
}

impl<'a> CopyResolver<'a> {
    /// Build a resolver from the pack's source language, the loaded UI
    /// plugin's copy overrides, and the loaded `lang/<tag>/` translations.
    pub fn new(
        source_language: &'a str,
        plugin_copy: Option<&'a BTreeMap<String, String>>,
        languages: Option<&'a BTreeMap<LanguageTag, LanguagePack>>,
    ) -> CopyResolver<'a> {
        CopyResolver {
            source_language,
            plugin_copy,
            languages,
        }
    }

    /// The text for `id` under `active`: `None` or the source tag is the
    /// source language, where a UI plugin override wins; any other tag is a
    /// translation, where its `lang.ron` override wins and UI plugin overrides
    /// never apply. Both fall through the built-in tables to `en-US`.
    ///
    /// # Panics
    ///
    /// Panics on an id the copy table does not hold.
    pub fn text(&self, active: Option<&str>, id: &str) -> &'a str {
        if key(id).is_none() {
            panic!("unknown copy key: {id}");
        }
        let source = match active {
            None => true,
            Some(tag) => tag == self.source_language,
        };
        if source {
            if let Some(text) = self.plugin_copy.and_then(|copy| copy.get(id)) {
                return text;
            }
            return self.builtin(self.source_language, id);
        }
        let tag = active.unwrap_or(self.source_language);
        if let Some(text) = self
            .languages
            .and_then(|languages| languages.get(tag))
            .and_then(|language| language.copy.get(id))
        {
            return text;
        }
        self.builtin(tag, id)
    }

    /// [`Self::text`] with each placeholder `values` supplies filled in.
    pub fn render(&self, active: Option<&str>, id: &str, values: &[(&str, &str)]) -> String {
        fill(self.text(active, id), values)
    }

    fn builtin(&self, tag: &str, id: &str) -> &'a str {
        builtin_text(tag, id).unwrap_or_else(|| panic!("unknown copy key: {id}"))
    }
}
