import ael
import ael.impl
import ael.ref

ael.Component("unmei_cli") {
    runtime = "in_process_rust_crate"
    title = "Unmei authoring CLI"
    statement = "Generates and splices authoring candidates into one file of a content pack and reports categorical terminal diagnostics."
    description = "The unmei authoring package: binary unmei over an internal implementation-detail library. Ships no Bevy runtime."
    uses = [
        ael.Use(ref.component("unmei_engine")) {
            purpose = "Loads, validates, and splices packs through the shared engine loader and parser."
        },
    ]
    forbids = [
        ael.Forbid(ref.component("bevy")) {
            per = [ref.invariant("cli_ron_pack_json_boundary")]
            reason = "The authoring CLI is a terminal program and must run pack rules without pulling Bevy, rendering, windowing, or audio crates."
        },
    ]
    preserves = [
        ref.invariant("cli_ron_pack_json_boundary"),
        ref.invariant("cli_categorical_diagnostics_credential_mask"),
        ref.invariant("cli_nanogpt_single_provider"),
        ref.invariant("confined_authoring_target"),
        ref.invariant("staged_validation_atomic_write"),
        ref.invariant("cli_internal_library_surface"),
    ]
}

impl.Bind(ref.component("unmei_cli")) {
    owns = [
        impl.glob("cli/src/**", purpose = "Authoring CLI production modules"),
    ]
    code = [
        impl.symbol("write_atomic", file = "cli/src/splice.rs", purpose = "Temp-file plus rename single-file write"),
        impl.symbol("apply_candidate", file = "cli/src/splice.rs", purpose = "Comment-preserving RON splice of one decision config"),
        impl.symbol("runs", file = "cli/src/draft.rs", purpose = "Addressable say-line run listing"),
        impl.file("cli/src/mask.rs", purpose = "Exact-literal terminal credential mask"),
        impl.file("cli/src/target.rs", purpose = "Checked authoring target and filename policy"),
        impl.file("cli/src/staging.rs", purpose = "Staged candidate-pack validation lifecycle"),
    ]
}

ael.Invariant("cli_ron_pack_json_boundary") {
    category = "consistency"
    title = "RON at the pack and JSON only at the CLI provider boundary"
    statement = "Pack content is read and written as RON with existing comments preserved, while JSON exists only at the authoring provider wire boundary and is converted there."
    description = "Honors ADR 0001: hand-authored pack data stays RON; model-facing JSON stops at the CLI boundary."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("cli_ron_pack_json_boundary")) {
    verified_by = [
        impl.file("cli/tests/splice_test.rs", purpose = "RON splicing preserves comments and unrelated content"),
        impl.file("cli/tests/gen_test.rs", purpose = "Provider structured-output boundaries and candidate validation"),
    ]
}

ael.Invariant("cli_categorical_diagnostics_credential_mask") {
    category = "security"
    title = "Categorical CLI diagnostics and terminal credential masking"
    statement = "Retained CLI diagnostics carry no provider body, URL, or transport text, and every recognized credential environment value is replaced with [redacted] across the command's terminal streams."
    description = "Honors ADR 0014: both UNMEI_API_KEY and NANOGPT_API_KEY values are snapshotted and masked as exact literals, including a value split across write chunks."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("cli_categorical_diagnostics_credential_mask")) {
    verified_by = [
        impl.file("cli/tests/cli_test.rs", purpose = "Terminal masking and categorical failure diagnostics over the CLI"),
        impl.file("cli/src/mask/tests.rs", purpose = "Exact-literal mask and held-suffix writer unit tests"),
    ]
}

ael.Invariant("cli_nanogpt_single_provider") {
    category = "security"
    title = "NanoGPT is the CLI's one authoring provider"
    statement = "The CLI reads only UNMEI_API_KEY then NANOGPT_API_KEY, defaults to the NanoGPT endpoint, and refuses an OpenRouter-format key before any network call."
    description = "Honors ADR 0015: NanoGPT is the one supported provider, and an OpenRouter-format key is never sent."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("cli_nanogpt_single_provider")) {
    verified_by = [
        impl.file("cli/tests/provider_test.rs", purpose = "Provider precedence, endpoint defaults, and OpenRouter key refusal"),
    ]
}

ael.Invariant("confined_authoring_target") {
    category = "security"
    title = "Confined authoring target"
    statement = "An authoring target is confined to one direct child file of the pack's npc or scene directory under a lexical filename policy, and an unsafe id is refused before the pack is touched."
    description = "The target boundary owns lexical confinement and its terminal refusal; it is not a filesystem race or crash-safety sandbox."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("confined_authoring_target")) {
    verified_by = [
        impl.file("cli/tests/splice_test.rs", purpose = "Unsafe ids are refused without touching the pack"),
        impl.file("cli/tests/runner_test.rs", purpose = "Runner target checks and refusal paths"),
    ]
}

ael.Invariant("staged_validation_atomic_write") {
    category = "safety"
    title = "Staged validation before one atomic write"
    statement = "A generated candidate is installed and validated in a staged copy of the pack through the real engine loader, and only a valid candidate becomes one atomic single-file temp-plus-rename write; an invalid candidate writes nothing."
    description = "Staging owns the temporary candidate-pack lifecycle; splice writes land whole or leave the original untouched."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("staged_validation_atomic_write")) {
    verified_by = [
        impl.file("cli/tests/cli_test.rs", purpose = "Rejected, failed, and dry-run commands leave protected files unchanged"),
        impl.file("cli/tests/splice_test.rs", purpose = "Atomic write cleanup and temp-path uniqueness"),
        impl.file("cli/tests/draft_test.rs", purpose = "Addressable say-line run boundaries for scene drafting"),
        impl.file("cli/tests/translate_gate_test.rs", purpose = "Translation validation gate before writing language files"),
    ]
}

ael.Decision("cli_ron_pack_provider_json") {
    title = "RON packs with JSON at the provider boundary"
    statement = "The CLI reads and writes pack content as RON and converts to and from provider JSON at one boundary only."
    rationale = "RON is comment-friendly and serde-native for authored content, while provider models reliably emit JSON (ADR 0001)."
    governs = [
        ref.component("unmei_cli"),
        ref.invariant("cli_ron_pack_json_boundary"),
    ]
    rejected_alternatives = {
        json_for_packs = "Models emit JSON readily but JSON loses author comments and is poor for hand-edited content.",
        yaml_for_packs = "YAML is hand-editable but has indentation traps and the weakest Rust serde story.",
    }
}

ael.Decision("cli_categorical_masked_diagnostics") {
    title = "Categorical diagnostics with terminal credential masking"
    statement = "Every CLI failure is reported through a fixed diagnostic category, and recognized credential values are masked on terminal streams."
    rationale = "Provider bodies and transport errors are untrusted text that can echo secrets; categorical diagnostics keep terminal output stable and safe (ADR 0014)."
    governs = [
        ref.component("unmei_cli"),
        ref.invariant("cli_categorical_diagnostics_credential_mask"),
        ref.invariant("cli_nanogpt_single_provider"),
    ]
    rejected_alternatives = {
        provider_body_passthrough = "Echoing provider responses leaks arbitrary remote text and can include the configured key.",
        unmasked_parse_errors = "Clap and logger rendering bypasses the command's masked writers and can expose a credential.",
    }
}

ael.Decision("cli_staged_single_file_write") {
    title = "Staged validation before a single atomic authored write"
    statement = "A candidate is validated against the real whole-pack loader in a staged copy before one file is written atomically; an invalid candidate writes nothing."
    rationale = "Validation cannot judge one file in isolation, and an invalid write must never reach a live pack."
    governs = [
        ref.component("unmei_cli"),
        ref.invariant("confined_authoring_target"),
        ref.invariant("staged_validation_atomic_write"),
    ]
    rejected_alternatives = {
        in_place_edit_and_reload = "Editing the real pack before the candidate validates risks leaving an invalid pack on disk.",
        file_only_validation = "Judging the candidate alone misses whole-pack cross-references and semantic errors.",
    }
}

ael.Invariant("cli_internal_library_surface") {
    category = "consistency"
    title = "CLI library exports stay doc-hidden and unchecked by SemVer"
    statement = "Every public export in cli/src/lib.rs is marked #[doc(hidden)], and release-plz.toml disables semver_check on unmei while keeping semver_check enabled on unmei-engine and keeping both in version_group unmei."
    description = "Honors the binary-first CLI boundary: internal CLI modules stay reachable to integration tests without acting as a supported public library API or forcing workspace-wide minor bumps."
    scope = [ref.component("unmei_cli")]
}

impl.Bind(ref.invariant("cli_internal_library_surface")) {
    verified_by = [
        impl.file("cli/tests/library_posture.rs", purpose = "Asserts every pub export in cli/src/lib.rs is #[doc(hidden)] and release-plz.toml disables semver_check only for unmei while keeping version_group"),
    ]
}

ael.Decision("cli_internal_library_and_semver_posture") {
    title = "Doc-hidden internal CLI library with workspace-coupled versions"
    statement = "The unmei package keeps its internal library for integration tests, hides all lib.rs exports with #[doc(hidden)], sets semver_check = false on unmei in release-plz.toml, and stays coupled with unmei-engine in version_group = unmei."
    rationale = "cli/src/lib.rs exists solely so cli/tests/* can exercise internal modules while staying excluded from the published crate tarball. Hiding its exports and disabling semver_check on unmei prevents internal CLI refactors from forcing minor bumps on unmei-engine while preserving the single workspace version."
    governs = [
        ref.component("unmei_cli"),
        ref.invariant("cli_internal_library_surface"),
    ]
    rejected_alternatives = {
        visible_unchecked_lib = "Disabling semver_check alone would leave internal modules visible on docs.rs and still flag breaks on manual cargo-semver-checks runs.",
        binary_only_crate = "Removing cli/src/lib.rs would require relocating over 6,000 lines of integration tests into cli/src/ and rewriting AEL verified_by anchors and crate packaging exclusions.",
        public_semver_checked_cli_lib = "Treating the CLI internals as a stable library API contradicts cli/src/lib.rs and forces workspace-wide minor bumps on internal fixes.",
        decoupled_workspace_versions = "Splitting unmei and unmei-engine versions would break the single-version assumption across ADR 0017, packaging, link bumping, and candidate certification.",
    }
}
