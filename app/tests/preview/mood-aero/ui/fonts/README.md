# Unmei Aero's shipped face

The mood ships one family, Nunito, at the three weights its tokens name. Every
file is SIL Open Font License 1.1; the family's license text is beside it in this
folder. Fira Mono, the mood's code face, is one of the five faces the player
embeds, so it ships with no mood.

| File | Family | Weight | Version | Source |
| --- | --- | --- | --- | --- |
| `Nunito-SemiBold.ttf` | Nunito | 600 | 3.602 | [`google/fonts`](https://github.com/google/fonts) at `6049366`, `ofl/nunito/Nunito[wght].ttf` |
| `Nunito-Bold.ttf` | Nunito | 700 | 3.602 | same file, instanced at 700 |
| `Nunito-ExtraBold.ttf` | Nunito | 800 | 3.602 | same file, instanced at 800 |

## Derivations

- **Nunito** ships as a variable face only upstream: `google/fonts` has
  `Nunito[wght].ttf` and no static instances. The player picks a face by family
  and weight and never varies an axis, so the variable file would draw its
  default weight at every declared weight. Each file is a static instance of the
  pinned variable font, made with `fontTools.varLib.instancer` at the weight it
  names, then subset to Latin-1, the punctuation the copy table draws and the
  ellipsis, with every layout feature kept. The upstream face is 270 KB; each
  subset is 34 KB. Nunito's OFL reserves no font name.

## Sizes

The three files total 102 KB. The largest is `Nunito-SemiBold.ttf` at 34,692
bytes.
