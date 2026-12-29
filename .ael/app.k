import ael
import ael.impl
import ael.ref

ael.Component("unmei_app") {
    runtime = "in_process_rust_crate"
    title = "Unmei Bevy player"
    statement = "Runs the content engine as the windowed player unmei-play, owning rendering, audio, input, presentation, session transitions, credentials, and Decisions calls."
    description = "The Bevy player package with an internal library for the shipping schedule and Keiko modes. Published nowhere."
    uses = [
        ael.Use(ref.component("unmei_engine")) {
            purpose = "Executes scripts, loads packs, persists save slots, and resolves decisions through the shared engine core."
        },
        ael.Use(ref.component("bevy")) {
            purpose = "Provides the 2D/UI runtime, windowing, rendering, input, and Kira audio integration reserved for the player binary."
        },
    ]
    preserves = [
        ref.invariant("credentials_never_in_pack"),
        ref.invariant("session_transition_ownership"),
        ref.invariant("presentation_surface_owners"),
        ref.invariant("single_decision_apply_path"),
        ref.invariant("shipping_composition_shared_owner"),
        ref.invariant("keiko_reset_completeness"),
        ref.invariant("app_no_unused_bevy_3d_audio"),
    ]
}

impl.Bind(ref.component("unmei_app")) {
    owns = [
        impl.glob("app/src/**", purpose = "Player production modules"),
    ]
    code = [
        impl.file("app/src/composition.rs", purpose = "Shared shipping plugin selection owner"),
        impl.file("app/src/credentials.rs", purpose = "User-level credential file and key row state"),
        impl.file("app/src/session.rs", purpose = "Live-session entry and replacement recipe owner"),
        impl.file("app/src/presentation.rs", purpose = "Presentation assembly coordinator and rebuild transaction"),
        impl.file("app/src/core/decision.rs", purpose = "Single completed-decision apply path"),
        impl.file("app/src/keiko/take/session/reset.rs", purpose = "Keiko reset resource and entity tables"),
    ]
}

ael.Invariant("credentials_never_in_pack") {
    category = "security"
    title = "User-level credentials never enter a content pack"
    statement = "The player stores the NanoGPT key only in one user-level config file, never in a pack or beside it, and no error, warning, or row exposes the raw key."
    description = "Honors ADR 0010: the key is the whole trimmed file, NANOGPT_API_KEY overrides it, and the key row carries a fingerprint only."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("credentials_never_in_pack")) {
    verified_by = [
        impl.file("app/tests/credential_safety.rs", purpose = "Credential safety over requests and reported failures"),
        impl.file("app/src/tests/key_row.rs", purpose = "Decisions key row states and fingerprint handling"),
    ]
}

ael.Invariant("session_transition_ownership") {
    category = "safety"
    title = "Separate menu navigation and live-session transition ownership"
    statement = "The menu owns navigation while the session module owns every entry and replacement recipe; a refused or missing load mutates nothing, and every accepted replacement cancels pending and held decisions, resets skip and auto clocks, and requests one presentation replay."
    description = "Honors ADR 0012: callers receive outcomes and cannot recreate the coordinated session mutation at a call site."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("session_transition_ownership")) {
    verified_by = [
        impl.file("app/src/tests/save_slots.rs", purpose = "Slot load and replacement behavior across session transitions"),
        impl.file("app/src/tests/decisions.rs", purpose = "Decision cancellation and resume across session transitions"),
    ]
}

ael.Invariant("presentation_surface_owners") {
    category = "consistency"
    title = "One realization owner per presentation surface"
    statement = "A thin assembly coordinator owns the one menu-tree rebuild transaction, door dispatch, and focus repaint, while each presentation surface realizes its own state over shared assets and style."
    description = "Honors ADR 0013: play, title, overlay, settings_view, gallery, and timeline own their builders and syncs."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("presentation_surface_owners")) {
    verified_by = [
        impl.file("app/src/tests/overlay.rs", purpose = "Overlay menu-tree rebuild and focus behavior"),
        impl.file("app/src/tests/title.rs", purpose = "Title surface realization and door dispatch"),
        impl.file("app/src/tests/gallery_tree.rs", purpose = "Gallery surface realization"),
    ]
}

ael.Invariant("single_decision_apply_path") {
    category = "safety"
    title = "Single runtime decision apply path"
    statement = "Every completed decision answer is applied through one apply path; a model answer is an autosave write point, an authored fallback is not, and a label miss is a defensive hold."
    description = "Honors ADR 0008 and ADR 0009: one resolver seam, one bounded call, no runtime retries, and no hidden provider bypasses."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("single_decision_apply_path")) {
    verified_by = [
        impl.file("app/tests/live_decision.rs", purpose = "Live decision resolves through the async wait into the runner"),
        impl.file("app/tests/real_fallback.rs", purpose = "Real HTTP failure reaches the authored fallback through the headless app"),
    ]
}

ael.Invariant("shipping_composition_shared_owner") {
    category = "consistency"
    title = "Shared-owner shipping composition"
    statement = "The shipping binary and the strict schedule gate consume one shared plugin selection owner with no duplicated plugin list."
    description = "Preserves upstream plugin order and owns the production overrides and coverage-preserving headless delta."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("shipping_composition_shared_owner")) {
    verified_by = [
        impl.file("app/tests/shipping_schedule.rs", purpose = "Production schedule builds clean and runs frames under strict ambiguity detection"),
    ]
}

ael.Invariant("keiko_reset_completeness") {
    category = "consistency"
    title = "Keiko reset completeness"
    statement = "Every resource and entity kind a player start holds is listed in the Keiko reset tables and either reset or kept with a stated reason."
    description = "The reset lists cover player state so one take starts each case from a clean world."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("keiko_reset_completeness")) {
    verified_by = [
        impl.file("app/src/keiko/take/session/reset/tests.rs", purpose = "Every resource and entity kind in a player start is listed"),
        impl.file("app/tests/keiko_gate.rs", purpose = "Keiko take cases pass through repeated session resets"),
    ]
}

ael.Invariant("app_no_unused_bevy_3d_audio") {
    category = "consistency"
    title = "The player compiles no unused Bevy 3D or audio plugins"
    statement = "The shipping player enables only the Bevy 2D, UI, window, render, text, PNG, picking and platform features it uses, excludes the 3D and audio plugin crates from its dependency graph, stays within 510 unique cargo tree lines on x86_64-pc-windows-msvc and 555 on x86_64-unknown-linux-gnu for unmei-app, and keeps its plugin selection DefaultPlugins-derived."
    description = "Keeps the Bevy feature list explicit and minimal so the player carries no bevy_pbr, bevy_gltf, bevy_audio, rodio, bevy_gilrs, bevy_gizmos, bevy_animation, bevy_scene or bevy_state crate across supported Windows and Linux targets and drops at least 50 lines from the Windows 562-line baseline."
    scope = [ref.component("unmei_app")]
}

impl.Bind(ref.invariant("app_no_unused_bevy_3d_audio")) {
    verified_by = [
        impl.file("app/tests/cargo_features.rs", purpose = "Player dependency graph stays within its crate budget and excludes the 3D and audio crates"),
    ]
}

ael.Decision("menu_and_session_separate_owners") {
    title = "Menu navigation and live-session recipes have separate owners"
    statement = "Menu navigation, focus, and surface changes stay in the menu, while live-session entry and replacement recipes live in an app-owned session module behind borrowed operations."
    rationale = "The developer load shortcut needs the same coordinated replacement without a menu, and callers must not be able to cancel tasks or reset replay fields themselves (ADR 0012)."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("session_transition_ownership"),
    ]
    rejected_alternatives = {
        owned_session_aggregate = "Demands broad resource and Runtime migration plus coarser Bevy borrowing and change detection.",
        menu_effect_protocol = "An operation and completion round trip is unnecessary for the synchronous callers.",
    }
}

ael.Decision("one_presentation_surface_owner") {
    title = "One realization owner per presentation surface"
    statement = "Presentation is a thin assembly coordinator over one realization owner per surface, with derived presentation state kept by the owner that realizes it."
    rationale = "A single presentation module had no internal interface, while per-surface owners keep rebuild conditions and borrowing local (ADR 0013)."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("presentation_surface_owners"),
    ]
    rejected_alternatives = {
        single_presentation_aggregate = "Coarsens Bevy borrowing and change detection and hides per-surface rebuild conditions.",
        one_module_per_door = "Settings and Gallery are one implementation reached from two doors, so a module per door duplicates it.",
    }
}

ael.Decision("user_level_credential_file") {
    title = "The credential lives in one user-level file"
    statement = "The NanoGPT key is stored in one user-level plain-text file outside the pack, and environment NANOGPT_API_KEY overrides it without replacing the stored value."
    rationale = "A pack directory can be zipped and shared, so a working key beside it would travel with the pack (ADR 0010)."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("credentials_never_in_pack"),
    ]
    rejected_alternatives = {
        pack_adjacent_credential = "A key beside the pack is shared when the pack is zipped or copied.",
        environment_only_key = "Requiring an environment variable on every launch makes the settings key row impossible.",
    }
}

ael.Decision("single_decision_apply_path") {
    title = "One runtime decision apply path"
    statement = "A parked decision resolves through one narrow resolver seam and lands through one apply path, with authored fallback and no retry."
    rationale = "Player-first failure posture and bounded latency require one classification and application point (ADR 0008, ADR 0009)."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("single_decision_apply_path"),
    ]
    rejected_alternatives = {
        per_site_apply_paths = "Multiple apply paths duplicate autosave and defensive-hold rules and drift apart.",
        runtime_decision_retries = "Retries stall player pacing on network failures instead of falling back cleanly.",
    }
}

ael.Decision("shared_shipping_composition") {
    title = "One shared shipping composition owner"
    statement = "The binary and the strict schedule gate share one DefaultPlugins-derived owner for selection and configuration."
    rationale = "A duplicated plugin list lets the tested schedule differ from the shipped one, hiding cycles and ordering defects."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("shipping_composition_shared_owner"),
    ]
    rejected_alternatives = {
        duplicated_plugin_lists = "The gate would test a schedule the shipping binary never builds.",
        schedule_test_only = "Testing a separately assembled app misses production plugin overrides and startup ordering.",
    }
}

ael.Decision("app_minimal_bevy_features") {
    title = "Explicit minimal Bevy feature set for the player"
    statement = "The player builds Bevy with default-features = false and names the 2D, UI, window, render, text, PNG, picking and platform features it uses, while Selection::upstream() stays DefaultPlugins.build()-derived."
    rationale = "Default Bevy features compile and run 3D, Bevy audio, gamepad, gizmo, animation, scene and state plugins the player never uses; an explicit list keeps the graph auditable while preserving the shared composition owner."
    governs = [
        ref.component("unmei_app"),
        ref.invariant("app_no_unused_bevy_3d_audio"),
    ]
    rejected_alternatives = {
        bevy_default_features = "Default features pull bevy_pbr, bevy_gltf, bevy_audio, rodio, bevy_gilrs, bevy_gizmos, bevy_animation, bevy_scene and bevy_state into the player.",
        disable_only_at_runtime = "Disabling plugins at runtime leaves their crates and systems compiled into the binary.",
    }
}
