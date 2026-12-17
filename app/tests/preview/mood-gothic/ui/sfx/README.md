# Gothic's sounds

The seven `.ogg` files beside this note are the sound set
`app/tests/preview/mood-gothic/ui/plugin.ron` declares under `sounds` and Ace's
voice blip, which the mood's `tokens.ron` names under `speakers.ace.blip`. They
are short single-sine tones with a fade in and out, so the fixture sets six of
the eleven interface events and one speaker blip without shipping recorded audio.

| File | Event or entry | Frequency | Duration | Bytes |
| --- | --- | --- | --- | --- |
| `pick.ogg` | `choice.pick` | 880 Hz | 0.10 s | 3,598 |
| `focus.ogg` | `focus.move` | 1320 Hz | 0.05 s | 3,479 |
| `press.ogg` | `control.press` | 520 Hz | 0.08 s | 3,539 |
| `open.ogg` | `menu.open` | 392 Hz | 0.16 s | 3,722 |
| `close.ogg` | `menu.close` | 330 Hz | 0.14 s | 3,769 |
| `confirm.ogg` | `confirm.show` | 660 Hz | 0.18 s | 3,772 |
| `blip-ace.ogg` | `speakers.ace.blip` | 990 Hz | 0.06 s | 3,506 |

- **Tool:** ffmpeg 9.0-full_build (Gyan) with its `libvorbis` encoder
  (`-c:a libvorbis`), writing mono 44.1 kHz streams at `-q:a 2`.
- **Derivation:** each file is one sine tone at the table's frequency and
  duration, faded in over 5 ms and out from 40 % of its length, written with
  `-fflags +bitexact -flags:a +bitexact -map_metadata -1` so a rerun is
  byte-identical. The frequencies and durations are the table in
  `scripts/generate-gothic-sounds.py`.
- **Command:** `python scripts/generate-gothic-sounds.py` from the repository
  root, with Python 3 and ffmpeg on `PATH`. The output is committed; the gates
  and CI never run the script.
- **Terms:** generated for this repository; no third-party rights apply.
