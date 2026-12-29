"""What a release has to run (release_scope.py): the list is right, what changed adds to it, and what cannot be told is everything.

    python3 -I backend/e2e/test_release_scope.py
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]

import release_scope as r  # noqa: E402


class List(unittest.TestCase):
    def test_every_name_is_a_scenario_and_what_one_side_lacks_says_why(self):
        self.assertEqual(r.unknown(r.scenarios()), [])

    def test_what_is_wrong_with_it_is_said(self):
        found = r.scenarios()
        for said, feature in (
            ("没有这样的 不是两边共用的场景", r.Feature("x", ("没有这样的",), (), ("tray",))),
            # The Windows machine would not run them.
            ("updates 不是两边共用的场景", r.Feature("x", ("updates",), (), ("tray",))),
            ("restart 不是只在 Mac 跑的场景", r.Feature("x", (), ("restart",), ("tray",))),
            ("big_diff 不是Windows 界面场景", r.Feature("x", ("restart",), (), ("big_diff",))),
            ("只在一边有，没有写原因", r.Feature("x", ("restart",))),
            ("只在一边有，没有写原因", r.Feature("x", (), (), ("tray",))),
            ("两边都有，不用写原因", r.Feature("x", ("restart",), (), ("tray",), "过时的原因")),
        ):
            with self.subTest(said):
                wrong = r.unknown(found, [feature])
                self.assertEqual(len(wrong), 1, wrong)
                self.assertIn(said, wrong[0])

    def test_the_scenarios_read_are_those_that_run(self):
        sys.path[:0] = [str(r.ROOT / "frontend" / "macos" / "e2e")]
        import scenarios
        found = r.scenarios()
        self.assertEqual(set(found.mac), {s.name for s in scenarios.SCENARIOS})
        self.assertEqual(set(found.service), {s.name for s in scenarios.SCENARIOS if not (s.app or s.mac or s.real)})

    def test_what_the_rules_name_is_there(self):
        found = r.scenarios()
        for rule in r.RULES:
            for asked, there in ((rule.mac, found.mac), (rule.window, found.window)):
                for one in asked:
                    self.assertTrue(r.named(there, [one]), f"{rule.name}：{one}")

    def test_every_file_of_the_product_has_a_rule(self):
        files = r.git(r.ROOT, "ls-files", "-z").split("\0")
        strange = [f for f in files if f and not r.OUTSIDE.search(f) and not r.INSTALL.search(f) and not any(re.search(rule.paths, f) for rule in r.RULES)]
        self.assertEqual(strange, [])


class Changed(unittest.TestCase):
    def setUp(self):
        self.repo = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.git("init", "-q")
        for folder in (r.MAC, r.WINDOWS):
            shutil.copytree(r.ROOT / folder, self.repo / folder, ignore=shutil.ignore_patterns("__pycache__"))
        self.released = self.change("backend/crates/janus-runs/src/old.rs")
        self.git("tag", "v2026.1.9")

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, *names):
        for name in names:
            (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
            with open(self.repo / name, "a", encoding="utf-8") as f:
                f.write("\n")

    def change(self, *names):
        self.write(*names)
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "change")
        return self.git("rev-parse", "HEAD")

    def more(self, *names):
        """What a change of these files adds to the list: (the Mac's, Windows' without the app, the Windows app's), and whether it installs."""
        p = r.plan(self.change(*names), repo=self.repo)
        self.assertFalse(p.whole, p.said)
        listed = ({n for f in r.FEATURES for n in f.shared + f.mac}, {n for f in r.FEATURES for n in f.shared}, {n for f in r.FEATURES for n in f.window})
        for need, have in zip((p.mac, p.service, p.window), listed):
            self.assertLessEqual(have, set(need))
        return [set(need) - have for need, have in zip((p.mac, p.service, p.window), listed)], p.install

    def test_the_list_alone_when_the_product_did_not_change(self):
        self.assertEqual(self.more("docs/index.md", "README.md", "backend/e2e/lib.py", "backend/crates/janus-runs/src/flow_tests/a.rs", "backend/crates/janus-steward/src/tests.rs"),
                         ([set(), set(), set()], False))

    def test_the_service_adds_on_both_systems_and_an_app_on_its_own(self):
        (mac, service, window), install = self.more("backend/crates/janus-steward/src/wechat/mod.rs")
        self.assertTrue({"wechat", "apple-apps"} <= mac and "wechat" in service and "apple-apps" not in service)
        self.assertEqual((window, install), (set(), False))
        self.git("tag", "v2026.1.10")
        (mac, service, window), _ = self.more("frontend/windows/src/Janus.Steward/A.cs")
        self.assertEqual((mac, service), (set(), set()))
        self.assertIn("wiki-files", window)
        self.git("tag", "v2026.1.11")
        (mac, service, window), _ = self.more("frontend/macos/Sources/JanusSteward/A.swift")
        self.assertIn("wechat", mac)
        self.assertEqual((service, window), (set(), set()))

    def test_a_file_of_scenarios_adds_those_in_it(self):
        self.assertEqual(self.more(f"{r.MAC}/journeys.py", f"{r.WINDOWS}/staying.py"),
                         ([{"usage"}, {"usage"}, {"tray-busy", "quit-consolidating", "only-one", "app-killed", "session-end"}], False))

    def test_real_models_are_asked_when_their_words_or_versions_change(self):
        self.assertFalse({n for n in self.more("backend/crates/janus-runs/src/queue.rs")[0][0] if n.startswith("real")})
        self.git("tag", "v2026.1.10")
        self.assertTrue({"real-critique", "real-pi", "real-recruiter", "real-hub-codex"} <= self.more("backend/crates/janus-agents/src/runtimes/mod.rs")[0][0])
        self.git("tag", "v2026.1.11")
        real = {n for n in self.more("backend/crates/janus-assets/sidecar/package-lock.json")[0][0] if n.startswith("real")}
        self.assertEqual(real, {"real-steward-lines", "real-steward-fold", "real-steward-wiki", "real-steward-long"})

    def test_windows_is_installed_when_what_makes_or_updates_it_changed(self):
        for n, name in enumerate(("frontend/windows/scripts/package.py", "frontend/windows/e2e/install.py", "frontend/windows/src/Janus.Platform/Updater.cs", "backend/Cargo.lock",
                                  "frontend/windows/Directory.Packages.props", "frontend/windows/src/Janus.Shell/packages.lock.json"), 10):
            with self.subTest(name):
                self.assertTrue(self.more(name)[1])
                self.git("tag", f"v2026.1.{n}")

    def test_what_moved_counts_where_it_was_too(self):
        (self.repo / "backend/e2e").mkdir()
        self.git("mv", "backend/crates/janus-runs/src/old.rs", "backend/e2e/old.rs")
        self.assertIn("critique", self.more()[0][0])

    def test_what_cannot_be_told_is_everything(self):
        found = r.scenarios()
        commit = self.change("backend/crates/janus-new/src/lib.rs")
        for said, p in (("没有规则认得 backend/crates/janus-new/src/lib.rs", r.plan(commit, repo=self.repo)), ("--all", r.plan(commit, True, self.repo)),
                        ("没有上一个稳定版", r.plan(self.released, repo=self.repo))):
            with self.subTest(said):
                self.assertIn(said, p.said[0])
                self.assertEqual((p.whole, p.install, p.windows()), (True, True, []))
                self.assertEqual((set(p.mac), set(p.service), set(p.window)), (set(found.mac), set(found.service), set(found.window)))

    def test_since_the_newest_stable_release_before_the_commit(self):
        self.change("docs/a.md")
        self.git("tag", "v2026.1.10")
        commit = self.change("docs/b.md")
        # By number and not by letters; a candidate, one of the commit itself and one elsewhere are not it.
        self.git("tag", "v2026.2.1-rc.1", "HEAD")
        self.git("tag", "v2026.1.10.1", "HEAD")
        self.git("checkout", "-q", "-b", "other", self.released)
        self.change("docs/c.md")
        self.git("tag", "v2026.3.1")
        self.assertEqual(r.last_release(commit, self.repo), "v2026.1.10")

    def test_the_working_tree_counts_as_it_is(self):
        self.change("docs/a.md")
        self.write("backend/crates/janus-steward/src/new.rs")
        self.assertIn("wechat", r.plan(repo=self.repo).mac)
        self.assertNotIn("wechat", r.plan("HEAD", repo=self.repo).mac)


if __name__ == "__main__":
    unittest.main()
