"""Tests for tools/release.py. Run by `make test`."""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402

SQUASH_BODY = """* perf(firmware): shrink the EP0 standard request handler

USB_EP0_SETUP was 786 bytes.

Co-Authored-By: Someone <x@example.com>

* feat(blob): add a MIDI opcode

MIDI (0x0E, 4 bytes).

* fix: keep the tests honest
"""


class ParseCommits(unittest.TestCase):
    def test_a_squash_merge_counts_each_squashed_commit(self):
        changes = release.parse_commit("perf(firmware): cut 870 bytes (#6)", SQUASH_BODY)
        self.assertEqual(
            [(c.type, c.scope, c.desc, c.pr) for c in changes],
            [
                ("perf", "firmware", "shrink the EP0 standard request handler", "6"),
                ("feat", "blob", "add a MIDI opcode", "6"),
                ("fix", None, "keep the tests honest", "6"),
            ],
        )

    def test_a_plain_commit_counts_its_subject(self):
        (c,) = release.parse_commit("fix(cli): say which port (#9)", "Because.\n")
        self.assertEqual(
            (c.type, c.scope, c.desc, c.pr, c.breaking),
            ("fix", "cli", "say which port", "9", False),
        )
        self.assertEqual(release.parse_commit("Merge branch 'x'", ""), [])
        self.assertEqual(release.parse_commit("update stuff", "* not conventional\n"), [])

    def test_breaking_changes_are_found_by_bang_or_footer(self):
        (c,) = release.parse_commit("feat(blob)!: new header", "")
        self.assertTrue(c.breaking)
        (c,) = release.parse_commit(
            "feat(blob): new header", "Body.\n\nBREAKING CHANGE: old firmware can't read it\n"
        )
        self.assertTrue(c.breaking)
        body = "* feat(blob): one\n\nBREAKING CHANGE: yes\n\n* feat(cli): two\n"
        self.assertEqual(
            [c.breaking for c in release.parse_commit("feat: both (#3)", body)], [True, False]
        )

    def test_the_bump_follows_the_biggest_change(self):
        def changes(*subjects):
            return [c for s in subjects for c in release.parse_commit(s, "")]

        self.assertEqual(
            release.bump("0.1.0", changes("docs: words", "ci: yaml", "chore: tidy")), None
        )
        self.assertEqual(release.bump("0.1.0", changes("fix: a", "perf: b")), "0.1.1")
        self.assertEqual(release.bump("0.1.3", changes("fix: a", "feat: b")), "0.2.0")
        self.assertEqual(
            release.bump("0.1.3", changes("feat!: b")), "0.2.0", "breaking is minor before 1.0"
        )
        self.assertEqual(release.bump("1.4.2", changes("feat!: b")), "2.0.0")
        self.assertEqual(release.bump("1.4.2", changes("feat: b")), "1.5.0")


class Writing(unittest.TestCase):
    def changes(self):
        return release.parse_commit("perf(firmware): cut (#6)", SQUASH_BODY) + release.parse_commit(
            "feat(cli)!: `push4 update` replaces itself (#7)", ""
        )

    def test_a_section_groups_by_kind_and_links_prs(self):
        text = release.section("0.2.0", "2026-12-19", self.changes())
        self.assertEqual(
            text,
            "## [0.2.0](https://github.com/armand1m/macropad/releases/tag/v0.2.0) - 2026-12-19\n\n"
            "### Breaking changes\n\n"
            "- **cli:** `push4 update` replaces itself ([#7](https://github.com/armand1m/macropad/pull/7))\n\n"
            "### Features\n\n"
            "- **blob:** add a MIDI opcode ([#6](https://github.com/armand1m/macropad/pull/6))\n\n"
            "### Fixes\n\n"
            "- keep the tests honest ([#6](https://github.com/armand1m/macropad/pull/6))\n\n"
            "### Performance\n\n"
            "- **firmware:** shrink the EP0 standard request handler ([#6](https://github.com/armand1m/macropad/pull/6))\n",
        )

    def test_the_changelog_keeps_old_sections_and_replaces_a_rerun(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "CHANGELOG.md"
            release.write_changelog(
                path, "0.1.0", "## [0.1.0](u) - 2026-01-01\n\n### Fixes\n\n- old\n"
            )
            release.write_changelog(
                path, "0.2.0", "## [0.2.0](u) - 2026-02-01\n\n### Fixes\n\n- first try\n"
            )
            release.write_changelog(
                path, "0.2.0", "## [0.2.0](u) - 2026-02-02\n\n### Fixes\n\n- second try\n"
            )
            text = path.read_text()
        self.assertTrue(text.startswith(release.CHANGELOG_HEAD))
        self.assertEqual([v for v, _ in release.split_changelog(text)[1]], ["0.2.0", "0.1.0"])
        self.assertNotIn("first try", text)
        notes = release.notes("0.2.0", text)
        self.assertTrue(
            notes.startswith("### Fixes\n\n- second try\n\n### Install or update"), notes
        )
        self.assertIn("`push4 update`", notes)
        with self.assertRaises(SystemExit):
            release.notes("9.9.9", text)

    def test_markdown_becomes_escaped_html(self):
        self.assertEqual(
            release.inline_html("**cli:** `a<b` & [#6](https://x/pull/6)"),
            '<b>cli:</b> <code>a&lt;b</code> &amp; <a href="https://x/pull/6" rel="noopener">#6</a>',
        )

    def test_the_site_shows_the_latest_changelog_section(self):
        """docs/index.html carries the block release.py would write for the newest version."""
        root = release.ROOT
        changelog = (root / "CHANGELOG.md").read_text()
        version, text = release.split_changelog(changelog)[1][0]
        date = text.split(" - ", 1)[1].split("\n", 1)[0]
        page = (root / "docs/index.html").read_text()
        start = page.index(release.SITE_START)
        end = page.index(release.SITE_END) + len(release.SITE_END)
        self.assertEqual(page[start:end], release.site_block(version, date, changelog))
        self.assertIn(f"What's new in <em>v{version}</em>", page)
        cargo = (root / "Cargo.toml").read_text()
        self.assertIn(
            f'version = "{version}"', cargo, "the newest changelog entry is the workspace version"
        )


class AgainstGit(unittest.TestCase):
    """plan and prepare on a throwaway copy of the repository's version files."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for rel in [
            "Cargo.toml",
            "Cargo.lock",
            "CHANGELOG.md",
            "docs/index.html",
            "editors/vscode/package.json",
            "editors/vscode/package-lock.json",
        ]:
            (self.tmp / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(release.ROOT / rel, self.tmp / rel)
        self.git("init", "-q", "-b", "main")
        self.git("add", "-A")
        self.commit("chore: start")
        self.git("tag", "v0.1.0")
        self.old_root, release.ROOT = release.ROOT, self.tmp

    def tearDown(self):
        release.ROOT = self.old_root
        shutil.rmtree(self.tmp)

    def git(self, *args):
        env = {
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@t",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@t",
        }
        subprocess.run(
            ["git", *args],
            cwd=self.tmp,
            check=True,
            capture_output=True,
            env={**env, "PATH": "/usr/bin:/bin"},
        )

    def commit(self, message, body=""):
        self.git("commit", "-q", "--allow-empty", "-m", message, *(["-m", body] if body else []))

    def test_plan_then_prepare_writes_one_consistent_release(self):
        self.assertIsNone(release.plan(), "nothing since the tag")
        self.commit("docs: typo (#7)")
        self.assertIsNone(release.plan())
        self.commit("fix(sim): a thing (#8)")
        self.assertEqual(release.plan(), "0.1.1")
        self.commit(
            "feat(cli): check for updates (#9)",
            "* feat(cli): check for updates\n\n* fix(cli): quieter\n",
        )
        self.assertEqual(release.plan(), "0.2.0")

        release.prepare("0.2.0", "2026-12-20")
        changelog = (self.tmp / "CHANGELOG.md").read_text()
        self.assertIn("## [0.2.0]", changelog)
        self.assertIn("- **cli:** check for updates ([#9]", changelog)
        self.assertIn("- **sim:** a thing ([#8]", changelog)
        self.assertNotIn("typo", changelog)
        self.assertIn("## [0.1.0]", changelog, "older releases stay")
        page = (self.tmp / "docs/index.html").read_text()
        self.assertIn("What's new in <em>v0.2.0</em>", page)
        self.assertIn('<time datetime="2026-12-20">December 20, 2026</time>', page)
        self.assertEqual(page.count(release.SITE_START), 1)

        # check-version.py reads the repository it lives in; run its checks on the copy.
        source = (self.old_root / "tools/check-version.py").read_text()
        (self.tmp / "tools").mkdir()
        (self.tmp / "tools/check-version.py").write_text(source)
        check = subprocess.run(
            [sys.executable, str(self.tmp / "tools/check-version.py"), "v0.2.0"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(check.returncode, 0, check.stdout + check.stderr)

        self.git("commit", "-qam", "chore(release): v0.2.0")
        self.git("tag", "v0.2.0")
        self.assertIsNone(release.plan(), "the release commit itself releases nothing")


if __name__ == "__main__":
    unittest.main()
