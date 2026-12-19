# Interface typefaces — provenance

The app's five interface faces are **embedded in the binary** (`include_bytes!`
into `Assets<Font>` in `app/src/presentation/style.rs`), not loaded from a loose
file. The asset root is the *pack's* `assets/` directory (`app/src/main.rs`
sets `AssetPlugin::file_path` from the pack root), so the app's own faces
cannot live there. The embedded per-script Noto fallback faces are registered in
`FontCx.collection` at startup (`app/src/presentation/fallback_fonts.rs`). This
directory is the paper trail: the five interface TTFs, the embedded Noto faces,
their license files, the license of Bevy's embedded fallback face, and this
note. See `docs/title-and-menu.md` § Type system and
`docs/language-pack-spec.md` § 7.

## Faces

### IBM Plex Sans — Regular, SemiBold, Bold

- **Family**: IBM Plex Sans (SIL Open Font License 1.1, with Reserved Font Name
  "Plex"). License text: [`IBMPlexSans-license.txt`](IBMPlexSans-license.txt).
- **Source**: <https://github.com/IBM/plex>, path
  `packages/plex-sans/fonts/complete/ttf/`.
- **Pinned revision**: commit
  [`763c36ef9117782905ae010056dfbe8fd2653a25`](https://github.com/IBM/plex/commit/763c36ef9117782905ae010056dfbe8fd2653a25)
  (`763c36e`, 2026-09-22).

| File | SHA-256 |
| --- | --- |
| `IBMPlexSans-Regular.ttf` | `975dcda37d80f038dcd143c22e33ca2d97a0cc5a929aace1c749153b0fe1afa5` |
| `IBMPlexSans-SemiBold.ttf` | `a20caf8286023a6a7a85e40b1d2a4ae9fc3e3b1f9eda8f4c542dd4986af67bb1` |
| `IBMPlexSans-Bold.ttf` | `9e6c74a889a700d707613d24548fe4ffa6bc59559a0689d2cf9e133bdcdafb2f` |

### Fira Mono — Regular, Medium

- **Family**: Fira Mono (SIL Open Font License 1.1). License text:
  [`FiraMono-OFL.txt`](FiraMono-OFL.txt).
- **Source**: <https://github.com/google/fonts/tree/main/ofl/firamono>, path
  `ofl/firamono/`.
- **Retrieved revision**: commit
  [`d74f7e8db499e84477ad0af4140ad25cf573091c`](https://github.com/google/fonts/commit/d74f7e8db499e84477ad0af4140ad25cf573091c)
  (2026-03-27), the latest commit touching `ofl/firamono`.

| File | SHA-256 |
| --- | --- |
| `FiraMono-Regular.ttf` | `2e00b0cf3106a3d792f35711b7722740b76c02ee7300ea8c60f940584b7a8ac9` |
| `FiraMono-Medium.ttf` | `a5bc1a2db2f65946049de615ecc08603d788eb0c02b520f4ed95f05a5cc58532` |

### Bevy's embedded default face — `FiraMono-subset.ttf`

This face has no file here: `bevy_text` embeds it and the player never names
it. It is still in the binary while `default_font` is on (see the last section),
so its license travels with the player archive as
[`FiraMono-LICENSE`](FiraMono-LICENSE).

- **Family**: Fira Mono (SIL Open Font License 1.1), subset to ASCII by Bevy.
- **Source**: <https://github.com/bevyengine/bevy/blob/v0.19.1/assets/fonts/FiraMono-LICENSE>,
  vendored verbatim from the `v0.19.1` tag (the release the workspace resolves).
- **Why it is vendored**: the published `bevy_text` crate ships only
  `LICENSE-APACHE` and `LICENSE-MIT`, not this OFL text, so a crate-level
  license scan cannot find it.

| File | SHA-256 |
| --- | --- |
| `FiraMono-LICENSE` | `587dd9548304fd421cd254f7550bd101c1250ffc95417f2f7f92d55b44ecbe53` |

### Noto fallback faces — Regular

These are the per-script fallbacks for scripts and codepoints the five interface
faces lack. Their OFL-1.1 texts live here and travel in the player archive
through `FONT_LICENSES` in `scripts/package_lib.py`.

- **Noto Sans** (extended Latin, Greek, Cyrillic, Vietnamese). License text:
  [`NotoSans-OFL.txt`](NotoSans-OFL.txt). Source:
  <https://github.com/notofonts/noto-fonts>, path
  `hinted/ttf/NotoSans/NotoSans-Regular.ttf`. Pinned revision: commit
  [`ffebf8c1ee449e544955a7e813c54f9b73848eac`](https://github.com/notofonts/noto-fonts/commit/ffebf8c1ee449e544955a7e813c54f9b73848eac).
- **Noto Sans CJK** (Japanese, Simplified Chinese, Traditional Chinese, Korean).
  License text: [`NotoSansCJK-OFL.txt`](NotoSansCJK-OFL.txt), shared by the four
  region faces. Source: <https://github.com/notofonts/noto-cjk>, paths
  `Sans/SubsetOTF/JP/NotoSansJP-Regular.otf`,
  `Sans/SubsetOTF/SC/NotoSansSC-Regular.otf`,
  `Sans/SubsetOTF/TC/NotoSansTC-Regular.otf` and
  `Sans/SubsetOTF/KR/NotoSansKR-Regular.otf`. Pinned revision: commit
  [`f8d157532fbfaeda587e826d4cd5b21a49186f7c`](https://github.com/notofonts/noto-cjk/commit/f8d157532fbfaeda587e826d4cd5b21a49186f7c).
- **Noto Sans Thai**, **Noto Sans Devanagari** and **Noto Sans Arabic**. License
  texts: [`NotoSansThai-OFL.txt`](NotoSansThai-OFL.txt),
  [`NotoSansDevanagari-OFL.txt`](NotoSansDevanagari-OFL.txt) and
  [`NotoSansArabic-OFL.txt`](NotoSansArabic-OFL.txt). Source:
  <https://github.com/notofonts/noto-fonts>, paths
  `hinted/ttf/NotoSansThai/NotoSansThai-Regular.ttf`,
  `hinted/ttf/NotoSansDevanagari/NotoSansDevanagari-Regular.ttf` and
  `hinted/ttf/NotoSansArabic/NotoSansArabic-Regular.ttf`, same pinned revision
  as Noto Sans.
- The five OFL texts are vendored verbatim from
  <https://github.com/google/fonts/tree/main/ofl>, commit
  [`ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9`](https://github.com/google/fonts/commit/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9).

| File | SHA-256 |
| --- | --- |
| `NotoSans-Regular.ttf` | `b85c38ecea8a7cfb39c24e395a4007474fa5a4fc864f6ee33309eb4948d232d5` |
| `NotoSansJP-Regular.otf` | `dff723ba59d57d136764a04b9b2d03205544f7cd785a711442d6d2d085ac5073` |
| `NotoSansSC-Regular.otf` | `faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9` |
| `NotoSansTC-Regular.otf` | `5bab0cb3c1cf89dde07c4a95a4054b195afbcfe784d69d75c340780712237537` |
| `NotoSansKR-Regular.otf` | `69975a0ac8472717870aefeab0a4d52739308d90856b9955313b2ad5e0148d68` |
| `NotoSansThai-Regular.ttf` | `404ddfb5ed0aaa6b6ec8a85700d682978992062d67da93903967b56cbd9a4acc` |
| `NotoSansDevanagari-Regular.ttf` | `385e78e6359a9d88a0f243d53b1209d7548361ba2194e2b9ec779bcaa7e8949d` |
| `NotoSansArabic-Regular.ttf` | `ceea25b464a656dc3b26849bab9356740401af62aedf1bfa8b7f0d9b75925b1b` |
| `NotoSans-OFL.txt` | `cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a` |
| `NotoSansCJK-OFL.txt` | `1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9` |
| `NotoSansThai-OFL.txt` | `2e98fd23a52d253db8612cd5942c8f2ff4111b21d2367050fdca91d8ccc374a0` |
| `NotoSansDevanagari-OFL.txt` | `a216f6f8d85c7228093e0ee5e258d9d377e6671f68acb4db1930b29583d0f331` |
| `NotoSansArabic-OFL.txt` | `07fc70bfeb985cc1a87a8587d0a0c80bab11c86c9dc3fd95b6f0cb332f983e96` |

## Coverage check

The app renders printable ASCII plus these eight non-ASCII codepoints:

| Codepoint | Glyph | Where | Bundle coverage |
| --- | --- | --- | --- |
| U+00B7 | `·` | the help line, the title legend, the error-screen footer and the Settings/notice separators | covered by every bundled face |
| U+2014 | `—` | the key row's `Set — …` state line, confirm bodies, the `— end of scene —` marker | covered by every bundled face |
| U+2026 | `…` | `Checking…`, `sk-or-…a1b2` fingerprints, `Legacy save — Import…` | covered by every bundled face |
| U+2190 | `←` | the Settings back controls (`← Back to slots` / `← Back to title`) | covered by every bundled face |
| U+2191 | `↑` | the title legend (`↑/↓ move · …`) | covered by every bundled face |
| U+2193 | `↓` | the title legend (`↑/↓ move · …`) | covered by every bundled face |
| U+25B6 | `▶` | the overlay's Resume row | **fallback-only** — absent from all five faces |
| U+2699 | `⚙` | the overlay's `⚙ Settings` segment | **fallback-only** — absent from all five faces |

Verified against the shipped TTFs with `fontTools` (`TTFont.getBestCmap()`):
every face carries U+00B7, U+2014, U+2026, U+2190, U+2191 and U+2193, and
none carries U+25B6 or U+2699. Both fallback-only glyphs therefore resolve
through fallback rather than a bundled face; no test asserts an OS-fallback
glyph (`docs/title-and-menu.md` § Type system §1). The test-only `é` (U+00E9) in
`credentials.rs` is not rendered and is excluded.

Bevy's embedded default font stays enabled (`default_font`) only as Bevy's own
safety net. No app string relies on it: every one names a face through
`TextFaces` (`app/src/presentation/style.rs`), one of these five handles.
