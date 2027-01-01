#!/usr/bin/env python3
"""Move every tag-pinned documentation link to the new release version.

Usage: bump-guide-links.py MAJOR.MINOR.PATCH [--root DIR]

Rewrites tag-pinned links to `/blob/v<old>/docs/` paths and to root-level
Markdown docs such as `GLOSSARY.md` in the files it lists.
Archive READMEs use `blob/v@@VERSION@@/` and are not in the set.

Exit status: 0 when links moved, or when every link is already at the new
version (a re-run); non-zero for a bad version, a missing listed file, or a
tree with no tag-pinned documentation link at all.
"""

import argparse
import re
import sys
from pathlib import Path

FILES = (
    "README.md",
    "cli/README.md",
    "engine/README.md",
    "engine/src/lib.rs",
    "examples/demo-pack/AGENT-GUIDE.md",
)

VERSION = re.compile(r"\d+\.\d+\.\d+")
LINK = re.compile(
    rb"(/SairaDev02/unmei-vn/blob/v)(\d+\.\d+\.\d+)"
    rb"(?=/docs/|/[^/\s)#]+\.md(?![A-Za-z0-9_/-]|\.[A-Za-z0-9]))"
)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version")
    parser.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
    args = parser.parse_args(argv)

    if not VERSION.fullmatch(args.version):
        print(f"error: version must be MAJOR.MINOR.PATCH, got {args.version!r}", file=sys.stderr)
        return 2
    new = args.version.encode()
    root = Path(args.root)

    missing = [name for name in FILES if not (root / name).is_file()]
    if missing:
        print(f"error: listed file not found: {', '.join(missing)}", file=sys.stderr)
        return 1

    found = 0
    current = 0
    for name in FILES:
        path = root / name
        data = path.read_bytes()
        matches = LINK.findall(data)
        found += len(matches)
        current += sum(1 for _, old in matches if old == new)
        updated = LINK.sub(rb"\g<1>" + new, data)
        if updated != data:
            path.write_bytes(updated)
            print(f"updated {name}")

    if found == 0:
        print("error: no tag-pinned documentation link found in the listed files", file=sys.stderr)
        return 1
    if current == found:
        print(f"every tag-pinned documentation link is already at {args.version}; nothing to change")
    return 0


if __name__ == "__main__":
    sys.exit(main())
