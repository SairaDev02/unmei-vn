#!/usr/bin/env python3
"""Logic tests for `scripts/bump-guide-links.py`.

The script cases run against a temporary tree. `RepositoryLinks` reads the
tracked guide to keep its repository docs links aligned with the workspace
version.
"""

import contextlib
import importlib.util
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package_lib import workspace_version  # noqa: E402

SCRIPT = Path(__file__).with_name("bump-guide-links.py")
ROOT = SCRIPT.resolve().parent.parent
REPO = "https://github.com/SairaDev02/unmei-vn"
REPO_DOCS_LINK = re.compile(rf"{re.escape(REPO)}/blob/v([^/\s)#]+)/docs/")
REPO_ROOT_DOC_LINK = re.compile(
    rf"{re.escape(REPO)}/blob/v([^/\s)#]+)/[^/\s)#]+\.md(?![A-Za-z0-9_/-]|\.[A-Za-z0-9])"
)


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

    def test_bumps_top_level_docs_and_guide_links_in_the_agent_guide(self):
        guide = f"{REPO}/blob/v0.2.0/docs/guide/write-your-first-pack.md#write"
        spec = f"{REPO}/blob/v0.2.0/docs/authoring-profile-spec.md"
        fmt = f"{REPO}/blob/v0.2.0/docs/language-pack-format.md#placeholders"
        placeholder = f"{REPO}/blob/v@@VERSION@@/docs/ui-plugin-format.md"
        other_repo = "https://github.com/bevyengine/bevy/blob/v0.19.1/docs/guide/x.md"
        non_docs = f"{REPO}/blob/v0.2.0/examples/demo-pack/pack.ron"
        self.write(
            "examples/demo-pack/AGENT-GUIDE.md",
            f"{guide}\n{spec}\n{fmt}\n{placeholder}\n{other_repo}\n{non_docs}\n",
        )
        self.seed_others("examples/demo-pack/AGENT-GUIDE.md")
        code, _, _ = self.run_main("0.3.0")
        self.assertEqual(code, 0)
        expected = "\n".join([
            f"{REPO}/blob/v0.3.0/docs/guide/write-your-first-pack.md#write",
            f"{REPO}/blob/v0.3.0/docs/authoring-profile-spec.md",
            f"{REPO}/blob/v0.3.0/docs/language-pack-format.md#placeholders",
            placeholder,
            other_repo,
            non_docs,
            "",
        ])
        self.assertEqual(
            (self.root / "examples/demo-pack/AGENT-GUIDE.md").read_text(encoding="utf-8"),
            expected,
        )

    def test_placeholder_links_other_repos_and_non_docs_paths_are_left_alone(self):
        placeholder = f"{REPO}/blob/v@@VERSION@@/docs/guide/troubleshooting.md"
        other = "https://github.com/bevyengine/bevy/blob/v0.19.1/docs/guide/x.md"
        non_docs = f"{REPO}/blob/v0.2.0/examples/demo-pack/pack.ron"
        spec = f"{REPO}/blob/v0.2.0/docs/keiko-spec.md"
        text = f"{placeholder}\n{other}\n{non_docs}\n{spec}\n{link('0.2.0')}\n"
        self.write("README.md", text)
        self.seed_others("README.md")
        self.run_main("0.2.1")
        expected = "\n".join([
            placeholder,
            other,
            non_docs,
            f"{REPO}/blob/v0.2.1/docs/keiko-spec.md",
            link("0.2.1"),
            "",
        ])
        self.assertEqual(
            (self.root / "README.md").read_text(encoding="utf-8"), expected
        )

    def test_bumps_root_level_doc_links_and_leaves_non_root_or_non_docs_paths_alone(self):
        glossary = f"{REPO}/blob/v0.2.0/GLOSSARY.md#content--packs"
        root_readme = f"{REPO}/blob/v0.2.0/README.md"
        nested_doc = f"{REPO}/blob/v0.2.0/examples/demo-pack/AGENT-GUIDE.md"
        root_non_doc = f"{REPO}/blob/v0.2.0/Cargo.toml"
        self.write(
            "engine/README.md",
            f"{glossary}\n{root_readme}\n{nested_doc}\n{root_non_doc}\n",
        )
        self.seed_others("engine/README.md")
        code, _, _ = self.run_main("0.3.0")
        self.assertEqual(code, 0)
        expected = "\n".join([
            f"{REPO}/blob/v0.3.0/GLOSSARY.md#content--packs",
            f"{REPO}/blob/v0.3.0/README.md",
            nested_doc,
            root_non_doc,
            "",
        ])
        self.assertEqual(
            (self.root / "engine/README.md").read_text(encoding="utf-8"), expected
        )

    def test_root_level_doc_link_alone_counts_as_tag_pinned(self):
        for name in self.module.FILES:
            self.write(name, "")
        self.write("engine/README.md", f"{REPO}/blob/v0.2.0/GLOSSARY.md#content--packs\n")
        code, _, err = self.run_main("0.3.0")
        self.assertEqual(code, 0, err)
        self.assertEqual(
            (self.root / "engine/README.md").read_text(encoding="utf-8"),
            f"{REPO}/blob/v0.3.0/GLOSSARY.md#content--packs\n",
        )

    def test_bumps_root_level_doc_link_before_sentence_punctuation(self):
        self.write(
            "engine/README.md",
            f"see {REPO}/blob/v0.2.0/GLOSSARY.md. Next\n",
        )
        self.seed_others("engine/README.md")
        code, _, _ = self.run_main("0.3.0")
        self.assertEqual(code, 0)
        self.assertEqual(
            (self.root / "engine/README.md").read_text(encoding="utf-8"),
            f"see {REPO}/blob/v0.3.0/GLOSSARY.md. Next\n",
        )

    def test_leaves_similar_root_suffixes_and_md_directories_alone(self):
        mdx = f"{REPO}/blob/v0.2.0/GLOSSARY.mdx"
        md_bak = f"{REPO}/blob/v0.2.0/GLOSSARY.md.bak"
        md_old = f"{REPO}/blob/v0.2.0/GLOSSARY.md_old"
        md_dir = f"{REPO}/blob/v0.2.0/dir.md/file"
        text = f"{mdx}\n{md_bak}\n{md_old}\n{md_dir}\n"
        self.write("engine/README.md", text)
        self.seed_others("engine/README.md")
        code, _, _ = self.run_main("0.3.0")
        self.assertEqual(code, 0)
        self.assertEqual(
            (self.root / "engine/README.md").read_text(encoding="utf-8"),
            text,
        )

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


class RepositoryLinks(unittest.TestCase):
    def test_agent_guide_uses_workspace_version_for_every_repo_docs_link(self):
        version = workspace_version((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
        text = (ROOT / "examples/demo-pack/AGENT-GUIDE.md").read_text(encoding="utf-8")
        self.assertNotIn("@@VERSION@@", text)
        versions = REPO_DOCS_LINK.findall(text)
        self.assertTrue(versions)
        self.assertEqual(set(versions), {version})

    def test_listed_files_use_workspace_version_for_root_level_doc_links(self):
        version = workspace_version((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
        for name in load_module().FILES:
            text = (ROOT / name).read_text(encoding="utf-8")
            for found in REPO_ROOT_DOC_LINK.findall(text):
                self.assertEqual(found, version, name)
        root_links = [
            found
            for name in load_module().FILES
            for found in REPO_ROOT_DOC_LINK.findall((ROOT / name).read_text(encoding="utf-8"))
        ]
        self.assertTrue(root_links)


if __name__ == "__main__":
    unittest.main()
