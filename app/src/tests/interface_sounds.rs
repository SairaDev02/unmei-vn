//! The sounds the interface events ask for: the plugin's own per event, the
//! pack's reference select sound for an unset pick, silence for every other
//! unset event, one sound per event with a repeat replacing it, and nothing at
//! all while text skip runs.
//!
//! `docs/ui-sounds-speaker-style-spec.md` §14 rules 1 (sound half), 4 and 5 make
//! that list the contract, so these tests read the requests
//! [`play_interface_sound`] issues instead of what a device emits — the same
//! reason the interface-event tests read the events rather than the draw.

use super::interface_events::pack_with_choice;
use super::*;
use crate::presentation::play::{
    play_interface_sound, resolve_interface_sounds, InterfaceSoundRequests, InterfaceSounds,
    SoundRequest,
};

/// A sound file's bytes as the plugin's own check reads them: an Ogg capture
/// pattern and a whole Vorbis identification header as the first page's only
/// packet (spec §3). These tests read requests rather than playback, so the file
/// only has to be one the check accepts — the one fixture a test can write
/// without shipping audio, which the repository holds none of.
const IDENTIFICATION_HEADER: [u8; 58] = {
    let mut bytes = [0_u8; 58];
    bytes[0] = b'O';
    bytes[1] = b'g';
    bytes[2] = b'g';
    bytes[3] = b'S';
    bytes[26] = 1;
    bytes[27] = 30;
    bytes[28] = 1;
    bytes[29] = b'v';
    bytes[30] = b'o';
    bytes[31] = b'r';
    bytes[32] = b'b';
    bytes[33] = b'i';
    bytes[34] = b's';
    bytes
};

/// Write the plugin `pack` loads with: a manifest declaring `sounds`, and one
/// file per declared event.
fn write_plugin_with_sounds(pack: &Path, sounds: &[(&str, &str)]) {
    let ui = pack.join("ui");
    for (_, file) in sounds {
        let target = ui.join(file);
        std::fs::create_dir_all(target.parent().expect("a sound has a folder")).unwrap();
        std::fs::write(target, IDENTIFICATION_HEADER).unwrap();
    }
    let declared: Vec<String> = sounds
        .iter()
        .map(|(event, file)| format!("        \"{event}\": \"{file}\","))
        .collect();
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(
        ui.join("plugin.ron"),
        format!(
            "(\n    format_version: 1,\n    name: \"Sounds\",\n    sounds: {{\n{}\n    }},\n)\n",
            declared.join("\n")
        ),
    )
    .unwrap();
}

/// The boot resolution and the playback system, with the conditions the play
/// surface registers them under.
trait InterfaceSoundsApp {
    /// Add both systems, ordered after the core frame so a frame's events are the
    /// sounds it asks for. Nothing runs them; the caller's updates do.
    fn with_interface_sounds(self) -> App;
}

impl InterfaceSoundsApp for App {
    fn with_interface_sounds(mut self) -> App {
        self.init_resource::<InterfaceSoundRequests>().add_systems(
            Update,
            (
                resolve_interface_sounds
                    .run_if(resource_exists::<Runtime>)
                    .run_if(not(resource_exists::<InterfaceSounds>)),
                play_interface_sound,
            )
                .chain()
                .after(crate::RuntimeCoreSet),
        );
        self
    }
}

/// The pack's root, with the plugin `sounds` written into its `ui/` folder.
fn pack_with_plugin(pack: &tempfile::TempDir, sounds: &[(&str, &str)]) -> PathBuf {
    let root = pack.path().join("pack");
    write_plugin_with_sounds(&root, sounds);
    root
}

/// A play app over a pack root that already holds its plugin, with the look and
/// the sounds resolved before the test drives it.
fn sounds_app_at(root: PathBuf) -> App {
    let mut app = app_for_pack(root).with_interface_sounds();
    app.update();
    app.update();
    app
}

/// [`sounds_app_at`] over a pack whose plugin declares `sounds`.
fn sounds_app(pack: &tempfile::TempDir, sounds: &[(&str, &str)]) -> App {
    sounds_app_at(pack_with_plugin(pack, sounds))
}

/// The sound requests issued since the last take, in order.
fn sound_requests(app: &mut App) -> Vec<SoundRequest> {
    std::mem::take(&mut app.world_mut().resource_mut::<InterfaceSoundRequests>().0)
}

/// Drive the choice pack to its options, with the events and sounds of the
/// journey taken.
fn at_choice(app: &mut App) {
    take_interface_events(app);
    sound_requests(app);
    press_and_update(app, KeyCode::Space);
    assert!(matches!(wait(app), Some(Wait::Choice { .. })));
    take_interface_events(app);
    sound_requests(app);
    app.update();
    take_interface_events(app);
    sound_requests(app);
}

#[test]
fn a_plugins_sound_is_requested_for_its_event() {
    let pack = pack_with_choice();
    let mut app = sounds_app(&pack, &[("choice.pick", "sfx/pick.ogg")]);
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    assert!(
        matches!(wait(&app), Some(Wait::Say { text, .. }) if text == "one."),
        "the pick landed in its own line, found {:?}",
        wait(&app)
    );
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::ChoicePick,
            file: "sfx/pick.ogg".to_string(),
            replaced: false,
        }],
        "a pick plays the plugin's own sound, not the pack's"
    );
}

#[test]
fn every_event_name_is_one_of_the_engines_eleven() {
    let named: Vec<&str> = InterfaceEvent::ALL
        .iter()
        .map(|event| {
            event
                .name()
                .expect("a manifest event names its `sounds` key")
        })
        .collect();
    assert_eq!(
        named,
        unmei_engine::ui::EVENTS,
        "the player's events name the engine's eleven keys, in the engine's own order (spec §1, §2)"
    );
    assert_eq!(
        InterfaceEvent::VoiceBlip.name(),
        None,
        "a voice blip is the speaker entry's `blip`, never a `sounds` key"
    );
}

#[test]
fn the_titles_walk_asks_for_its_sound() {
    let pack = pack_with_choice();
    let root = pack_with_plugin(&pack, &[("focus.move", "sfx/tick.ogg")]);
    let mut app = boot_app_unstarted(root, None).with_interface_sounds();
    app.update();
    app.update();
    assert_eq!(menu(&app).focus, MenuFocus::TitleNewGame);
    sound_requests(&mut app);

    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::TitleSettings);
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::FocusMove,
            file: "sfx/tick.ogg".to_string(),
            replaced: false,
        }],
        "the title's walk sounds like every other surface's"
    );
}

#[test]
fn an_unset_pick_keeps_the_packs_select_sound() {
    let pack = pack_with_choice();
    let mut app = sounds_app(&pack, &[("focus.move", "sfx/tick.ogg")]);
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::ChoicePick,
            file: "audio/sfx_select.ogg".to_string(),
            replaced: false,
        }],
        "a pick the plugin leaves unset keeps the reference default"
    );
}

#[test]
fn an_unset_event_asks_for_no_sound() {
    let pack = pack_with_choice();
    let mut app = sounds_app(&pack, &[("choice.pick", "sfx/pick.ogg")]);
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(1));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::FocusMove],
        "the walk is a focus move"
    );
    assert_eq!(
        sound_requests(&mut app),
        vec![],
        "an event the plugin leaves unset is silent"
    );
}

#[test]
fn a_repeat_replaces_while_two_events_overlap() {
    let pack = pack_with_choice();
    let mut app = sounds_app(
        &pack,
        &[
            ("focus.move", "sfx/tick.ogg"),
            ("choice.pick", "sfx/pick.ogg"),
        ],
    );
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::ArrowUp);
    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        sound_requests(&mut app),
        vec![
            SoundRequest {
                event: InterfaceEvent::FocusMove,
                file: "sfx/tick.ogg".to_string(),
                replaced: false,
            },
            SoundRequest {
                event: InterfaceEvent::FocusMove,
                file: "sfx/tick.ogg".to_string(),
                replaced: true,
            },
            SoundRequest {
                event: InterfaceEvent::ChoicePick,
                file: "sfx/pick.ogg".to_string(),
                replaced: false,
            },
        ],
        "the second walk replaces the first tick, and the pick sounds beside it"
    );
}

#[test]
fn a_plugin_with_no_sounds_sounds_as_today() {
    let pack = pack_with_choice();
    let root = pack.path().join("pack");
    std::fs::create_dir_all(root.join("ui")).unwrap();
    std::fs::write(
        root.join("ui/plugin.ron"),
        "(\n    format_version: 1,\n    name: \"Plain\",\n)\n",
    )
    .unwrap();
    let mut app = sounds_app_at(root);
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::ChoicePick,
            file: "audio/sfx_select.ogg".to_string(),
            replaced: false,
        }],
        "a pick is still the only sound a plugin without a `sounds` map adds"
    );
}

#[test]
fn a_skip_advance_asks_for_no_sound() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    write_plugin_with_sounds(&root, &[("line.advance", "sfx/advance.ogg")]);
    let mut app = sounds_app_at(root);
    let start = wait(&app);
    assert!(start.is_some());
    sound_requests(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::LineAdvance,
            file: "sfx/advance.ogg".to_string(),
            replaced: false,
        }],
        "a press that advances the say-line plays the plugin's sound"
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ControlLeft);
    tick_update(&mut app);
    advance_time(&mut app, 0.05);
    tick_update(&mut app);

    assert_ne!(wait(&app), start, "skip advanced the say-line");
    assert_eq!(
        sound_requests(&mut app),
        vec![],
        "a skip advance plays nothing (spec §14 rule 3)"
    );
}

#[test]
fn an_unreadable_plugin_sound_reports_row_6_once() {
    crate::failure::captures::install();
    crate::failure::captures::take();
    let pack = pack_with_choice();
    let root = pack.path().join("pack");
    write_plugin_with_sounds(&root, &[("choice.pick", "sfx/pick.ogg")]);
    let mut app = boot_app_unstarted(root.clone(), None).with_interface_sounds();
    app.insert_resource(Assets::<bevy_kira_audio::AudioSource>::default());
    force_single_threaded(&mut app);
    app.update();
    std::fs::remove_file(root.join("ui/sfx/pick.ogg")).expect("the sound the plugin declares");
    app.update();
    enter_play(&mut app);
    at_choice(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    let records = failure_lines();
    assert_eq!(
        records.len(),
        1,
        "one warn for the sound the folder no longer holds: {records:?}"
    );
    assert_eq!(records[0].0, log::Level::Warn);
    assert!(
        records[0].2.contains("ui/sfx/pick.ogg"),
        "the line names the file: {:?}",
        records[0].2
    );
    assert_eq!(
        sound_requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::ChoicePick,
            file: "sfx/pick.ogg".to_string(),
            replaced: false,
        }],
        "the event still asks for its sound"
    );
}

#[test]
fn default_play_app_does_not_buffer_interface_sound_requests() {
    let pack = pack_with_choice();
    let root = pack_with_plugin(&pack, &[("choice.pick", "sfx/pick.ogg")]);
    let mut app = app_for_pack(root);
    app.add_systems(
        Update,
        (
            resolve_interface_sounds
                .run_if(resource_exists::<Runtime>)
                .run_if(not(resource_exists::<InterfaceSounds>)),
            play_interface_sound,
        )
            .chain()
            .after(crate::RuntimeCoreSet),
    );
    app.update();
    app.update();
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);

    assert!(
        app.world()
            .get_resource::<InterfaceSoundRequests>()
            .is_none(),
        "default play composition must not install or accumulate test-only sound request records"
    );
}
