---
title: Release automation — build-ready spec
summary: The build-ready spec for checked commit titles, a release-plz release pull request, tagging on merge and a generated engineering changelog.
keywords:
  - release-certification
  - ci
  - repository-upkeep
  - agent-process
---
# Release automation — build-ready spec

**Status (2026-12-17).** Accepted; tracked in #333. The decisions marked *decided 2026-12-17* come from the maintainer's requirements review held that day. [ADR 0017](adr/0017-release-pr-bot-and-conventional-commits.md) records the design and its rejected options. The [release runbook](release-runbook.md) stays the release procedure; §8 lists what this spec changes there.

**The problem.** Releasing takes long enough that 0.2.0 (2026-11-16) is still the latest release. Choosing the version, bumping it, moving the tag-pinned documentation links, writing notes and tagging are all manual. The repository has no changelog.

**Targets** (*decided 2026-12-17*):

- Cutting a release takes one merge of a pull request the bot keeps up to date, followed by the runbook's evidence and publication steps.
- Every pull request title on `main` is a Conventional Commit, checked before merge.
- `CHANGELOG.md` holds every release from 0.1.0 onward, generated from the titles.

Done when §9's rules pass.

---

## 1. Title check (R1)

*Decided 2026-12-17.*

- A new workflow, `.github/workflows/pr-title.yml`, runs on `pull_request` events `opened`, `edited`, `reopened` and `synchronize`. It reads the title from the event and fails unless the title matches `type(scope)!: subject`, with:
  - `type` one of `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `chore`, `revert`;
  - `(scope)` optional, any lowercase text without spaces;
  - `!` optional, marking a breaking change;
  - a non-empty subject.
- The job name is added to the "main protection" ruleset's required status checks, beside `actionlint`, `fmt, clippy, test` and `advisories, licenses, sources`. Changing the ruleset is a maintainer step.
- `check.yml` is not changed: it is within 300 bytes of the source-size limit.
- The workflow reads the title through an environment variable, never by expanding `${{ github.event.pull_request.title }}` inside a `run:` script, so a title cannot inject shell.
- Dependabot's titles already start with `ci:` (`.github/dependabot.yml`), so they pass.

## 2. The GitHub App (R2)

*Decided 2026-12-17.* The maintainer creates the App; an agent never creates or handles its key.

1. Create a GitHub App owned by the maintainer's account, with webhooks off.
2. Grant repository permissions Contents: read and write, and Pull requests: read and write. Nothing else.
3. Install it on `SairaDev02/unmei-vn` only.
4. Store the App ID and the private key as the Actions secrets `RELEASE_APP_ID` and `RELEASE_APP_PRIVATE_KEY`, then delete the downloaded key file.

The App gets no bypass in any ruleset. The release workflow mints a token with `actions/create-github-app-token`, pinned by SHA like the other actions, passing `RELEASE_APP_ID` to its `client-id` input (which accepts the App ID alongside `private-key`).

## 3. release-plz configuration (R3)

*Decided 2026-12-17.* A `release-plz.toml` at the repository root:

- `unmei-engine` and `unmei` share one `version_group`, so they keep the single `[workspace.package]` version. `unmei-app` has `release = false`.
- `publish = false` and `git_release_enable = false` for every package: release-plz never runs `cargo publish` and never creates the GitHub release.
- Exactly one package creates the tag, named `v{{ version }}`, so the tag form stays `v0.2.0`. The other has `git_tag_enable = false`.
- `release_always = false`, so `release-plz release` acts only on the merge of its own release pull request.
- `semver_check = true` at the workspace level for `unmei-engine`, and `semver_check = false` on `unmei` *(amended 2027-01-02, #412: `cli/src/lib.rs` exports are `#[doc(hidden)]` binary-internal test seams, not a supported library API)*. `features_always_increment_minor` stays `false`.
- `changelog_update = false`: release-plz writes no changelog. git-cliff writes it (§5).

## 4. The release workflow (R4)

*Decided 2026-12-17.* A new workflow, `.github/workflows/release.yml`, runs on every push to `main`, with `concurrency` that never cancels a run in progress.

- **Job `release-pr`:** mints the App token and runs `release-plz release-pr`. The release branch starts with `release-plz-`. The workflow then runs `scripts/bump-guide-links.py` (new), which moves every tag-pinned `/blob/v<old>/docs/` link and every tag-pinned repository-root doc link such as `/blob/v<old>/GLOSSARY.md` to the proposed version, and git-cliff, which adds the version's section to `CHANGELOG.md` (§5). It pushes both changes as one commit to the release branch with the App token. This keeps the runbook rule that the bump and the links ship together. cargo-semver-checks is installed in this job so the semver check runs.
- **Job `release`:** mints the App token and runs `release-plz release`. On the merge of a release pull request this creates the annotated tag `v<version>` on the merge commit. A following step dispatches `candidate.yml` with `sha` set to that commit, using the workflow's `GITHUB_TOKEN` with `actions: write` ([GitHub: `workflow_dispatch` events always create workflow runs](https://docs.github.com/en/actions/using-workflows/triggering-a-workflow)). On any other push, the job does nothing.
- Each job's `permissions` holds only what that job uses.

## 5. Changelog (R5)

*Decided 2026-12-17.*

- `CHANGELOG.md` at the root, newest release first. Each release section has one heading per commit type, in this order: Breaking changes, Features, Fixes, Performance, Refactoring, Documentation, Tests, CI, Build, Chores, Reverts. Each entry shows its scope in bold, the subject and a link to its pull request.
- *Decided 2026-12-17, during the build:* git-cliff writes each section from `cliff.toml` at the root, over every commit since the last tag. release-plz's own changelog lists only commits that change `engine/` or `cli/`, and a local run on 2026-12-17 kept 36 of the 136 commits since v0.2.0, leaving out player-only, docs and CI changes.
- The release commit is skipped, and so is a subject that is not a Conventional Commit.
- **Backfill:** the 0.2.0 section is generated with the same `cliff.toml` from the existing tags. The v0.1.0 tag holds two export commits from the private development repository, so the 0.1.0 section is one hand-written entry.
- `scripts/docs-policy.json` classifies `CHANGELOG.md`, so `python3 scripts/docs.py check` passes.
- The GitHub release keeps the runbook's notes step: a short summary for players and authors written by the maintainer, with the generated section for the version below it.

## 6. Version rules (R6)

*Decided 2026-12-17.* While Unmei is 0.x:

- a title with `!` or a `BREAKING CHANGE:` footer bumps the minor version;
- any other `feat`, `fix` or `perf` bumps the patch;
- a release with only `docs`, `test`, `ci`, `build` or `chore` entries still bumps the patch if the maintainer merges it. Whether release-plz opens a release pull request when no commit since the last tag changes `engine/` or `cli/` is §7 fact 6.

*Decided 2026-12-17:* cargo-semver-checks does not fail the release pull request. A break it finds raises the bump to the minor version, and the result shows in the release pull request's body, as [release-plz: semver check](https://release-plz.dev/docs/semver-check) documents.

Version 1.0.0 is outside this spec: it still needs the evidence that the runbook names for it.

## 7. Open facts to confirm in the build

Facts 1–4 are confirmed in the build with a local `release-plz update` run that is not committed. Fact 5 is confirmed by the first real release (§9). Each result is recorded in the closing comment of the ticket that confirms it:

1. That release-plz treats a `!` title in 0.x as a minor bump. Its documentation states this only for breaks cargo-semver-checks finds. If it does not, set `custom_minor_increment_regex` to match `!:` and `BREAKING CHANGE`.
2. That `version_group` keeps `version.workspace = true` in the member manifests instead of writing a literal version into each one.
3. That one root `CHANGELOG.md` can hold the entries of both crates, and which setting does this.
4. That release-plz finds the 0.2.0 baseline on crates.io for both crates with `publish = false`.
5. That the App can create a tag under the tag ruleset without the Administration permission. release-plz documents that permission for protected tags; the ruleset blocks only deletion and update.
6. Whether release-plz opens a release pull request when every commit since the last tag leaves `engine/` and `cli/` unchanged, such as a player-only fix. Confirmed by the first release period that has such a gap. Until then, if no release pull request appears, the maintainer checks this first.

Results from #336 (release-plz 0.5.0, 2026-12-17): fact 1 holds with no `custom_minor_increment_regex` (`feat!:` gave 0.2.0 to 0.3.0); fact 2 holds; fact 3 no longer applies, because git-cliff writes the changelog (§5); fact 4 holds.

Results from the 0.3.0 and 0.3.1 releases (2026-12-20): fact 5 holds, because the App created the annotated tags `v0.3.0` and `v0.3.1` under the tag ruleset. Fact 6 stays open: no release period so far had only commits outside `engine/` and `cli/`. A further finding: release-plz reads the released version from crates.io, so a version that was tagged but never published blocks the bot. It treats that version as still unreleased and opens no release pull request. 0.3.1 was cut by hand for this reason ([release runbook § Failure paths](release-runbook.md#failure-paths)).

## 8. Changes to existing pages

- **[Release runbook](release-runbook.md) § Publish later versions:** step 1 becomes "merge the release pull request"; § 2 (tagging) and the version bump move to the bot. § Failure paths: the tag ruleset blocks moving a tag, so a candidate that fails before publication is fixed on `main` and released as the next patch.
- **[CONTRIBUTING.md](../CONTRIBUTING.md) § Development workflow:** state the title format and point to the type list in §1.
- **[docs/agents/branching.md](agents/branching.md):** the branch types stay a subset of the title types.
- **[Release certification](release-certification.md):** the GitHub inspection bullet says branch protection is off; the "main protection" ruleset is active with required checks. Correct the bullet.

## 9. Done rules

1. A pull request titled `Update stuff` fails the title check, and the same pull request retitled `docs: update stuff` passes it. The ruleset lists the check as required.
2. After the build merges to `main`, the release pull request opens with the bumped version, the moved documentation links and a changelog section, and the required checks run on it.
3. *Decided 2026-12-17: the first real release is the rehearsal; no copy repository is used.* Merging that release pull request creates `v<version>` on the merge commit and starts one `candidate.yml` run for that commit, and nothing is published until the maintainer approves `publish.yml`. If the run fails before publication, the version is used up (ADR 0017) and the fix ships as the next patch. #333 closes after this rule passes.
4. `CHANGELOG.md` holds 0.1.0 and 0.2.0, and `python3 scripts/docs.py check` passes.
5. §7's facts are each confirmed or resolved.
6. §8's page changes are made.

## Out of scope

Publishing from release-plz; creating the GitHub release automatically; signing; a user-facing changelog separate from the GitHub release summary; a scope allowlist; commit-message checks on branch commits; 1.0.0.
