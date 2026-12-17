#!/usr/bin/env python3
"""Generate the short Ogg Vorbis tones the Gothic mood fixture declares: its
interface sounds and Ace's voice blip.

Tool: ffmpeg with the `libvorbis` encoder (`-c:a libvorbis`), such as the
Gyan.FFmpeg full build; no other dependency is needed.

Run once from the repository root, then commit the generated files:

    python scripts/generate-gothic-sounds.py

The output is `app/tests/preview/mood-gothic/ui/sfx/*.ogg`; the gates and CI
never run this script. It fails clearly when `ffmpeg` is not on PATH.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

OUTPUT_DIR = (
    Path(__file__).resolve().parent.parent
    / "app/tests/preview/mood-gothic/ui/sfx"
)

SOUNDS = (
    ("pick.ogg", 880, 0.10),
    ("focus.ogg", 1320, 0.05),
    ("press.ogg", 520, 0.08),
    ("open.ogg", 392, 0.16),
    ("close.ogg", 330, 0.14),
    ("confirm.ogg", 660, 0.18),
    ("blip-ace.ogg", 990, 0.06),
)

FADE_IN = 0.005


def tone_filter(duration: float) -> str:
    fade_start = round(duration * 0.4, 3)
    fade_out = round(duration - fade_start, 3)
    return (
        f"afade=t=in:st=0:d={FADE_IN},"
        f"afade=t=out:st={fade_start}:d={fade_out}"
    )


def main() -> int:
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg is None:
        print(
            "error: ffmpeg (with the libvorbis encoder) is required and was not "
            "found on PATH",
            file=sys.stderr,
        )
        return 1
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    for name, frequency, duration in SOUNDS:
        command = [
            ffmpeg,
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            f"sine=frequency={frequency}:duration={duration}:sample_rate=44100",
            "-af",
            tone_filter(duration),
            "-c:a",
            "libvorbis",
            "-q:a",
            "2",
            "-ac",
            "1",
            "-fflags",
            "+bitexact",
            "-flags:a",
            "+bitexact",
            "-map_metadata",
            "-1",
            str(OUTPUT_DIR / name),
        ]
        completed = subprocess.run(command)
        if completed.returncode != 0:
            print(
                f"error: ffmpeg failed to write {name} (exit {completed.returncode})",
                file=sys.stderr,
            )
            return completed.returncode
        print(f"wrote {OUTPUT_DIR / name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
