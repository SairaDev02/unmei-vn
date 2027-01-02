---
status: accepted
title: A release-PR bot cuts versions from Conventional Commit titles
summary: Titles follow Conventional Commits; merging release-plz's release pull request tags the version and starts the candidate run; publishing stays manual.
keywords:
  - release-certification
  - ci
  - repository-upkeep
---

# A release-PR bot cuts versions from Conventional Commit titles

Unmei has two releases, 0.1.0 and 0.2.0, each cut by hand with the [release runbook](../release-runbook.md). Most of the runbook's time goes on steps a tool can do: choosing the version, bumping it, moving the tag-pinned Guide links, writing the notes and creating the tag. The 0.2.0 bump also showed that the version is easy to get wrong: public `unmei-engine` enums gained variants and are not `#[non_exhaustive]`, so the release had to be 0.2.0, not 0.1.1. The repository has no changelog. Pull requests are squash-merged, so each pull request title becomes one commit subject on `main`, and 58 of the 60 subjects before 2026-12-17 already follow Conventional Commits without any check.

**Decision.** *Decided 2026-12-17 in a requirements review with the maintainer.*

- **Commit titles.** Every pull request title follows [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/): `type(scope)!: subject`. The type is one of `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `chore` and `revert`. The scope is optional and free-form. A separate workflow checks the title when a pull request opens or its title changes, and the main ruleset lists it as a required check. Commits on a branch are not checked, because the squash merge replaces them.
- **Release pull request.** [release-plz](https://release-plz.dev/) keeps one open release pull request. On each push to `main` it updates the version in `[workspace.package]` in the root `Cargo.toml`, and the release workflow adds a section to `CHANGELOG.md` with git-cliff. The bot authenticates as a dedicated GitHub App installed on this repository only, so the required checks run on its pull request. The App holds Contents and Pull requests write access, and no ruleset bypass.
- **Version.** One version covers the workspace. While Unmei is 0.x, a breaking change bumps the minor version and every other release-worthy change bumps the patch, as Cargo's SemVer rules say. cargo-semver-checks compares the public API of the publishable crates with the last release. A break it finds raises the bump even when no title marks one, and the release pull request's body reports it. The check does not fail the release pull request.
- **Merging is the release decision.** The maintainer merges the release pull request. The merge creates the annotated tag `v<version>` and dispatches `candidate.yml` on the merge commit. release-plz does not publish to crates.io and does not create the GitHub release. `publish.yml` stays the only publishing path, behind the `crates-io` environment.
- **Changelog.** `CHANGELOG.md` is the engineering changelog for contributors. It groups every commit type under its own heading and links each entry's pull request. The first version backfills 0.1.0 and 0.2.0 from their tags. The GitHub release keeps a short summary for players and authors, written by the maintainer above the generated section.

## Considered options

- **Lint every commit with commitlint.** Rejected: the squash merge discards branch commits, so only the title reaches `main`.
- **Add the title check to `check.yml`.** Rejected: `check.yml` is within 300 bytes of the 20,000-byte source-size limit.
- **release-please.** Rejected: its Cargo workspace support is weaker than release-plz's, and it has no cargo-semver-checks step.
- **git-cliff with a project script.** Rejected: the project would own the release-PR logic that release-plz already provides.
- **Release on every merge.** Rejected: a release would follow every `fix`, and the maintainer would lose the single merge that decides one.
- **A fine-grained personal access token for the bot.** Rejected: it acts as the maintainer and expires. A pull request opened with the workflow's own `GITHUB_TOKEN` does not start the required checks.
- **Feature commits bump the minor version in 0.x.** Rejected: this differs from Cargo's 0.x rules, and 0.2.0 was chosen by those rules.
- **Tag only after the candidate run passes.** Rejected by the maintainer in favor of tagging on merge, which keeps the release decision in one step.

## Consequences

- **A merge that fails certification uses up its version.** The tag ruleset blocks moving or deleting a tag, so the runbook's failure path that re-creates a tag at the same version no longer applies. A failed candidate is fixed on `main` and released as the next patch.
- **The runbook shrinks.** Its version, tag and notes steps move to the bot. Its evidence, publication and GitHub-release steps stay manual.
- **Contributors write titles for the changelog.** A title is now release data: a wrong type puts the entry under the wrong heading or misses a bump that cargo-semver-checks cannot see, such as a behavior change behind an unchanged API.
- **A new credential.** The App's private key is an Actions secret. Rotating it is a manual step on the App's settings page.
- **CHANGELOG.md is a new tracked Markdown file**, so the docs check must classify it.

**Amended 2026-12-17 (#336).** release-plz's own changelog lists only commits that change a released crate's directory, so it left out player-only, docs and CI changes. git-cliff, with `cliff.toml` at the root, writes each section over every commit since the last tag, and release-plz's changelog is off.

**Amended 2027-01-02 (#412).** `cargo-semver-checks` governs `unmei-engine`'s public library API, not `unmei`'s internal library half. `unmei` marks its `cli/src/lib.rs` exports `#[doc(hidden)]`, sets `semver_check = false` in `release-plz.toml`, and remains coupled with `unmei-engine` in `version_group = "unmei"` so internal CLI refactors do not force workspace-wide minor bumps.
