#!/usr/bin/env python3
"""Logic tests for `scripts/bump-guide-links.py`.

Every case runs against a temporary tree, never the real one.
"""

import contextlib
import importlib.util
import io
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("bump-guide-links.py")
REPO = "https://github.com/SairaDev02/unmei-vn"


def load_module():
    spec = importlib.util.spec_from_file_location("unmei_bump_guide_links", SCRIPT)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {SCRIPT}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def link(version, page="README.md"):
    return f"{REPO}/blob/v{version}/docs/guide/{page}"


class BumpGuideLinks(unittest.TestCase):
    def setUp(self):
        self.module = load_module()
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))
        return path

    def seed(self, version="0.2.0"):
        for name in self.module.FILES:
            self.write(name, f"see [guide]({link(version)}) here\n")

    def run_main(self, *args):
        out = io.StringIO()
        err = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = self.module.main([*args, "--root", str(self.root)])
        return code, out.getvalue(), err.getvalue()

    def test_file_set_covers_each_kind_named_by_the_runbook(self):
        files = set(self.module.FILES)
        self.assertIn("README.md", files)
        self.assertIn("cli/README.md", files)
        self.assertIn("engine/README.md", files)
        self.assertIn("engine/src/lib.rs", files)
        self.assertIn("examples/demo-pack/AGENT-GUIDE.md", files)

    def test_moves_links_in_every_listed_file(self):
        self.seed()
        code, out, _ = self.run_main("0.2.1")
        self.assertEqual(code, 0)
        for name in self.module.FILES:
            text = (self.root / name).read_text(encoding="utf-8")
            self.assertIn(link("0.2.1"), text, name)
            self.assertNotIn("v0.2.0", text, name)
            self.assertIn(name, out)

    def test_moves_every_link_in_a_file_and_keeps_the_anchor(self):
        self.write(
            "README.md",
            f"a {link('0.2.0', 'a.md')}\nb {link('0.1.0', 'b.md')}#get-a-key\n",
        )
        self.seed_others("README.md")
        self.run_main("0.3.0")
        text = (self.root / "README.md").read_text(encoding="utf-8")
        self.assertEqual(
            text, f"a {link('0.3.0', 'a.md')}\nb {link('0.3.0', 'b.md')}#get-a-key\n"
        )

    def seed_others(self, skip):
        for name in self.module.FILES:
            if name != skip:
                self.write(name, f"x {link('0.2.0')}\n")

    def test_link_already_at_new_version_is_left_alone(self):
        self.write("README.md", f"a {link('0.2.1')}\nb {link('0.2.0')}\n")
        self.seed_others("README.md")
        code, _, _ = self.run_main("0.2.1")
        self.assertEqual(code, 0)
        text = (self.root / "README.md").read_text(encoding="utf-8")
        self.assertEqual(text, f"a {link('0.2.1')}\nb {link('0.2.1')}\n")

    def test_placeholder_links_and_other_paths_are_left_alone(self):
        placeholder = f"{REPO}/blob/v@@VERSION@@/docs/guide/troubleshooting.md"
        other = f"https://github.com/bevyengine/bevy/blob/v0.19.1/docs/guide/x.md"
        text = f"{placeholder}\n{other}\n{REPO}/blob/v0.2.0/docs/keiko-spec.md\n{link('0.2.0')}\n"
        self.write("README.md", text)
        self.seed_others("README.md")
        self.run_main("0.2.1")
        after = (self.root / "README.md").read_text(encoding="utf-8")
        self.assertEqual(after, text.replace(link("0.2.0"), link("0.2.1")))

    def test_no_tag_pinned_link_exits_non_zero(self):
        for name in self.module.FILES:
            self.write(name, f"only {REPO}/blob/v@@VERSION@@/docs/guide/x.md\n")
        code, _, err = self.run_main("0.2.1")
        self.assertNotEqual(code, 0)
        self.assertIn("no tag-pinned", err)

    def test_missing_listed_file_exits_non_zero(self):
        self.seed()
        (self.root / "cli/README.md").unlink()
        code, _, err = self.run_main("0.2.1")
        self.assertNotEqual(code, 0)
        self.assertIn("cli/README.md", err)

    def test_second_run_changes_nothing_and_succeeds(self):
        self.seed()
        self.run_main("0.2.1")
        first = {n: (self.root / n).read_bytes() for n in self.module.FILES}
        code, out, _ = self.run_main("0.2.1")
        self.assertEqual(code, 0)
        self.assertIn("already at 0.2.1", out)
        for name in self.module.FILES:
            self.assertEqual((self.root / name).read_bytes(), first[name])

    def test_line_endings_are_preserved_as_lf(self):
        self.seed()
        self.run_main("0.2.1")
        for name in self.module.FILES:
            self.assertNotIn(b"\r", (self.root / name).read_bytes())

    def test_invalid_version_exits_non_zero_and_touches_nothing(self):
        self.seed()
        before = {n: (self.root / n).read_bytes() for n in self.module.FILES}
        for bad in ("0.2", "v0.2.1", "0.2.1-rc.1", "1.2.3.4", ""):
            code, _, err = self.run_main(bad)
            self.assertNotEqual(code, 0, bad)
            self.assertIn("MAJOR.MINOR.PATCH", err)
        for name in self.module.FILES:
            self.assertEqual((self.root / name).read_bytes(), before[name])


if __name__ == "__main__":
    unittest.main()
