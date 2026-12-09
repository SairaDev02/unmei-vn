# Unmei Cottagecore's shipped faces

The mood ships two families at the weights its tokens name, plus one symbol face
for the ornament glyphs. Every file is SIL Open Font License 1.1; each family's
license text is beside it in this folder. Fira Mono, the mood's code face, is one
of the five faces the player embeds, so it ships with neither mood.

| File | Family | Weight | Version | Source |
| --- | --- | --- | --- | --- |
| `Lora-Regular.ttf` | Lora | 400 | 3.008 | [`googlefonts/Lora-Cyrillic`](https://github.com/googlefonts/Lora-Cyrillic) at `403b1a6`, `fonts/ttf/Lora-Regular.ttf` |
| `Lora-Medium.ttf` | Lora | 500 | 3.008 | same repository, `fonts/ttf/Lora-Medium.ttf` |
| `Caveat-Bold.ttf` | Caveat | 700 | 2.000 | [`googlefonts/caveat`](https://github.com/googlefonts/caveat) at `59745e8`, `fonts/ttf/Caveat-Bold.ttf` |
| `NotoSansSymbols2-Regular.ttf` | Noto Sans Symbols 2 | 400 | 2.008 | [`google/fonts`](https://github.com/google/fonts) at `4662aa0`, `ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf` |

## Derivations

- **Noto Sans Symbols 2** is subset to the glyphs this mood draws — space, ❀
  (U+2740), ☘ (U+2618), ❧ (U+2767), ☙ (U+2619) and ◆ (U+25C6) — which brings the
  full 1.18 MiB face down to 8 KB. The face carries ❀, ☘, ❧, ☙ and ◆ but not ⚘
  (U+2698), which the prototype used for the sprigs, so a sprig draws ☘. The OFL
  reserves no font name.
- **Lora** keeps its upstream name and files unmodified. Its OFL reserves "Lora",
  so a modified Lora would need a new name; nothing here is modified.
- **Caveat** is the upstream Bold static, unmodified.

## Sizes

The four files total 571 KB. The largest is `Caveat-Bold.ttf` at 303,088 bytes.
