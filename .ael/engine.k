import ael
import ael.impl
import ael.ref

ael.Component("bevy") {
    external = True
    title = "Bevy runtime and windowing stack"
    statement = "External game engine, renderer, windowing, and audio crates reserved strictly for the player binary."
}

impl.Bind(ref.component("bevy")) {
    packages = [
        "bevy",
        "bevy_app",
        "bevy_ecs",
        "bevy_kira_audio",
        "bevy_render",
        "bevy_ui",
        "bevy_window",
        "winit",
    ]
}

ael.Component("unmei_engine") {
    runtime = "in_process_rust_crate"
    title = "Unmei headless content engine"
    statement = "Loads, validates, executes, persists, and resolves content packs without Bevy, rendering, windowing, or audio."
    description = "Shared content core consumed by both the unmei CLI and the unmei-play Bevy player."
    forbids = [
        ael.Forbid(ref.component("bevy")) {
            per = [ref.invariant("bevy_free_engine")]
            reason = "The CLI and player must execute identical pack rules without pulling Bevy or windowing crates."
        },
    ]
    preserves = [
        ref.invariant("bevy_free_engine"),
        ref.invariant("decision_fallback_posture"),
        ref.invariant("save_version_floor"),
        ref.invariant("plugin_folder_confinement"),
    ]
}

impl.Bind(ref.component("unmei_engine")) {
    owns = [
        impl.glob("engine/src/**", purpose = "Shared engine production modules"),
    ]
    code = [
        impl.symbol("load_pack", file = "engine/src/pack/mod.rs", purpose = "Whole-pack loader entry point"),
        impl.symbol("ScriptRunner", file = "engine/src/runner/mod.rs", purpose = "Headless dialogue execution stepper"),
        impl.symbol("SaveFile", file = "engine/src/save/mod.rs", purpose = "Versioned save-slot snapshot"),
        impl.symbol("DecisionResolver", file = "engine/src/decision/seam.rs", purpose = "Single runtime decision seam"),
        impl.symbol("resolve_or_fallback", file = "engine/src/decision/seam.rs", purpose = "One-shot resolution with authored fallback"),
    ]
}

ael.Invariant("bevy_free_engine") {
    category = "safety"
    title = "Bevy-free engine boundary"
    statement = "The unmei-engine crate imports no Bevy, rendering, windowing, or audio dependency across all features."
    description = "Tree-sitter checks direct imports via AEL; scripts/check-invariants.py --rules engine verifies the full locked Cargo dependency graph."
    scope = [ref.component("unmei_engine")]
}

impl.Bind(ref.invariant("bevy_free_engine")) {
    verified_by = [
        impl.file("scripts/check-invariants.py", purpose = "Transitive cargo tree Bevy-free gate"),
    ]
}

ael.Invariant("decision_fallback_posture") {
    category = "safety"
    title = "Player-first decision fallback"
    statement = "Runtime decision resolution executes one bounded call through DecisionResolver and falls back to the authored landing on failure."
    description = "Honors ADR 0008 and ADR 0009: no runtime retries and no hidden provider bypasses."
    scope = [ref.component("unmei_engine")]
}

impl.Bind(ref.invariant("decision_fallback_posture")) {
    verified_by = [
        impl.file("engine/tests/decision_matrix.rs", purpose = "Decision resolution and authored fallback matrix"),
    ]
}

ael.Invariant("save_version_floor") {
    category = "consistency"
    title = "Save slot version floor"
    statement = "Save persistence writes atomically and rejects version zero or versions newer than SAVE_VERSION."
    description = "Honors ADR 0006: exact-resume load semantics across sibling save slots."
    scope = [ref.component("unmei_engine")]
}

impl.Bind(ref.invariant("save_version_floor")) {
    verified_by = [
        impl.file("engine/src/save/tests/slots.rs", purpose = "Save slot atomic write and version floor tests"),
        impl.file("engine/src/save/tests/resume.rs", purpose = "Exact-resume save/load fidelity tests"),
    ]
}

ael.Invariant("plugin_folder_confinement") {
    category = "security"
    title = "Plugin folder path confinement"
    statement = "Pack plugin folders confine all referenced assets and RON files strictly within the pack root."
    description = "Shared confinement, cap, and RON reading across ui/, stage/, lang/, and author/ folders."
    scope = [ref.component("unmei_engine")]
}

impl.Bind(ref.invariant("plugin_folder_confinement")) {
    verified_by = [
        impl.file("engine/tests/pack_tests.rs", purpose = "Whole-pack loading and validation tests"),
        impl.file("engine/tests/ui_slots.rs", purpose = "UI plugin folder confinement and slot checks"),
    ]
}

ael.Decision("single_decision_seam") {
    title = "Single runtime decision seam"
    statement = "All runtime Decisions calls pass through DecisionResolver with NanoGPT as the one provider and no caching."
    rationale = "Keeps player latency bounded and predictable while isolating wire details from the script runner and Bevy systems (ADR 0008, ADR 0009, ADR 0015)."
    governs = [
        ref.component("unmei_engine"),
        ref.invariant("decision_fallback_posture"),
    ]
    rejected_alternatives = {
        multi_provider_abstraction = "Adds premature wire polymorphism and test surface when NanoGPT is the one supported provider (ADR 0015).",
        runtime_decision_retries = "Stalls player pacing on network failures instead of falling back cleanly to the authored landing (ADR 0008).",
        decision_response_cache = "Breaks dynamic state-dependent NPC judgment and hides live prompt behavior (docs/decisions-scale.md).",
    }
}
