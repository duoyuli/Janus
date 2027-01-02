"""What runs before a merge (changed.py): the scenarios that changed, one for each changed helper, and what stands for each part of the product.

    python3 -I backend/e2e/test_changed.py
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]

import changed as c  # noqa: E402
import release_scope as r  # noqa: E402

ONE = '''from scenarios import scenario
SIZE = 3


def helper(ctx):
    return SIZE


def alone(ctx):
    return 1


@scenario("a")
def a(ctx, c):
    helper(ctx)


@scenario("b", own=True)
def b(ctx, c):
    helper(ctx)


@scenario("lone")
def lone(ctx, c):
    alone(ctx)
'''
TWO = '''from scenarios.one import helper as help_
from scenarios import scenario


@scenario("two")
def two(ctx, c):
    help_(ctx)
'''


class Touched(unittest.TestCase):
    def of(self, one=ONE, two=TWO):
        return c.touched({"one.py": ONE, "two.py": TWO}, {"one.py": one, "two.py": two})

    def test_nothing_when_only_what_is_said_of_it_changed(self):
        self.assertEqual(self.of("# a comment\n" + ONE), (set(), set()))

    def test_a_scenario_that_changed_runs_and_not_its_file(self):
        self.assertEqual(self.of(ONE.replace("    alone(ctx)", "    alone(ctx) + 1")), ({"lone"}, set()))
        self.assertEqual(self.of(ONE.replace('"b", own=True', '"b"')), ({"b"}, set()))
        self.assertEqual(self.of(ONE + '\n\n@scenario("new")\ndef new(ctx, c):\n    pass\n'), ({"new"}, set()))

    def test_a_helper_that_changed_is_shown_by_one_that_uses_it(self):
        self.assertEqual(self.of(ONE.replace("return SIZE", "return SIZE + 1")), (set(), {"a"}))
        # What the helper uses, too.
        self.assertEqual(self.of(ONE.replace("SIZE = 3", "SIZE = 4")), (set(), {"a"}))
        # Not again when one that changed uses it.
        self.assertEqual(self.of(ONE.replace("return SIZE", "return SIZE + 1"), TWO.replace("help_(ctx)", "help_(ctx) + 1")), ({"two"}, set()))

    def test_a_helper_used_only_elsewhere(self):
        only = ONE.replace("    helper(ctx)", "    pass")
        self.assertEqual(c.touched({"one.py": only, "two.py": TWO}, {"one.py": only.replace("return SIZE", "return 9"), "two.py": TWO}), (set(), {"two"}))

    def test_a_change_that_shows_in_neither_gives_the_first(self):
        self.assertEqual(self.of(ONE.replace("from scenarios import scenario", "from scenarios import scenario\nimport os")), (set(), {"a"}))
        self.assertEqual(self.of(ONE.replace("def alone(ctx):\n    return 1\n", "")), (set(), {"a"}))


class Choosing(unittest.TestCase):
    def setUp(self):
        self.repo = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.git("init", "-q")
        for folder in (r.MAC, r.WINDOWS):
            shutil.copytree(r.ROOT / folder, self.repo / folder, ignore=shutil.ignore_patterns("__pycache__"))
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def choose(self, *names):
        for name in names:
            (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
            with open(self.repo / name, "a", encoding="utf-8") as f:
                f.write("\n")
        return c.choose(self.base, self.repo)[1]

    def test_each_part_by_the_few_that_stand_for_it(self):
        chosen = self.choose("backend/crates/janus-steward/src/channels/mod.rs")
        self.assertEqual((chosen.mac, chosen.windows, chosen.commands), ({"wechat", "telegram"}, set(), []))
        chosen = self.choose("backend/crates/janus-steward/src/channels/give.rs")
        self.assertEqual((chosen.mac, chosen.windows, chosen.commands), ({"wechat", "telegram", "steward-files"}, set(), []))
        # The Windows app's own files ask for its own scenarios.
        chosen = self.choose("frontend/windows/src/Janus.Solos/MemoryPage.cs")
        self.assertEqual((chosen.mac, chosen.windows), ({"wechat", "telegram", "steward-files"}, {"window:memory"}))

    def test_an_app_does_not_ask_for_the_other(self):
        chosen = self.choose("frontend/macos/Sources/JanusSolos/MemoryView.swift")
        self.assertEqual((chosen.mac, chosen.windows, chosen.commands), ({"memory"}, set(), [c.BUILD]))

    def test_each_system_is_told_of_its_own_files(self):
        chosen = self.choose("frontend/macos/Sources/JanusPeople/WhoPicker.swift", "frontend/windows/src/Janus.People/WhoPicker.cs")
        self.assertIn("WhoPicker.swift）", chosen.said["mac"][-1])
        self.assertIn("（frontend/windows/src/Janus.People/WhoPicker.cs）", chosen.said["windows"][-1])

    def test_what_meets_the_system_runs_on_both(self):
        chosen = self.choose("backend/crates/janus-base/src/process.rs")
        self.assertIn("processes", chosen.mac)
        self.assertEqual(chosen.windows, {"scenarios:processes", "scenarios:repo-subfolder"})

    def test_other_tests_of_what_changed(self):
        chosen = self.choose("backend/crates/janus-migrations/src/lib.rs", "backend/e2e/upgrade.py", "backend/testdata/replies.json", "frontend/windows/e2e/install.py")
        self.assertEqual(chosen.commands, [c.BUILD, r.UPGRADE])
        self.assertEqual(chosen.windows, {"install"})

    def test_documents_ask_for_nothing_and_what_no_one_knows_is_said(self):
        chosen = self.choose("docs/index.md", "backend/crates/janus-new/src/lib.rs")
        self.assertEqual((chosen.mac, chosen.windows, chosen.commands, chosen.unknown), (set(), set(), [], ["backend/crates/janus-new/src/lib.rs"]))
        self.assertIn("⚠ 不知道属于哪一块、没有据此加场景的文件：backend/crates/janus-new/src/lib.rs", c.told(self.base, [], chosen))

    def test_what_runs(self):
        chosen = self.choose("backend/crates/janus-assets/employees/recruiter.md", "frontend/windows/src/Janus.Solos/LoopsPage.cs", "backend/crates/janus-store/src/lib.rs")
        self.assertEqual([command for _, command, _ in c.commands(chosen, "abc", None, "/o")],
                         ["just e2e-upgrade", "just e2e-product --real --only real-recruiter --only restart", "just e2e-windows run abc --only window:loops --out /o"])
        self.assertEqual([kind for _, _, kind in c.commands(chosen, "abc", "mac", "/o")], [None, "mac"])
        self.assertEqual([kind for _, _, kind in c.commands(chosen, "abc", "windows", "/o")], ["windows"])

    def test_how_the_scenarios_of_windows_ended(self):
        at = self.repo / "out" / "report" / "window"
        at.mkdir(parents=True)
        (at / "report.json").write_text(json.dumps({"scenarios": [{"name": "a", "error": None, "checks": [{"ok": True}]}, {"name": "b", "error": None, "checks": [{"ok": False}]},
                                                                  {"name": "c", "error": "x", "checks": []}]}))
        self.assertEqual(c.outcome("windows", [], str(self.repo / "out")), {"a": True, "b": False, "c": False})


if __name__ == "__main__":
    unittest.main()
