# Changelog

## 0.4.1 - 2027-01-02

### Fixes

- **release:** Refresh yanked lockfile crates and use client-id ([#415](https://github.com/SairaDev02/unmei-vn/pull/415))
- **release:** Bump root-level tag-pinned doc links ([#413](https://github.com/SairaDev02/unmei-vn/pull/413))

### Documentation

- Sign residuals after publication and note PowerShell 5.1 pitfalls ([#418](https://github.com/SairaDev02/unmei-vn/pull/418))

### CI

- **release:** Run publish dry runs outside the crates-io environment ([#417](https://github.com/SairaDev02/unmei-vn/pull/417))
- **release:** Run Keiko archive takes in candidate workflow ([#416](https://github.com/SairaDev02/unmei-vn/pull/416))

### Chores

- **cli:** Hide internal lib exports and disable semver_check on unmei (#412) ([#419](https://github.com/SairaDev02/unmei-vn/pull/419))


## 0.4.0 - 2027-01-01

### Fixes

- **app,cli:** Stop release sound-request leak, drop Bevy AudioPlugin, and trim unused cli network feature ([#392](https://github.com/SairaDev02/unmei-vn/pull/392))

### Documentation

- Apply LANGUAGE.md 8.0.0 audit rewrites and clear rustdoc warnings ([#405](https://github.com/SairaDev02/unmei-vn/pull/405))
- Record the release facts and fix the first-time doc gaps (#333) ([#384](https://github.com/SairaDev02/unmei-vn/pull/384))

### CI

- Bump the github-actions group with 2 updates ([#403](https://github.com/SairaDev02/unmei-vn/pull/403))
- Bump the github-actions group with 2 updates ([#385](https://github.com/SairaDev02/unmei-vn/pull/385))
- **ael:** Enforce pinned ael check and diff workflow ([#387](https://github.com/SairaDev02/unmei-vn/pull/387))

### Chores

- **docs:** Remove tracked Claude references and reject CLAUDE.md ([#401](https://github.com/SairaDev02/unmei-vn/pull/401))
- **harness:** Add LANGUAGE.md 8.0.0 sensor and implement-spec updates ([#402](https://github.com/SairaDev02/unmei-vn/pull/402))
- **harness:** Harden AEL/engine Send+Sync guards and prune redundant agent docs ([#399](https://github.com/SairaDev02/unmei-vn/pull/399))
- Code-level debloat and optimization ([#398](https://github.com/SairaDev02/unmei-vn/pull/398))
- **harness:** Expand AEL coverage, shard comment baseline, and add formal DST gates ([#389](https://github.com/SairaDev02/unmei-vn/pull/389))
- **app:** Split credentials module and retire source-size exception ([#388](https://github.com/SairaDev02/unmei-vn/pull/388))
- **agents:** Migrate harness, AEL pilot, and guides to saira-dev-skills ([#386](https://github.com/SairaDev02/unmei-vn/pull/386))


## 0.3.1 - 2026-12-20

### Fixes

- **release:** Tab past the Backlog section in the Linux walk's quit (#380) ([#381](https://github.com/SairaDev02/unmei-vn/pull/381))

## 0.3.0 - 2026-12-20

### Features

- **lang:** Implement language packs (#358) ([#368](https://github.com/SairaDev02/unmei-vn/pull/368))
- **stage:** Implement the stage plugin ([#356](https://github.com/SairaDev02/unmei-vn/pull/356))
- **ui:** Interface sounds and speaker style (#297) ([#332](https://github.com/SairaDev02/unmei-vn/pull/332))
- **author-profile:** A pack's authoring profile — style guide, voices and lint rules (#284) ([#296](https://github.com/SairaDev02/unmei-vn/pull/296))
- **plugin:** The Settings tracks take their fill from the plugin's focus (#272) ([#286](https://github.com/SairaDev02/unmei-vn/pull/286))
- **plugin:** Loop motion, choice focus and the three mood fixtures (#102) ([#277](https://github.com/SairaDev02/unmei-vn/pull/277))
- **plugin:** Variant E through the plugin renderer, the layout rules and the boot fallback (#102) ([#269](https://github.com/SairaDev02/unmei-vn/pull/269))
- **keiko:** Menu walk, planned routes, focus check and rect assertions (#179) ([#181](https://github.com/SairaDev02/unmei-vn/pull/181))
- Pack-wide check and preview for unmei-play (#91) ([#101](https://github.com/SairaDev02/unmei-vn/pull/101))
- **cli:** Read the spliced NPC file back before writing it (#74) ([#77](https://github.com/SairaDev02/unmei-vn/pull/77))
- Keiko slice 2, frames and position clicks (#28) ([#63](https://github.com/SairaDev02/unmei-vn/pull/63))
- Keiko slice 1, the agent-run E2E test framework (#28) ([#60](https://github.com/SairaDev02/unmei-vn/pull/60))

### Fixes

- **release:** Bump all tag-pinned docs links and restrict version placeholders (#376) ([#378](https://github.com/SairaDev02/unmei-vn/pull/378))
- **app:** Silence the ICU4X complex-script segmentation warning (#371) ([#374](https://github.com/SairaDev02/unmei-vn/pull/374))
- **settings:** Wrap the Text speed label in its column ([#373](https://github.com/SairaDev02/unmei-vn/pull/373))
- **monitor:** The walk stops tapping Space once the runner is on the choice wait (#279) ([#280](https://github.com/SairaDev02/unmei-vn/pull/280))
- **engine:** The runner stops a scene that chains too many decisions ([#275](https://github.com/SairaDev02/unmei-vn/pull/275))
- **keiko:** A take's renderer names no objects through the Vulkan loader (#261) ([#274](https://github.com/SairaDev02/unmei-vn/pull/274))
- **monitor-walk:** Step 34 waits for its precondition, checks New Game ran and names stray desktop input (#265) ([#266](https://github.com/SairaDev02/unmei-vn/pull/266))
- **keiko:** One lock around creating a rendered take's renderer (#261) ([#262](https://github.com/SairaDev02/unmei-vn/pull/262))
- **cli:** Refuse --create on an existing NPC early, refuse padded device names, keep a BOM, align the docs' output (#237) ([#253](https://github.com/SairaDev02/unmei-vn/pull/253))
- **engine:** Report a choice's scene crossing, read a blank model as no pin, hide the false target error after a parse failure (#236) ([#255](https://github.com/SairaDev02/unmei-vn/pull/255))
- **keiko:** Per-wait settle limits, finite click coordinates, readback error rules and the play-surface message (#234) ([#260](https://github.com/SairaDev02/unmei-vn/pull/260))
- **keiko:** Refuse a preview --pick outside the choice's range (#232) ([#259](https://github.com/SairaDev02/unmei-vn/pull/259))
- **app:** Check help and version against flag combinations, point at the log only when it opened, report an unstattable F9 slot (#235) ([#257](https://github.com/SairaDev02/unmei-vn/pull/257))
- **app:** Let auto dwell on a line parked at Instant after the text speed changes (#229) ([#256](https://github.com/SairaDev02/unmei-vn/pull/256))
- **engine:** Refuse a decide-only cycle at load and catch it at run time (#227) ([#254](https://github.com/SairaDev02/unmei-vn/pull/254))
- **cli:** Draft refuses to write over a scene that changed meanwhile (#228) ([#252](https://github.com/SairaDev02/unmei-vn/pull/252))
- **cli:** An unreadable unmei.author.ron is an error, not the defaults (#231) ([#251](https://github.com/SairaDev02/unmei-vn/pull/251))
- **engine:** Abort the Decisions and key-check requests when the app-side future drops (#230) ([#249](https://github.com/SairaDev02/unmei-vn/pull/249))
- **persistence:** Sync credentials and save slots to disk before and after the rename (#239) ([#250](https://github.com/SairaDev02/unmei-vn/pull/250))
- **gates:** Read size exceptions from the merge base and tighten the comment gate, archive exit codes and CI nits (#238) ([#248](https://github.com/SairaDev02/unmei-vn/pull/248))
- **keiko:** Pin Settings' Back outside the scroll and reveal a control before click and rect (#220) ([#224](https://github.com/SairaDev02/unmei-vn/pull/224))
- **keiko:** The stuck message names a return to a park already reached (#219) ([#222](https://github.com/SairaDev02/unmei-vn/pull/222))
- **keiko:** The frame readback waits in real time, not in zero-length frames (#217) ([#218](https://github.com/SairaDev02/unmei-vn/pull/218))
- **keiko:** A start case whose title is missing says why (#215) ([#216](https://github.com/SairaDev02/unmei-vn/pull/216))
- **keiko:** Settle waits for asset loads and key checks (#212) ([#214](https://github.com/SairaDev02/unmei-vn/pull/214))
- **tests:** Freeze the real clock in app tests so a slow frame cannot spend the auto dwell (#211) ([#213](https://github.com/SairaDev02/unmei-vn/pull/213))
- **keiko:** The preview walk reports story runner errors (#193) ([#210](https://github.com/SairaDev02/unmei-vn/pull/210))
- **keiko:** Refuse pick by text past option 9 (#191) ([#208](https://github.com/SairaDev02/unmei-vn/pull/208))
- **keiko:** Remove a take's sandbox on every exit path (#192) ([#207](https://github.com/SairaDev02/unmei-vn/pull/207))
- **keiko:** Report hidden focus from the story walk and keep saved cases faithful (#189, #190) ([#206](https://github.com/SairaDev02/unmei-vn/pull/206))
- **menu:** Return focus to the card after a refused load or jump (#187) ([#204](https://github.com/SairaDev02/unmei-vn/pull/204))
- **menu:** Make chrome inert while a confirm is open (#188) ([#202](https://github.com/SairaDev02/unmei-vn/pull/202))
- **keiko:** Check NPC references in fault points and sprite expects (#186) ([#200](https://github.com/SairaDev02/unmei-vn/pull/200))
- **keiko:** Keep a case --step cannot read (#185) ([#201](https://github.com/SairaDev02/unmei-vn/pull/201))
- **keiko:** Reject oversized durations and cap wait, decision-slow and advance (#184, #194) ([#199](https://github.com/SairaDev02/unmei-vn/pull/199))
- Exempt a YAML version-pin comment from the comment gate ([#154](https://github.com/SairaDev02/unmei-vn/pull/154))
- Keep the advisory report running when its fixture suite fails (#147) ([#148](https://github.com/SairaDev02/unmei-vn/pull/148))
- Record cargo-deny's status and log its JSON when the check fails (#145) ([#146](https://github.com/SairaDev02/unmei-vn/pull/146))
- **app:** Remove Keiko's dead session-log sink (#82) ([#85](https://github.com/SairaDev02/unmei-vn/pull/85))
- **app:** Give each app its own Keiko failure-line recorder (#81) ([#83](https://github.com/SairaDev02/unmei-vn/pull/83))
- **engine:** Let choice option text contain -> (#73) ([#76](https://github.com/SairaDev02/unmei-vn/pull/76))
- **cli:** Splice NPC configs by RON structure, with a property test (#68) ([#69](https://github.com/SairaDev02/unmei-vn/pull/69))
- Keiko slice-1 closure repairs (#28) ([#61](https://github.com/SairaDev02/unmei-vn/pull/61))
- Reject non-finite state numbers at pack load (#57) ([#58](https://github.com/SairaDev02/unmei-vn/pull/58))
- Stop the runner on a jump cycle that never parks (#54) ([#55](https://github.com/SairaDev02/unmei-vn/pull/55))
- Re-register the weekly deny schedule ([#24](https://github.com/SairaDev02/unmei-vn/pull/24))

### Performance

- **keiko:** One capture frame and one player start per mode (#326, #327) ([#328](https://github.com/SairaDev02/unmei-vn/pull/328))
- Cut the workspace test time (#310) ([#322](https://github.com/SairaDev02/unmei-vn/pull/322))

### Refactoring

- Split the RON splice's scanner and its tests ([#171](https://github.com/SairaDev02/unmei-vn/pull/171))
- Move the HTTP key check beside the decisions client ([#170](https://github.com/SairaDev02/unmei-vn/pull/170))
- Move the mask tests beside their module ([#169](https://github.com/SairaDev02/unmei-vn/pull/169))
- Split the CLI runner's two command paths ([#168](https://github.com/SairaDev02/unmei-vn/pull/168))

### Documentation

- Document platform-support posture for Windows, Linux and macOS (#375) ([#377](https://github.com/SairaDev02/unmei-vn/pull/377))
- Mark the plugin family specified and built (#13) ([#372](https://github.com/SairaDev02/unmei-vn/pull/372))
- Specify language packs, build-ready (#358) ([#359](https://github.com/SairaDev02/unmei-vn/pull/359))
- Specify the stage plugin, build-ready (#340) ([#341](https://github.com/SairaDev02/unmei-vn/pull/341))
- Release automation ADR and spec (#333) ([#334](https://github.com/SairaDev02/unmei-vn/pull/334))
- Keep cited evidence in a git-excluded .evidence folder ([#330](https://github.com/SairaDev02/unmei-vn/pull/330))
- Specify cutting the workspace test time, build-ready (#310) ([#311](https://github.com/SairaDev02/unmei-vn/pull/311))
- Give each worktree its own cargo target directory ([#309](https://github.com/SairaDev02/unmei-vn/pull/309))
- Specify UI sounds and speaker style, build-ready (#297) ([#298](https://github.com/SairaDev02/unmei-vn/pull/298))
- Amend the authoring profile spec after its review (#284) ([#295](https://github.com/SairaDev02/unmei-vn/pull/295))
- Specify the authoring profile, build-ready (#284) ([#285](https://github.com/SairaDev02/unmei-vn/pull/285))
- **plugin:** The contract pages the UI plugin build left stale now describe it (#282) ([#283](https://github.com/SairaDev02/unmei-vn/pull/283))
- **plugin:** The Gothic choices' comment no longer says options have no focus (#123) ([#278](https://github.com/SairaDev02/unmei-vn/pull/278))
- Choice options take focus, as play.choice.<n> (#102) ([#271](https://github.com/SairaDev02/unmei-vn/pull/271))
- Loop keyframes move by x and y, and the renderer draws them (#102) ([#270](https://github.com/SairaDev02/unmei-vn/pull/270))
- Name the job each gate runs in, map the comment budget, state the stem rules and the 1-9 walk cap (#240) ([#247](https://github.com/SairaDev02/unmei-vn/pull/247))
- **language:** Record the README's scanning reading mode and contributor prompt in P1 (#243) ([#244](https://github.com/SairaDev02/unmei-vn/pull/244))
- **readme:** Rework the README for readers with ADHD (#241) ([#242](https://github.com/SairaDev02/unmei-vn/pull/242))
- **testing:** Document UNMEI_TEST_PATIENCE for slow machines (#221) ([#223](https://github.com/SairaDev02/unmei-vn/pull/223))
- The Keiko spec follows the code on seven points (#195) ([#203](https://github.com/SairaDev02/unmei-vn/pull/203))
- The menu walk, planned routes and layout assertions in the Keiko spec (#179) ([#180](https://github.com/SairaDev02/unmei-vn/pull/180))
- Tracking and the radial centre in the UI plugin spec (#102) ([#177](https://github.com/SairaDev02/unmei-vn/pull/177))
- The quick row's labels are copy keys in the UI plugin spec (#102) ([#176](https://github.com/SairaDev02/unmei-vn/pull/176))
- Plugin images are PNG only in the UI plugin spec (#102) ([#175](https://github.com/SairaDev02/unmei-vn/pull/175))
- **readme:** Chart issues opened over time ([#173](https://github.com/SairaDev02/unmei-vn/pull/173))
- Route agents to the comment gate before they push ([#138](https://github.com/SairaDev02/unmei-vn/pull/138))
- Settle inherited text styles and list-item states in the UI plugin spec (#102) ([#125](https://github.com/SairaDev02/unmei-vn/pull/125))
- Amend the UI plugin spec after the slice-1 review (#102) ([#124](https://github.com/SairaDev02/unmei-vn/pull/124))
- Specify UI plugins, build-ready (#102) ([#103](https://github.com/SairaDev02/unmei-vn/pull/103))
- Say what --check runs when the pack fails to load (#91) ([#100](https://github.com/SairaDev02/unmei-vn/pull/100))
- Specify check and preview, build-ready (#89) ([#90](https://github.com/SairaDev02/unmei-vn/pull/90))
- Finish the Keiko log wording follow-ups (#86, #82) ([#88](https://github.com/SairaDev02/unmei-vn/pull/88))
- Say Keiko log assertions read the take's failure lines (#86) ([#87](https://github.com/SairaDev02/unmei-vn/pull/87))
- Refresh splice.rs references and note the read-back refusal (#78) ([#79](https://github.com/SairaDev02/unmei-vn/pull/79))
- Name the mute setting audio.muted in the Keiko spec (#28) ([#59](https://github.com/SairaDev02/unmei-vn/pull/59))
- Report a Keiko finding with no closing assertion unsaved ([#56](https://github.com/SairaDev02/unmei-vn/pull/56))
- Reject a question id shared by two NPCs in a Keiko case ([#53](https://github.com/SairaDev02/unmei-vn/pull/53))
- Explore landing keys in sorted order ([#52](https://github.com/SairaDev02/unmei-vn/pull/52))
- Add shieldcn.dev badges to the README ([#50](https://github.com/SairaDev02/unmei-vn/pull/50))
- Make the CLI version check in install-the-cli.md version-free (#48) ([#49](https://github.com/SairaDev02/unmei-vn/pull/49))
- Add a copy-into-your-agent prompt for authors to the README (#46) ([#47](https://github.com/SairaDev02/unmei-vn/pull/47))
- Add the agent guidance for contributors who work with coding agents (#4) ([#29](https://github.com/SairaDev02/unmei-vn/pull/29))
- Keiko replaces the human walks in release certification (#17) ([#27](https://github.com/SairaDev02/unmei-vn/pull/27))
- Specify Keiko, build-ready (#17) ([#26](https://github.com/SairaDev02/unmei-vn/pull/26))
- Defer the human stranger run to 1.0.0 ([#25](https://github.com/SairaDev02/unmei-vn/pull/25))

### Tests

- **keiko:** Fail when player state escapes the session reset (#329) ([#331](https://github.com/SairaDev02/unmei-vn/pull/331))
- **monitor-walk:** Step 01 presses New Game only once the parked cursor has landed (#268) ([#281](https://github.com/SairaDev02/unmei-vn/pull/281))
- **app:** The reference-look comparisons keep evidence and pass rasterizer noise (#273) ([#276](https://github.com/SairaDev02/unmei-vn/pull/276))
- **app:** Bound async test waits by real time and check the explore rerun (#233) ([#258](https://github.com/SairaDev02/unmei-vn/pull/258))
- Strengthen weak assertions and timing-sensitive waits (#197) ([#209](https://github.com/SairaDev02/unmei-vn/pull/209))
- **keiko:** Lower the menu-walk lib tests' budgets (#179) ([#182](https://github.com/SairaDev02/unmei-vn/pull/182))
- Leave the overlay by keys in the Linux walk ([#160](https://github.com/SairaDev02/unmei-vn/pull/160))
- Press the text-speed track and assert the landed step ([#158](https://github.com/SairaDev02/unmei-vn/pull/158))
- Drive the retention projection test through real eviction ([#157](https://github.com/SairaDev02/unmei-vn/pull/157))
- Assert the forward filter switch projects one contiguous run ([#156](https://github.com/SairaDev02/unmei-vn/pull/156))
- Assert no decision retry without a wall-clock window ([#155](https://github.com/SairaDev02/unmei-vn/pull/155))
- **app:** Split app/src/tests.rs into per-area files (#80) ([#84](https://github.com/SairaDev02/unmei-vn/pull/84))
- **engine:** Pin the line an unclosed-if error names (#72) ([#75](https://github.com/SairaDev02/unmei-vn/pull/75))
- **engine:** Property tests for the scene parser (#70) ([#71](https://github.com/SairaDev02/unmei-vn/pull/71))
- **engine:** Property tests for the state and save round trips (#66) ([#67](https://github.com/SairaDev02/unmei-vn/pull/67))
- **cli:** Pilot property tests on the credential mask (#64) ([#65](https://github.com/SairaDev02/unmei-vn/pull/65))
- **app:** Prove a Notice expires under wait and not without it (#37) ([#62](https://github.com/SairaDev02/unmei-vn/pull/62))

### CI

- Release automation with a release pull request bot and a generated changelog (#333) ([#342](https://github.com/SairaDev02/unmei-vn/pull/342))
- Bump Swatinem/rust-cache ([#178](https://github.com/SairaDev02/unmei-vn/pull/178))
- Run the check job when examples/ or the invariant checker changes (#226) ([#246](https://github.com/SairaDev02/unmei-vn/pull/246))
- Skip unchanged Rust gates, add job timeouts and a prebuilt cargo-about (#196) ([#205](https://github.com/SairaDev02/unmei-vn/pull/205))
- Lint unmei-engine alone with its default features ([#174](https://github.com/SairaDev02/unmei-vn/pull/174))
- Enforce the source-size rule on each change's files ([#167](https://github.com/SairaDev02/unmei-vn/pull/167))
- Lint all of scripts/ in the gate's Ruff step and fix its findings (#162) ([#163](https://github.com/SairaDev02/unmei-vn/pull/163))
- Lint doctor's split modules in the gate's Ruff step ([#153](https://github.com/SairaDev02/unmei-vn/pull/153))
- Roll boot's rust-cache pin back to v2.9.2 to probe Dependabot (#30) ([#149](https://github.com/SairaDev02/unmei-vn/pull/149))

### Chores

- Delete the dead menu::KeyRowInput test re-export ([#152](https://github.com/SairaDev02/unmei-vn/pull/152))
- Sweep comments again and fix stale citations ([#143](https://github.com/SairaDev02/unmei-vn/pull/143))
- Bump url to 2.5.9 for RUSTSEC-2026-0592 ([#144](https://github.com/SairaDev02/unmei-vn/pull/144))
- Require --admit for a new file's comments (#139) ([#140](https://github.com/SairaDev02/unmei-vn/pull/140))
- Drop the 94 banner rule lines the sweep kept (#136) ([#137](https://github.com/SairaDev02/unmei-vn/pull/137))
- Gate comments by digest and give the gate a logic suite (#133) ([#135](https://github.com/SairaDev02/unmei-vn/pull/135))
- Cut narration comments and gate new ones behind a baseline ([#134](https://github.com/SairaDev02/unmei-vn/pull/134))

## 0.2.0 - 2026-11-16

### Features

- Replace OpenRouter with NanoGPT as the one provider (#19) ([#21](https://github.com/SairaDev02/unmei-vn/pull/21))

### Fixes

- Save the crates.io downloads under the names verify checks ([#5](https://github.com/SairaDev02/unmei-vn/pull/5))

### Documentation

- Record the NanoGPT requirements (#19) ([#20](https://github.com/SairaDev02/unmei-vn/pull/20))
- Record the Keiko requirements (#17) ([#18](https://github.com/SairaDev02/unmei-vn/pull/18))
- Audit the code's readiness for the plugin family (#13) ([#16](https://github.com/SairaDev02/unmei-vn/pull/16))
- Amend the UI plugin requirements for the plugin family (#13) ([#15](https://github.com/SairaDev02/unmei-vn/pull/15))
- Record the plugin family requirements (#13) ([#14](https://github.com/SairaDev02/unmei-vn/pull/14))
- Record the accepted UI plugin requirements (#11) ([#12](https://github.com/SairaDev02/unmei-vn/pull/12))
- Specify the Backlog the quick row's Log control opens ([#10](https://github.com/SairaDev02/unmei-vn/pull/10))
- Settle the default look (variant E) and point superseded layout rules at it ([#9](https://github.com/SairaDev02/unmei-vn/pull/9))
- Route questions to an issue form and fill the archive README links ([#7](https://github.com/SairaDev02/unmei-vn/pull/7))
- Say Smart App Control can block an unsigned program, not that it does ([#6](https://github.com/SairaDev02/unmei-vn/pull/6))

## 0.1.0 - 2026-11-12

This tag holds two commits that export the private development repository, so no per-change history exists in this repository. The earlier history lives in the archived private repository.

### Features

- First public release: the `unmei-engine` library, the `unmei` authoring command-line tool and the Unmei player app
