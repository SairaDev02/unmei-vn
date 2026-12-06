# Unmei Gothic's shipped faces

The mood ships three families at the weights its tokens name, plus one symbol face
for the ornament glyphs. Every file is SIL Open Font License 1.1; each family's
license text is beside it in this folder. Fira Mono, the mood's code face, is one
of the five faces the player embeds, so it ships with neither mood.

| File | Family | Weight | Version | Source |
| --- | --- | --- | --- | --- |
| `Cinzel-Medium.ttf` | Cinzel | 500 | 2.000 | [`googlefonts/Cinzel`](https://github.com/googlefonts/Cinzel) at `8271e16`, `fonts/variable/Cinzel[wght].ttf` |
| `Cinzel-SemiBold.ttf` | Cinzel | 600 | 2.000 | same file, instanced at 600 |
| `CormorantGaramond-Medium.ttf` | Cormorant Garamond | 500 | 4.001 | [`googlefonts/Cormorant`](https://github.com/googlefonts/Cormorant) at `6d210fd`, `fonts/ttf/CormorantGaramond-Medium.ttf` |
| `CormorantGaramond-SemiBold.ttf` | Cormorant Garamond | 600 | 4.001 | same repository, `fonts/ttf/CormorantGaramond-SemiBold.ttf` |
| `UnifrakturMaguntia-Book.ttf` | UnifrakturMaguntia | 400 | 2010-11-24 | [`google/fonts`](https://github.com/google/fonts) at `4662aa0`, `ofl/unifrakturmaguntia/UnifrakturMaguntia-Book.ttf` |
| `NotoSansSymbols2-Regular.ttf` | Noto Sans Symbols 2 | 400 | 2.008 | [`google/fonts`](https://github.com/google/fonts) at `4662aa0`, `ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf` |

## Derivations

- **Cinzel** has no 500 or 600 static upstream: `googlefonts/Cinzel` ships
  `Cinzel-Regular.ttf` and `Cinzel-Bold.ttf` only, and 500 and 600 exist only in
  the variable font. The player picks a face by family and weight and never
  varies an axis, so the variable file would draw its default 400 at every
  declared weight. Both files are static instances of the pinned variable font
  at 500 and 600, made with `fontTools.varLib.instancer` with the name table kept
  and `OS/2.usWeightClass` set by the instancer. Cinzel's OFL reserves "Cinzel
  Decorative" only, so a Cinzel instance keeps its name.
- **Cormorant Garamond** is subset to Latin-1, the punctuation the copy table
  draws, and the diamond and triangle the glyphs use, with every layout feature
  kept. The upstream statics are 1.01 MiB each; the subset is 221 KB and 217 KB.
  Cormorant's OFL reserves no font name.
- **Noto Sans Symbols 2** is subset to the glyphs this mood draws — space, ❧
  (U+2767), ☙ (U+2619), ✦ (U+2726), ❀ (U+2740), ☘ (U+2618) and ◆ (U+25C6) —
  which brings the full 1.18 MiB face down to 8 KB. The face carries ❧, ☙, ✦, ❀
  and ◆ but not ⚘ (U+2698), which the prototype used for Cottagecore's sprigs;
  Cottagecore draws ☘ there instead.

## Sizes

The six files total 694 KB. The largest is `CormorantGaramond-Medium.ttf` at
221,444 bytes.
