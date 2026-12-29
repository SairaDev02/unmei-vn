//! The look in force: the plugin the renderer draws, its shipped fonts and
//! images as asset handles, and its copy overrides (spec §11).
//!
//! Boot already loads the pack's `ui/` folder — [`load_pack`] carries the
//! outcome — so this module only chooses what to draw with. A pack with no
//! plugin, or one that failed, draws in the reference look; the reference plugin
//! is the embedded copy under `app/reference-plugin/`, loaded through the same
//! [`ui::load_from`] a pack's folder meets.
//!
//! Fonts and images are the one thing the engine hands over as bytes rather than
//! as a path: [`Source::read`] is the confined reader, and the handles are made
//! here so nothing downstream re-opens the folder.
//!
//! [`load_pack`]: unmei_engine::load_pack

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use unmei_engine::ui::{
    self, Component, DirSource, Node, PluginOutcome, Source, SpeakerStyle, UiPlugin,
};
use unmei_engine::Speakers;

use crate::core::PackPlugin;
use crate::language::LanguageCatalog;
use crate::reference_plugin;
use crate::{Runtime, RuntimeConfig};

use super::tree::Words;

/// The plugin a boot draws with, its fonts and images, and its copy overrides.
#[derive(Resource)]
pub(crate) struct UiLook {
    /// The plugin in force, which restyles some or all of the ten surfaces.
    plugin: UiPlugin,
    /// The reference look, whose tree stands in for every surface the plugin
    /// leaves alone (spec §11, rule 18).
    reference: Arc<UiPlugin>,
    fonts: BTreeMap<(String, u16), Handle<Font>>,
    images: BTreeMap<String, (Handle<Image>, Vec2)>,
    /// The surfaces the pack's own plugin draws. Empty when the pack ships no
    /// plugin, or a failed one, so the reference look standing in is never
    /// counted as the pack's.
    own: BTreeSet<String>,
    language: Option<Arc<LanguageCatalog>>,
    active_language: Option<String>,
}

impl UiLook {
    /// The resolved tree of `surface`: the plugin's own, or the reference look's
    /// for a surface the plugin does not restyle (spec §11, rule 18).
    pub(crate) fn surface(&self, surface: &str) -> Option<&Node> {
        self.plugin
            .surfaces
            .get(surface)
            .or_else(|| self.reference.surfaces.get(surface))
    }

    /// Whether the pack's own plugin draws `surface`, rather than the reference
    /// look standing in for it (spec §11, rule 18). The layout rules judge what
    /// a pack brings; the reference look is judged once, by its own test.
    pub(crate) fn owned(&self, surface: &str) -> bool {
        self.own.contains(surface)
    }

    /// The value of the colour token `name`: the plugin's own when it defines
    /// one, else the reference look's (spec §11, rule 18). Engine content the
    /// player mounts from a token takes the pack's palette, and the reference
    /// look stands in for a plugin that names no such token. `None` means
    /// neither look carries the token, so nothing names a colour to draw with.
    pub(crate) fn color(&self, name: &str) -> Option<Color> {
        self.plugin
            .tokens
            .colors
            .get(name)
            .or_else(|| self.reference.tokens.colors.get(name))
            .map(|color| Color::srgba(color.r, color.g, color.b, color.a))
    }

    /// How a choice's number displays: the plugin in force's own style (spec §5).
    pub(crate) fn numbering(&self) -> unmei_engine::ui::Numbering {
        self.plugin.manifest.numbering
    }

    /// The file the plugin in force declares for the interface event `event`,
    /// relative to its `ui/` folder (sounds and speaker style spec §2). A plugin
    /// that failed leaves no sound behind, exactly as it leaves no surface.
    pub(crate) fn sound(&self, event: &str) -> Option<&str> {
        self.plugin.manifest.sounds.get(event).map(String::as_str)
    }

    /// The style entry the speaker text resolves to through the engine's
    /// speaker match, or `None` when no entry names it (sounds and speaker
    /// style spec §4).
    pub(crate) fn speaker_style(
        &self,
        cast: &Speakers<'_>,
        speaker: &str,
    ) -> Option<&SpeakerStyle> {
        self.plugin
            .tokens
            .speakers
            .iter()
            .find_map(|(key, style)| cast.applies(key, speaker).then_some(style))
    }

    pub(crate) fn speaker_style_for(
        &self,
        npcs: &std::collections::HashMap<String, unmei_engine::content::Npc>,
        speaker: &str,
    ) -> Option<&SpeakerStyle> {
        if self.plugin.tokens.speakers.is_empty() {
            return None;
        }
        self.speaker_style(&Speakers::new(npcs), speaker)
    }

    /// Every `blip` file the plugin in force's `speakers` entries name, in key
    /// order and each once: the files its voice blips play (sounds and speaker
    /// style spec §6).
    pub(crate) fn blip_files(&self) -> impl Iterator<Item = &str> {
        let files: BTreeSet<&str> = self
            .plugin
            .tokens
            .speakers
            .values()
            .filter_map(|style| style.blip.as_deref())
            .collect();
        files.into_iter()
    }

    /// The resolved `components` token `name` of the plugin in force.
    pub(crate) fn component(&self, name: &str) -> Option<&Component> {
        self.plugin.tokens.components.get(name)
    }

    /// The shipped face `family` at `weight`, when the plugin ships one.
    pub(crate) fn shipped_face(&self, family: &str, weight: u16) -> Option<Handle<Font>> {
        self.fonts.get(&(family.to_string(), weight)).cloned()
    }

    /// The image `file` names and its own pixel size, when the plugin declares
    /// and ships it.
    pub(crate) fn image(&self, file: &str) -> Option<(Handle<Image>, Vec2)> {
        self.images.get(file).cloned()
    }

    /// Install the language catalog and active tag (language-pack spec §6).
    pub(crate) fn set_language(
        &mut self,
        language: Option<Arc<LanguageCatalog>>,
        active: Option<String>,
    ) {
        self.language = language;
        self.active_language = active;
    }

    pub(crate) fn active_language(&self) -> Option<&str> {
        self.active_language.as_deref()
    }

    pub(crate) fn catalog(&self) -> Option<&LanguageCatalog> {
        self.language.as_deref()
    }

    pub(crate) fn catalog_arc(&self) -> Option<Arc<LanguageCatalog>> {
        self.language.clone()
    }

    /// The words for the copy key `id` in the active language.
    pub(crate) fn copy(&self, id: &str) -> &str {
        if let Some(catalog) = self.language.as_deref() {
            return catalog.copy(self.active_language.as_deref(), id);
        }
        self.plugin
            .manifest
            .copy
            .get(id)
            .map(String::as_str)
            .unwrap_or_else(|| unmei_engine::copy::text(id))
    }

    /// The words `word` names, with each placeholder filled.
    pub(crate) fn words(&self, word: &Words) -> String {
        match word {
            Words::Text(words) => words.clone(),
            Words::Key { key, values } => {
                let values: Vec<(&str, &str)> = values
                    .iter()
                    .map(|(name, value)| (*name, value.as_str()))
                    .collect();
                unmei_engine::copy::fill(self.copy(key), &values)
            }
        }
    }

    pub(crate) fn language_label(&self) -> String {
        match self.language.as_deref() {
            Some(catalog) => catalog.label(self.active_language.as_deref()),
            None => self
                .active_language
                .clone()
                .unwrap_or_else(|| "en-US".to_string()),
        }
    }
}

/// Pick the look a boot draws with, and make its fonts and images, once.
///
/// It waits for the pack — a pack that failed to load shows the error screen and
/// never draws a surface, and the plugin outcome arrives with the load — and
/// runs until the resource is in place, so the frame a surface first draws on
/// already has its look.
///
/// A failed plugin is dropped whole (spec §10): never one surface from each
/// look. The boot's judgement reaches this through [`RuntimeConfig`], and a
/// preview take says so the same way through the config it was built with.
#[allow(
    clippy::too_many_arguments,
    reason = "the pack, plugin, config, language catalog, startup settings, fonts and images are distinct boot inputs"
)]
pub(crate) fn load_look(
    mut commands: Commands,
    runtime: Option<Res<Runtime>>,
    config: Option<Res<RuntimeConfig>>,
    pack: Option<Res<PackPlugin>>,
    languages: Option<Res<crate::language::PackLanguages>>,
    settings: Option<Res<crate::settings::SettingsState>>,
    fonts: Option<ResMut<Assets<Font>>>,
    images: Option<ResMut<Assets<Image>>>,
) {
    let (Some(runtime), Some(pack)) = (runtime, pack) else {
        return;
    };
    let dropped = config.is_some_and(|config| config.reference_look);
    let reference = embedded_reference();
    let (plugin, source) = if dropped {
        (
            reference.as_ref().clone(),
            Box::new(reference_plugin::source()) as Box<dyn Source>,
        )
    } else {
        choose(&runtime.pack_root, &pack.0)
    };
    let own = match &pack.0 {
        PluginOutcome::Loaded(plugin) if !dropped && runtime.pack_root.join("ui").is_dir() => {
            plugin.surfaces.keys().cloned().collect()
        }
        _ => BTreeSet::new(),
    };
    let mut shipped = BTreeMap::new();
    if let Some(mut assets) = fonts {
        shipped = shipped_fonts(&plugin, source.as_ref(), &mut assets);
    }
    let mut decoded = BTreeMap::new();
    if let Some(mut assets) = images {
        decoded = shipped_images(&plugin, source.as_ref(), &mut assets);
    }
    let catalog = languages
        .as_deref()
        .map(|languages| languages.catalog.clone());
    let active_language = catalog.as_ref().and_then(|catalog| {
        catalog.active_for(
            settings
                .as_deref()
                .and_then(|settings| settings.settings.play.language.as_deref()),
        )
    });
    commands.insert_resource(UiLook {
        plugin,
        reference,
        fonts: shipped,
        images: decoded,
        own,
        language: catalog,
        active_language,
    });
}

/// The plugin to draw with and the source its files come from: the pack's own
/// when it loaded one, else the embedded reference plugin (spec §11, rule 17).
fn choose(pack_root: &std::path::Path, pack: &PluginOutcome) -> (UiPlugin, Box<dyn Source>) {
    if let PluginOutcome::Loaded(plugin) = pack {
        if let Ok(source) = DirSource::open(&pack_root.join("ui")) {
            return (plugin.clone(), Box::new(source));
        }
    }
    reference()
}

/// The validated embedded reference plugin, parsed once per process.
pub(crate) fn embedded_reference() -> Arc<UiPlugin> {
    static REFERENCE: OnceLock<Arc<UiPlugin>> = OnceLock::new();
    REFERENCE
        .get_or_init(|| match ui::load_from(&reference_plugin::source()) {
            PluginOutcome::Loaded(plugin) => Arc::new(plugin),
            _ => unreachable!("the embedded reference plugin passes every rule"),
        })
        .clone()
}

/// The embedded reference plugin and the source its files come from.
fn reference() -> (UiPlugin, Box<dyn Source>) {
    (
        embedded_reference().as_ref().clone(),
        Box::new(reference_plugin::source()),
    )
}

/// Every declared font the plugin ships, as an asset handle. A file that cannot
/// be read or parsed leaves its face out; the renderer then draws that face with
/// an embedded one rather than panicking mid-frame.
fn shipped_fonts(
    plugin: &UiPlugin,
    source: &dyn Source,
    fonts: &mut Assets<Font>,
) -> BTreeMap<(String, u16), Handle<Font>> {
    let mut handles = BTreeMap::new();
    for declaration in &plugin.manifest.fonts {
        let face = (declaration.family.clone(), declaration.weight);
        match source.read(&declaration.file) {
            Ok(bytes) => {
                handles.insert(face, fonts.add(Font::from_bytes(bytes)));
            }
            Err(message) => warn!(
                "the plugin font `{}` is not drawn: {message}",
                declaration.file
            ),
        }
    }
    handles
}

/// Every image the plugin declares, as an asset handle, decoded from its bytes.
fn shipped_images(
    plugin: &UiPlugin,
    source: &dyn Source,
    images: &mut Assets<Image>,
) -> BTreeMap<String, (Handle<Image>, Vec2)> {
    let mut handles = BTreeMap::new();
    for declaration in &plugin.manifest.images {
        let bytes = match source.read(&declaration.file) {
            Ok(bytes) => bytes,
            Err(message) => {
                warn!(
                    "the plugin image `{}` is not drawn: {message}",
                    declaration.file
                );
                continue;
            }
        };
        match decode(&bytes) {
            Ok(image) => {
                let size = image.size_f32();
                handles.insert(declaration.file.clone(), (images.add(image), size));
            }
            Err(message) => warn!(
                "the plugin image `{}` is not drawn: {message}",
                declaration.file
            ),
        }
    }
    handles
}

/// One image file as a texture. The static pass admits PNG only (spec §11), so
/// a loaded plugin's images are PNG by the time they reach here; one this build
/// still cannot decode is logged and skipped rather than drawn as a wrong-size
/// texture.
fn decode(bytes: &[u8]) -> Result<Image, String> {
    Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::all(),
        true,
        ImageSampler::Default,
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|error| error.to_string())
}
