---
title: Release runbook
summary: Follow the ordered steps to release 0.1.0 or a later version from the public repository, with the failure paths and the checklists for each stage.
keywords:
  - release-certification
  - evidence-record
  - verification
  - ci
---
# Release runbook

Follow this page to release a version of Unmei from the public repository. It lists what to run, in what order and what to do when a step fails.

[Pre-beta release certification](release-certification.md) is the contract these steps execute. It defines what a [candidate](release-certification.md#candidate-identity-and-freshness-q3-q8q9-q12) is, which [evidence blocks a release](release-certification.md#release-set-and-blocking-evidence-q4-q6q7-q10) and what the [record must hold](release-certification.md#record-and-artifact-custody-q5-q9-q13). When the two disagree, the contract wins and this page has a defect.

Nothing here publishes by itself. [`release-certification.md` § Staged publication](release-certification.md#staged-publication-not-an-atomic-transaction-q11-q15) owns when a publication is authorized, and the two crate steps (§ 6 and § 7) are separate decisions.

These terms recur:

- The coordinator is the `candidate.yml` workflow. It checks and packages one candidate commit and writes the record.
- The record is `candidate-record.json`. Its slots are named entries, and each holds the status of one piece of evidence.
- A residual is an item that a machine cannot settle. The record lists residuals beside its slots and never turns one into a pass.
- An appendix is a human record for one stage (§ 11).
- A release attempt is one pass through this page. Its release log is one issue (§ 13). A run attempt is one GitHub run of a workflow.

## Before you start

You need:

- a clone whose `origin` is the public repository and which already holds `$SHA`;
- `git`, `gh` (authenticated), `python3`, `cargo` and `curl`;
- a POSIX shell, because every `sh` block on this page assumes one;
- a Windows x64 desktop machine, for § 3.2;
- the GitHub and crates.io accounts that § 0 checks.

On Windows, use Git Bash for the `sh` blocks. Windows PowerShell 5.1 corrupts binary pipes such as
`git archive | tar -x` and writes `>` output as UTF-16 LE with a byte order mark. If you generate
Keiko JSON documents or redirect command output locally, write UTF-8 from Git Bash instead of
PowerShell 5.1 `>` redirection.

Set these variables once per release attempt, in the shell you use for every step:

```sh
REPO=owner/name                 # the public repository
SHA=<40-hex candidate commit>   # a full SHA on the public repository's main
VERSION=<x.y.z>                 # the version in the candidate's Cargo.toml
```

## 0. Verify accounts and repository checks

Start only when the public repository's `main` holds the workflows, the scripts and this page.

Confirm each account check and record it in the release log (§ 13):

- GitHub two-factor authentication is on.
- The crates.io email is verified.
- No stored token has a wider scope than `publish-new` for the two crate names.

### Checks carried into the public repository

Run each check in the table in the public repository before § 1, and record its run link in the release log. Use rehearsal dispatches on a `main` commit, not the candidate:

```sh
gh workflow run candidate.yml --repo "$REPO" --ref main \
  -f sha=<40-hex main commit> -f rehearsal=true
```

A check that has not passed is an open item, and § 1 does not start until no item is open.

| Check | What proves it |
| --- | --- |
| The Linux walk passes twice in a row | The `linux-walk` slot reads `passed` in two consecutive rehearsal records. |
| An infrastructure re-run is recorded as a run attempt | In a rehearsal run that failed for infrastructure only, "Re-run failed jobs" writes a complete record for run attempt 2. That record cites the reused jobs' earlier artifacts and lists the earlier failure. |
| A replaced packaging job resets its slots | After one packaging job is re-run so its hashes change, the record for the new run attempt shows that job's slot and every slot citing its old hashes back at `pending`. |
| The `publish.yml` dry run passes | A `dry_run=true` dispatch (see [Publish later versions](#publish-later-versions)) against a rehearsal coordinator run, for each crate, uploads an appendix whose two `local-crate` checks both match. |
| `publish.yml` refuses a wrong hash | A `dry_run=true` dispatch whose staged `.crate` does not match the record refuses at the verify step. |
| The weekly `deny` schedule fires | One `schedule`-event run of `deny.yml` publishes a `deny` slot and a job summary naming the advisory database commit. |

GitHub disables a schedule after 60 days without repository activity. Until the `deny` schedule fires, the dependency gate is not active.

This stage is complete when all three account checks are logged and every row in the table has a recorded passing run link in the release log (§ 13).

## 1. Dispatch and verify the candidate coordinator

1. Dispatch `candidate.yml` at the candidate, not in rehearsal:

   ```sh
   gh workflow run candidate.yml --repo "$REPO" --ref main \
     -f sha="$SHA" -f rehearsal=false
   ```

   `candidate.yml` takes `sha` and `rehearsal`. It refuses a SHA that is not 40 lowercase hexadecimal characters, a commit that is not on `main` and a dispatch from another ref. A refusal means the input broke one of these rules, not that the workflow is broken.

2. Take the run ID of the newest `candidate.yml` run, which is the dispatch you just made, and watch the run:

   ```sh
   RUN="$(gh run list --repo "$REPO" --workflow candidate.yml --limit 1 \
     --json databaseId --jq '.[0].databaseId')"
   gh run watch --repo "$REPO" "$RUN"
   ```

3. Download the record and every slot artifact. The later steps read `candidate/` from the folder where you run this command. A re-run keeps each earlier run attempt's artifacts beside the new ones, so set one variable per artifact to its newest run attempt, in the same shell. The `ls` prints the path of `candidate-record.json`:

   ```sh
   gh run download "$RUN" --repo "$REPO" --dir candidate
   newest() { ls -d candidate/"$1"-"$SHA"-attempt* | sort -V | tail -n 1; }
   RECORD_DIR="$(newest candidate-record)"
   WINDOWS_DIR="$(newest packaging-windows)"
   LINUX_DIR="$(newest packaging-linux)"
   COVERAGE_DIR="$(newest coverage)"
   KEIKO_WINDOWS_DIR="$(newest keiko-windows)"
   KEIKO_LINUX_DIR="$(newest keiko-linux)"
   ls "$RECORD_DIR/candidate-record.json"
   ```

4. Print each slot's status:

   ```sh
   python3 - "$RECORD_DIR/candidate-record.json" <<'END'
   import json, sys
   for slot in json.load(open(sys.argv[1]))["slots"]:
       print(f"{slot['name']:<22}{slot['status']}")
   END
   ```

   The statuses are `passed`, `failed`, `pending`, `not-run` and `inconclusive` ([`release-certification.md` § Item eleven plan amendment](release-certification.md#item-eleven-plan-amendment-planned-2026-11-07) lists them under Record).

5. Check every slot before you go on. If `gate`, `packaging-windows`, `packaging-linux` or `crate-parity` reads anything but `passed`, there is no candidate. Fix `main`, dispatch a new candidate at the new `main` commit and note what you learned in the release log. Every other required slot blocks a release in the same way: a required slot that reads anything but `passed` means not certified. [`release-certification.md` § Release set and blocking evidence](release-certification.md#release-set-and-blocking-evidence-q4-q6q7-q10) lists the required evidence and its refusal rule.

6. Confirm the record's provenance. `candidate-record.json` carries a top-level `provenance` object, which the record job copies from the candidate commit's message:

   ```sh
   python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["provenance"])' \
     "$RECORD_DIR/candidate-record.json"
   ```

   A filled object holds four values: `source` is the private source SHA that was exported, `allowlist_digest` the digest of the reviewed export allowlist, `manifest_digest` the digest of the exported file manifest and `number` the export number. Together they name the tree this commit was exported from, and the reproduced tree hash is their evidence.

   For 0.1.0 the object must be filled, because that release is an export. `null` means the candidate commit is not an export commit: stop before § 2, because the record cannot show where the tree came from. Export again from the private source, dispatch a new candidate at the new `main` commit and record the reason in the release log. A later version reaches a `null` object by design, and [Publish later versions](#publish-later-versions) is where it is handled.

This stage is complete when `$RECORD_DIR/candidate-record.json` exists locally, every required slot prints `passed` and `provenance` matches the release type.

## 2. Tag the frozen candidate

Tag before any evidence run (§ 3 to § 5). The documentation links shipped in the archives are `blob/v<version>/docs/…` and links to repository-root docs such as `blob/v<version>/GLOSSARY.md`. A reader who follows a link to an untagged branch reads a moving target.

This step pushes a tag to the public repository. Create the annotated tag at `$SHA` and push it:

```sh
git tag -a "v$VERSION" -m "Unmei $VERSION" "$SHA"
git push origin "v$VERSION"
```

Confirm the tag resolves to `$SHA` on `origin`: `git ls-remote --tags origin "v$VERSION"` prints `$SHA` for `refs/tags/v$VERSION`.

[`release-certification.md` § Item eleven plan amendment](release-certification.md#item-eleven-plan-amendment-planned-2026-11-07) (under Tag timing) owns the tag-timing rule. [Failure paths](#failure-paths) keeps the short version.

## 3. Collect the candidate's evidence

Collect both evidence stages after the tag (§ 2) and before any publication. The coordinator's Keiko
takes supply the functional outcomes on both operating systems. The two Windows archive boots verify
that the distributed Windows executable starts on real desktop hardware
([`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)).

### 3.1 Collect the Keiko take results

The coordinator runs Keiko over the exact player archive it built for each operating system. Its
`accept-linux` and `accept-windows` jobs extract that archive and run the archived player from its
folder. They run `--take --format json` over the demo pack and over every fixture pack from the
candidate's `app/tests/keiko/` folder. They also run `--explore --budget 10000 --format json` over
the demo pack ([Keiko spec §14.1](keiko-spec.md#141-release-evidence-added-2026-11-17)).

The record carries one slot per system, `keiko-linux` and `keiko-windows`, and the documents upload
in the `keiko-windows-<sha>-attempt<N>` and `keiko-linux-<sha>-attempt<N>` artifacts. The slot rule,
the commands in their detail and the artifact contents are owned by
[`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17).

1. Check both Keiko slots in `$RECORD_DIR/candidate-record.json` (§ 1 step 4 prints every slot). A
   slot that reads anything but `passed` blocks the candidate: open an issue, fix the pack and build
   a new candidate. The `explore-<os>.json` document lists each finding with its case.

2. When both slots read `passed`, make the evidence folder in the shell from § 1 step 3 and copy the
   newest attempt's documents into it:

   ```sh
   KEIKO="$PWD/keiko"
   mkdir -p "$KEIKO"
   cp "$KEIKO_WINDOWS_DIR"/take-windows-*.json \
      "$KEIKO_WINDOWS_DIR"/explore-windows.json \
      "$KEIKO_LINUX_DIR"/take-linux-*.json \
      "$KEIKO_LINUX_DIR"/explore-linux.json \
      "$KEIKO/"
   ```

   On Windows, run the commands in this section in Git Bash ([Before you start](#before-you-start)).

3. Record the run in the release log (§ 13): the archive SHA-256 values, the commands, the pack names
   and each document's `takes[].result`. Keep the `$KEIKO/*.json` files for upload with the release
   assets in § 8.1 step 3.

This stage is complete when both Keiko slots read `passed`, `$KEIKO` holds `take-windows-*.json`,
`explore-windows.json`, `take-linux-*.json` and `explore-linux.json`, and every `takes[].result` is
recorded in the release log with zero failures.

### 3.2 Boot the Windows player archive

Use the Windows player archive extracted from `$WINDOWS_DIR` (§ 1 step 3) on a Windows x64 desktop machine, never a local source build. The coordinator's `accept-windows` job checks archive integrity, CLI behavior and the Keiko takes, not the player window. These two boots verify that the distributed player starts on Windows desktop hardware ([`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)).

1. Open PowerShell in a fresh folder, extract `$WINDOWS_DIR/unmei-play-$VERSION-x86_64-windows.zip` there and enter the `unmei-play-$VERSION-x86_64-windows` folder.
2. Run `.\unmei-play.exe --version` and confirm it prints `unmei-play` with `$VERSION`.
3. Run `.\unmei-play.exe` as a normal release, confirm the player window opens on the default demo pack's title screen with no developer affordances and close the window.
4. Run `.\unmei-play.exe --dev`, confirm the player window opens on the title screen and close the window.
5. Record the host environment (Windows build, GPU, driver and display), both observed windows, the `--version` output and the head of `demo-pack.log` beside the Keiko documents in the release log (§ 13).

This stage is complete when both the normal release boot and the `--dev` boot opened the player window cleanly, `--version` matched `$VERSION` and both observations plus the session-log head are recorded in the release log. A Windows boot that fails to start the archive blocks the candidate, as a failed Keiko take does.

## 4. Record the residuals

Prerequisite: `$RECORD_DIR/candidate-record.json` from § 1 step 3 exists locally.

1. Start the `residuals` appendix so `residuals.md` cites the candidate record:

   ```sh
   python3 scripts/candidate_record.py appendix new residuals \
     --record "$RECORD_DIR/candidate-record.json" \
     --out residuals.md --tester "$USER" \
     --environment "<machine and OS>"
   ```

2. Give each residual listed beside the record's slots a section in `residuals.md`, and record there what you checked or accept:

   - `linux-rendered-walk`: record only. Record the Linux full-rendered walk as unverified and accepted by you, never as passed ([`release-certification.md` § Release set and blocking evidence](release-certification.md#release-set-and-blocking-evidence-q4-q6q7-q10), Linux rendered residual). Also record real-GPU walkthroughs, heard audio and physical input on both OSes as accepted unverified residuals ([`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)).
   - `smart-app-control`: act. On a Windows 11 machine where Smart App Control is on, try to start the archived player and CLI, and record whether the Guide's [Smart App Control](guide/troubleshooting.md#smart-app-control) sentence matches what Windows did. Without such a machine, record the sentence as unverified.
   - `publish-environment-oidc`: act. Confirm that the public repository's `crates-io` environment requires your approval.
   - `coverage-app-exclusion`: record only. Record that the coverage report measures `engine/src/**` and `cli/src/**` and excludes the app ([`testing-coverage-evidence.md`](testing-coverage-evidence.md)).

This stage is complete when `residuals.md` exists and covers every residual listed in `candidate-record.json` without marking any residual as a pass. Sign it in [§ 7.1 Sign the residuals appendix](#71-sign-the-residuals-appendix) after publication.

## 5. Record first-time acceptance

Two pieces of evidence on the same candidate bytes close first-time acceptance for every release, including 1.0.0: Keiko's takes on the extracted archives (§ 3.1) and an agent dry run that uses only the archive READMEs and the public Guide ([`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)). A human stranger run ([§ 10 Optional human stranger run](#10-optional-human-stranger-run)) is no longer required for 1.0.0, though one is still welcome and is recorded in the same appendix.

Prerequisite: `$RECORD_DIR/candidate-record.json` (§ 1 step 3), the completed Keiko take documents (§ 3.1) and the candidate archives are ready.

1. Start the `stranger` appendix:

   ```sh
   python3 scripts/candidate_record.py appendix new stranger \
     --record "$RECORD_DIR/candidate-record.json" \
     --out stranger.md --tester "$USER" \
     --environment "<machine and OS>"
   ```

2. Run an agent dry run against the candidate archives using only the archive READMEs and the public Guide (or run the optional human stranger run in [§ 10 Optional human stranger run](#10-optional-human-stranger-run)). A blocked required step sends you back to § 1 with a new candidate.
3. Record both the Keiko takes from § 3.1 and the dry-run (or human stranger-run) results in `stranger.md`, and sign the `Signed by` and `Date` line.

This stage is complete when `stranger.md` exists, cites both the § 3.1 Keiko takes and the dry-run or human stranger-run evidence with no unresolved blocked required steps, and carries your signature.

## 6. Publish the engine

Run these commands in the clone, with `$SHA` checked out and no changes to tracked files.

### 6.1 Package, verify and upload the engine

1. Create the token at <https://crates.io/settings/tokens>: scope `publish-new`, patterns `unmei-engine` and `unmei`, seven-day expiry.

2. Log in to the registry:

   ```sh
   cargo login --registry crates-io
   ```

3. Package the engine locally:

   ```sh
   cargo package -p unmei-engine --locked
   ```

4. Start the `engine-publication` appendix:

   ```sh
   python3 scripts/candidate_record.py appendix new engine-publication \
     --record "$RECORD_DIR/candidate-record.json" \
     --out engine-publication.md --tester "$USER" \
     --environment "Windows 11, cargo $(cargo --version)"
   ```

5. Verify the local package against the staged hash. Every check line must read `ok`. A `mismatch` line makes the command exit 1:

   ```sh
   python3 scripts/candidate_record.py verify local-crate \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix engine-publication.md \
     --crate "target/package/unmei-engine-$VERSION.crate" --name unmei-engine
   ```

   This `verify` is the gate. If the locally packaged bytes differ from the staged engine `.crate`, stop and treat it as a packaging failure. Do not publish the locally packaged bytes instead.

6. Publish the engine. This step uploads to crates.io, and a published version cannot be replaced. Run it only after you have authorized this stage under [`release-certification.md` § Staged publication](release-certification.md#staged-publication-not-an-atomic-transaction-q11-q15):

   ```sh
   cargo publish -p unmei-engine --locked
   ```

   `cargo publish` exits `0` once crates.io accepts the upload.

### 6.2 Verify the published engine on crates.io

1. Prove what crates.io received. Fetch the sparse-index entry and verify its checksum. The check also requires the saved file's path to end in the sparse-index path, `un/me/unmei-engine`:

   ```sh
   mkdir -p registry/index/un/me
   curl -fsSL "https://index.crates.io/un/me/unmei-engine" \
     -o registry/index/un/me/unmei-engine
   python3 scripts/candidate_record.py verify index-cksum \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix engine-publication.md \
     --index-file registry/index/un/me/unmei-engine --name unmei-engine
   ```

2. Download the published `.crate` and verify it. The check also requires the file name `unmei-engine-$VERSION.crate`:

   ```sh
   curl -fsSL "https://static.crates.io/crates/unmei-engine/unmei-engine-$VERSION.crate" \
     -o "registry/unmei-engine-$VERSION.crate"
   python3 scripts/candidate_record.py verify download-crate \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix engine-publication.md \
     --crate "registry/unmei-engine-$VERSION.crate" --name unmei-engine
   ```

The index and the download lag an upload, so retry steps 1 and 2 of this group for up to 2 minutes, as `publish.yml` does, before you treat a failure as real. Both `verify` commands print `ok` lines and exit `0` when crates.io serves the staged bytes.

## 7. Publish the CLI

Prerequisite: complete § 6 so `unmei-engine` at `$VERSION` is live on crates.io. Run these commands in the same clone and working directory as § 6, with `$SHA` checked out and no changes to tracked files. The CLI's own registry check could not run before the engine existed, so it runs here.

1. Run the registry check:

   ```sh
   cargo publish -p unmei --locked --dry-run
   ```

2. Package the CLI locally:

   ```sh
   cargo package -p unmei --locked
   ```

3. Start the `cli-publication` appendix:

   ```sh
   python3 scripts/candidate_record.py appendix new cli-publication \
     --record "$RECORD_DIR/candidate-record.json" \
     --out cli-publication.md --tester "$USER" \
     --environment "Windows 11, cargo $(cargo --version)"
   ```

4. Verify the local package against the staged hash:

   ```sh
   python3 scripts/candidate_record.py verify local-crate \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix cli-publication.md \
     --crate "target/package/unmei-$VERSION.crate" --name unmei
   ```

5. If the local-crate verification in step 4 exits `0` with every check line reading `ok`, authorize this stage under [`release-certification.md` § Staged publication](release-certification.md#staged-publication-not-an-atomic-transaction-q11-q15) and publish. If it exits non-zero or prints a `mismatch`, stop and treat it as a packaging failure as in [§ 6.1 Package, verify and upload the engine](#61-package-verify-and-upload-the-engine) step 5. Publishing uploads to crates.io, and a published version cannot be replaced:

   ```sh
   cargo publish -p unmei --locked
   ```

6. Repeat the index and download checks of [§ 6.2 Verify the published engine on crates.io](#62-verify-the-published-engine-on-cratesio) for `unmei`, retrying for up to 2 minutes as described after § 6.2 step 2:

   ```sh
   mkdir -p registry/index/un/me
   curl -fsSL "https://index.crates.io/un/me/unmei" -o registry/index/un/me/unmei
   python3 scripts/candidate_record.py verify index-cksum \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix cli-publication.md \
     --index-file registry/index/un/me/unmei --name unmei
   ```

   ```sh
   curl -fsSL "https://static.crates.io/crates/unmei/unmei-$VERSION.crate" \
     -o "registry/unmei-$VERSION.crate"
   python3 scripts/candidate_record.py verify download-crate \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix cli-publication.md \
     --crate "registry/unmei-$VERSION.crate" --name unmei
   ```

7. Install from the registry, as an author does:

   ```sh
   CARGO_HOME="$(mktemp -d)" cargo install unmei --version "$VERSION" --locked
   ```

   The install is advisory and cannot block the release. If it fails, record an issue before you sign anything.

This stage is complete when both `verify` commands in step 6 print `ok` lines and exit `0`, and `cli-publication.md` holds all three verification entries (`local-crate`, `index-cksum` and `download-crate`).

## 7.1 Sign the residuals appendix

Prerequisite: `residuals.md` from [§ 4 Record the residuals](#4-record-the-residuals) step 1, and the publication runs from § 6 and § 7 or from [Publish later versions](#publish-later-versions) step 4.

1. When publishing through `publish.yml`, add each real run's ID and OIDC token exchange to the `publish-environment-oidc` section of `residuals.md` ([Publish later versions](#publish-later-versions) step 4). For 0.1.0 hand publication (§ 6 and § 7), record that trusted publishing was not used.
2. Sign the `Signed by` and `Date` line in `residuals.md`. A residual stays a residual: the record never turns one into a pass.

This stage is complete when `residuals.md` covers every residual in `candidate-record.json`, including each real `publish.yml` OIDC run for versions published through `publish.yml`. It marks no residual as passed and carries your signature before § 8.1 uploads it.

## 8. Publish the release assets

### 8.1 Create and verify the draft release

1. Write `notes.md` from [§ 12 Release notes](#12-release-notes).

2. Create a draft release:

   ```sh
   gh release create "v$VERSION" --repo "$REPO" --draft \
     --title "Unmei $VERSION" --notes-file notes.md
   ```

3. Pack the coverage bundle into one file, then upload the assets to the draft. The bundle holds nested folders, and `gh release upload` takes files only:

   ```sh
   tar -czf "unmei-$VERSION-coverage.tar.gz" -C "$COVERAGE_DIR" .
   gh release upload "v$VERSION" --repo "$REPO" \
     "$WINDOWS_DIR"/unmei-play-*-x86_64-windows.zip \
     "$WINDOWS_DIR"/unmei-[0-9]*-x86_64-windows.zip \
     "$LINUX_DIR"/unmei-play-*-x86_64-linux.tar.gz \
     "$LINUX_DIR"/unmei-[0-9]*-x86_64-linux.tar.gz \
     "$RECORD_DIR/SHA256SUMS" \
     "$RECORD_DIR/candidate-record.json" \
     "unmei-$VERSION-coverage.tar.gz" \
     "$KEIKO"/*.json \
     stranger.md residuals.md engine-publication.md cli-publication.md
   ```

   The upload is the four archives, the record's `SHA256SUMS`, the record, the appendices made so far, the Keiko documents of § 3.1 and the coverage bundle as one `.tar.gz` file. The `release-assets` appendix follows in § 9, once you sign it. `residuals.md` is already signed in [§ 7.1 Sign the residuals appendix](#71-sign-the-residuals-appendix). The two `.crate` files are not release assets, because crates.io serves them. `$RECORD_DIR/SHA256SUMS` is the merged list the record job wrote. It is the only sums file the release carries. Each packaging job's own `SHA256SUMS` stays in its artifact, where the record rechecked it. A rehearsal bundle and a rehearsal record stay behind, because they are not candidate evidence.

4. Start the `release-assets` appendix:

   ```sh
   python3 scripts/candidate_record.py appendix new release-assets \
     --record "$RECORD_DIR/candidate-record.json" \
     --out release-assets.md --tester "$USER" --environment "the draft release"
   ```

5. Download the draft:

   ```sh
   gh release download "v$VERSION" --repo "$REPO" --dir published
   ```

6. Check every sum in the `release-assets` appendix before you publish the draft. `SHA256SUMS` also lists the two `.crate` files, which the release does not carry, so the check also reads `registry/`, where § 6 and § 7 saved them:

   ```sh
   python3 scripts/candidate_record.py verify release-assets \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix release-assets.md \
     --dir published --dir registry --sums published/SHA256SUMS
   ```

   Every check line prints `ok` and the command exits `0`.

### 8.2 Publish and verify the public release

1. Publish the release. This step makes the draft and its assets public:

   ```sh
   gh release edit "v$VERSION" --repo "$REPO" --draft=false
   ```

2. Download the release from its public URLs, not from your own upload, so that you check the bytes a stranger gets. `--clobber` overwrites any file already in `public/`:

   ```sh
   gh release download "v$VERSION" --repo "$REPO" --dir public --clobber
   ```

3. Verify the public download, with the `.crate` files from `registry/` as in [§ 8.1 Create and verify the draft release](#81-create-and-verify-the-draft-release) step 6:

   ```sh
   python3 scripts/candidate_record.py verify release-assets \
     --record "$RECORD_DIR/candidate-record.json" \
     --appendix release-assets.md \
     --dir public --dir registry --sums public/SHA256SUMS
   ```

   Every check line prints `ok` and the command exits `0`.

## 9. Close out the release

1. Revoke the token you created in [§ 6.1 Package, verify and upload the engine](#61-package-verify-and-upload-the-engine) step 1.
2. Configure trusted publishing for `unmei-engine` and `unmei`, and turn on "Require trusted publishing for all new versions", so no stored token is needed again.
3. Sign the `Signed by` and `Date` line of `release-assets.md`, created in [§ 8.1 Create and verify the draft release](#81-create-and-verify-the-draft-release) step 4.
4. Upload the signed `release-assets.md` appendix to the release:

   ```sh
   gh release upload "v$VERSION" --repo "$REPO" release-assets.md
   ```

5. Close the release log (§ 13) and record the totals.

The release is closed when the temporary crates.io token is revoked, `release-assets.md` appears among the public release assets (`gh release view "v$VERSION" --repo "$REPO"` lists it) and the release log issue is closed with totals.

## 10. Optional human stranger run

Keiko's takes and an agent dry run close first-time acceptance (§ 5), so a human stranger run is optional for every release, including 1.0.0 ([`release-certification.md` § Keiko replaces the human walks](release-certification.md#keiko-replaces-the-human-walks-decided-2026-11-17)). If you choose to run one, follow these steps:

1. Recruit one Windows user who has never seen Unmei and has no Rust toolchain. You cannot be that person.
2. Give them the candidate archives and the public Guide. They work from the [task card](#task-card) alone: real GUI play first, then the author half.
3. Observe silently and do not teach.
4. Record their notes and your observations in `stranger.md`, created in § 5 step 1.
5. Treat a blocked required step as a failure, not a pass: open an issue, fix it and build a new candidate. Friction notes become issues and do not block.

This optional run is complete when the participant's notes and your observations are recorded in `stranger.md` and every blocked required step has an open issue.

### Task card

Give the participant this card. It lists goals, never steps: the participant finds the steps in the documents.

> **Player.** Start from the player archive's `README`, and follow a link into the Guide only where the `README` points you. Start the demo, finish it offline, save, quit, relaunch, load your save and find where the API key goes.
>
> **Author.** Start from the CLI archive's `README`, and use the Guide where it points. Set up the authoring CLI from its archive, run the documented sample operation, then change one line of a demo scene and validate the pack again.
>
> For each goal, note every point where the documents left you unsure or did not tell you how. Mark it BLOCKED when you could not get through, or FRICTION when you got through but it was unclear or slow.

## 11. Appendices

Open one appendix per stage with `appendix new` against the record, so that its header cites the record's SHA-256, the candidate SHA and the hashes the stage exercised:

```sh
python3 scripts/candidate_record.py appendix new <stage> --record RECORD \
  --out <stage>.md --tester "$USER" --environment ENVIRONMENT
```

`RECORD` is the path of `candidate-record.json`. `ENVIRONMENT` is text naming the machine, OS and build the stage runs on.

The script's stages are `stranger`, `residuals`, `engine-publication`, `cli-publication`, `release-assets` and the retired `windows-walk`. `verify` appends its own entries and keeps your sign-off line last.

## 12. Release notes

Include:

- A short summary for players and authors, then the version's section of `CHANGELOG.md`.
- The SHA, the tag and the check-run links.
- Platforms: Windows x64, and Linux x64 with glibc 2.39 or newer.
- The platform verification boundary: Windows x64 archives are booted on real desktop hardware and verified with Keiko; Linux x64 desktop play is unverified on desktop hardware (tested only under `Xvfb` and Mesa `llvmpipe`); full real-GPU walkthroughs, heard audio and physical input are accepted unverified residuals on both OSes.
- The residuals, listed as residuals.
- The compatibility promise, in the words [`README.md`](../README.md) uses.
- `SHA256SUMS` and the two crate versions.
- Your sign-off.

## 13. Release log

Open one issue per release attempt in the public tracker. Record each step's time, every failure and retry, and the hours you spend coordinating evidence. Close the issue with totals. [`release-certification.md` § Failure recovery and post-beta boundary](release-certification.md#failure-recovery-and-post-beta-boundary-q12-q14) owns when the process is reviewed and which triggers fire. Record each trigger you hit in the log.

## Publish later versions

0.1.0 is published by hand, as § 6 and § 7 describe. A later version publishes through `publish.yml`, one crate per run, under the `crates-io` environment for real publication. The `publish-environment-oidc` residual confirms the gate and records the OIDC exchange of each real `publish.yml` run.

1. Merge the release pull request. The `release` workflow opens it and updates it after each merge to `main`. It holds three changes for the proposed version: the version in the root `Cargo.toml`, the tag-pinned documentation links (`<repository URL>/blob/v<version>/…`) moved to that version, and the version's section in `CHANGELOG.md`. Check the proposed version and the section before you merge. [ADR 0017](adr/0017-release-pr-bot-and-conventional-commits.md) records this flow, and [`release-automation-spec.md` § 6 Version rules](release-automation-spec.md#6-version-rules-r6) say how the version is chosen. The archive `README`s need no edit: their links use `blob/v@@VERSION@@/`, which `scripts/package.py` fills with the version.

   The merge creates the annotated tag `v<version>` on the merge commit and dispatches `candidate.yml` on that commit, so § 1's dispatch and § 2's tag need no manual step. If changes merged since the last tag and no release pull request is open, read the `release pr` job of the `release` run for the latest merge.

2. Set `SHA` to the merge commit and `RUN` to the `candidate.yml` run it started. Before dispatching `publish.yml` with `-f dry_run=false`, complete § 1 steps 3 to 6 (download the record and confirm every required slot reads `passed`). Also complete § 3 (Keiko takes and Windows archive boots), § 4 (start the residuals appendix and record each residual) and § 5 (record first-time acceptance).

3. Dispatch a dry run of `publish.yml` for `unmei-engine`:

   ```sh
   gh workflow run publish.yml --repo "$REPO" --ref main \
     -f sha="$SHA" -f crate=unmei-engine -f coordinator_run_id="$RUN" -f dry_run=true
   ```

   `publish.yml` takes `sha`, `crate` (`unmei-engine`, then `unmei`), `coordinator_run_id` and `dry_run`. It refuses a dispatch from any ref but `main`. It downloads that run's record and staged payload, then refuses a record for another commit, and refuses a rehearsal record unless `dry_run` is true. It verifies the staged `.crate` against the record, packages both crates through the local overlay and verifies the bytes it would upload.

   A `dry_run=true` dispatch runs those checks with no environment or OIDC permission, so it never waits for `crates-io` approval. A `dry_run=false` dispatch runs the same checks in the `crates-io` environment, then mints a crates.io token through OIDC only after they pass.

4. Read the appendix the dry run in step 3 uploads and confirm both `local-crate` checks read `ok`. Then dispatch the same command with `-f dry_run=false` for `unmei-engine`, approve the `crates-io` environment gate and repeat steps 3 and 4 for `unmei`. A real run also checks the published `cksum` and the download against the staged hash, so its appendix proves what crates.io received.

This stage is complete when both `publish.yml` real runs exit `0` and each uploaded appendix shows `ok` for `local-crate`, `index-cksum` and `download-crate`. Complete [§ 7.1 Sign the residuals appendix](#71-sign-the-residuals-appendix), then continue with § 8 and § 9 to publish the GitHub release assets and close out the release.

## Failure paths

- **Before any publication.** The tag does not move: the repository's tag ruleset blocks moving or deleting a tag. Fix `main`, then cut the next patch version by hand. The bot reads the released version from crates.io, so it still counts the abandoned version as unreleased and opens no release pull request. Push a branch whose name starts with `release-plz-`, carrying the three changes of [Publish later versions](#publish-later-versions) step 1 for the next patch version. Open a pull request from it titled `chore: release v<version>`, and merge it like a release pull request: the merge tags it and dispatches the candidate. Record the abandoned version in the release log.
- **After any publication.** The tag does not move. If the engine is published and the CLI stage fails, stop and record a partial release. Do not yank automatically, and decide the version path at that point. A partial release is a decision, not a retry.
- **A red coordinator.** Only an eligibility, gate, packaging or hash failure fails the run. A failed dependency, coverage or boot check leaves the run green and puts its verdict in its slot, so read the slot, not the checks page. Read the slots before you re-run jobs. A re-run that replaces a `.crate` returns every slot that cited it to `pending`. Each of those slots stays `pending` until its job runs against the new bytes. The record job finds the replacement by comparing with the earlier run attempt's record.
