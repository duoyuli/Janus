"""What the acceptance runs (release_scope.py): the list is right, only what is risky adds to it, and every file of the product belongs somewhere.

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
from unittest import mock

sys.dont_write_bytecode = True
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]

import release_scope as r  # noqa: E402


class List(unittest.TestCase):
    def test_every_name_is_a_scenario_and_what_one_side_lacks_says_why(self):
        self.assertEqual(r.unknown(r.scenarios()), [])

    def test_what_is_wrong_with_it_is_said(self):
        found = r.scenarios()
        for said, feature in (
            ("没有这样的 不是Mac 场景", r.Feature("x", ("没有这样的",), (), ("tray",))),
            # The Windows machine would not run them.
            ("updates 不是 Windows 不开界面能跑的场景", r.Feature("x", ("updates",), ("updates",))),
            ("big_diff 不是 Windows 界面场景", r.Feature("x", ("restart",), (), ("big_diff",))),
            ("只在一边有，没有写原因", r.Feature("x", ("restart",))),
            ("只在一边有，没有写原因", r.Feature("x", (), (), ("tray",))),
            ("两边都有，不用写原因", r.Feature("x", ("restart",), (), ("tray",), "过时的原因")),
            ("两边都有，不用写原因", r.Feature("x", ("restart",), ("restart",), (), "过时的原因")),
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
        for rule in (*r.RISKS, *r.AREAS, r.DRIVING):
            for asked, there in ((rule.mac, found.mac), (rule.service, found.service), (getattr(rule, "window", ()), found.window)):
                self.assertEqual([one for one in asked if one not in there], [], rule.name)

    def test_what_a_risk_adds_is_not_on_the_list(self):
        listed = {n for f in r.FEATURES for n in f.mac}
        self.assertEqual([n for risk in r.RISKS for n in risk.mac if n in listed], [])

    def test_every_file_of_the_product_belongs_somewhere_and_no_rule_is_left_over(self):
        files = [f for f in r.git(r.ROOT, "ls-files", "-z").split("\0") if f]
        product = [f for f in files if not r.OUTSIDE.search(f)]
        self.assertEqual([f for f in product if not r.area(f)], [])
        self.assertEqual({a.name for a in r.AREAS} - {r.area(f).name for f in product}, set())
        for risk in r.RISKS:
            # Each folder and file it names, or it watches over something that is gone.
            self.assertTrue(any(re.search(risk.paths, f) for f in product), risk.name)

    def test_the_narrow_part_comes_before_the_wide_one(self):
        for name, path in (("管家：聊天渠道", "backend/crates/janus-steward/src/channels/mod.rs"), ("管家：聊天渠道", "frontend/windows/src/Janus.Steward/ChannelSection.cs"),
                           ("管家", "backend/crates/janus-steward/src/lib.rs"), ("会话", "backend/crates/janus-session/src/acp/updates.rs"), ("更新", "frontend/windows/src/Janus.Platform/Updater.cs"),
                           ("存储的数据和迁移", "backend/crates/janus-migrations/src/steps/steward.rs"), ("进程、路径和系统", "backend/crates/janus-base/src/files.rs")):
            with self.subTest(path):
                self.assertEqual(r.area(path).name, name)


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
        listed = [{n for f in r.FEATURES for n in getattr(f, kind)} for kind in ("mac", "service", "window")]
        for need, have in zip((p.mac, p.service, p.window), listed):
            self.assertLessEqual(have, set(need))
        return [set(need) - have for need, have in zip((p.mac, p.service, p.window), listed)], p.install

    def test_the_list_alone_for_all_that_is_not_risky(self):
        self.assertEqual(self.more("docs/index.md", "README.md", "backend/e2e/lib.py", "backend/crates/janus-runs/src/flow_tests/a.rs", "backend/crates/janus-steward/src/follow_ups.rs",
                                   "frontend/macos/Sources/JanusSteward/A.swift", "frontend/windows/src/Janus.Steward/A.cs", f"{r.MAC}/journeys.py", f"{r.WINDOWS}/staying.py", f"{r.WINDOWS}/updating.py"),
                         ([set(), set(), set()], False))

    def test_what_is_risky_adds_what_finds_it_out(self):
        env = {"host-env", "repo-subfolder"}
        for n, (name, mac, service) in enumerate((
            ("backend/crates/janus-runs/src/orchestrator/prompts.rs", {"real"}, set()),
            ("backend/crates/janus-session/src/acp/client.rs", {"real"}, set()),
            ("backend/crates/janus-solos/src/dispatch/guide.rs", {"real-hub-claude"}, set()),
            ("backend/crates/janus-assets/sidecar/package-lock.json", {"real-steward-lines", "real-steward-fold"}, set()),
            ("backend/crates/janus-steward/src/wiki/edit.rs", {"real-steward-wiki"}, set()),
            ("backend/crates/janus-steward/src/agent/earlier.rs", {"real-steward-long"}, set()),
            ("backend/crates/janus-agents/src/runtimes/mod.rs", {"real", *env}, env),
            ("backend/crates/janus-base/src/sys/windows/process.rs", env, env),
        ), 10):
            with self.subTest(name):
                self.assertEqual(self.more(name), ([mac, service, set()], False))
                self.git("tag", f"v2026.1.{n}")

    def test_windows_is_installed_when_what_makes_or_updates_it_changed(self):
        for n, name in enumerate(("frontend/windows/scripts/package.py", "frontend/windows/src/Janus.Platform/Updater.cs", "backend/Cargo.lock",
                                  "frontend/windows/Directory.Packages.props", "frontend/windows/src/Janus.Shell/packages.lock.json"), 10):
            with self.subTest(name):
                self.assertTrue(self.more(name)[1])
                self.git("tag", f"v2026.1.{n}")

    def test_what_moved_counts_where_it_was_too(self):
        (self.repo / "backend/e2e").mkdir()
        self.change("backend/crates/janus-runs/src/queue.rs")
        self.git("tag", "v2026.1.10")
        self.git("mv", "backend/crates/janus-runs/src/queue.rs", "backend/e2e/old.rs")
        self.assertIn("real", self.more()[0][0])

    def test_what_cannot_be_told_is_everything(self):
        found = r.scenarios()
        commit = self.change("docs/a.md")
        for said, p in (("--all", r.plan(commit, True, self.repo)),
                        ("没有上一个稳定版", r.plan(self.released, repo=self.repo))):
            with self.subTest(said):
                self.assertIn(said, p.said[0])
                self.assertEqual((p.whole, p.install, p.windows()), (True, True, []))
                self.assertEqual((set(p.mac), set(p.service), set(p.window)), (set(found.mac), set(found.service), set(found.window)))

    def test_a_file_no_one_knows_is_named_and_adds_nothing(self):
        p = r.plan(self.change("backend/crates/janus-new/src/lib.rs"), repo=self.repo)
        self.assertIn("backend/crates/janus-new/src/lib.rs", next(s for s in p.said if s.startswith("⚠")))
        self.assertFalse(p.whole)
        self.assertEqual(len(p.window), len({n for f in r.FEATURES for n in f.window}))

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
        self.write("backend/crates/janus-solos/src/dispatch/new.rs")
        self.assertIn("real-hub-claude", r.plan(repo=self.repo).mac)
        self.assertNotIn("real-hub-claude", r.plan("HEAD", repo=self.repo).mac)


class Whole(unittest.TestCase):
    def test_a_week_without_everything_is_said(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(r, "WHOLE_RUN", Path(tmp, "a", "b.json")):
            self.assertIn("没有全套通过的记录", r.overdue("Mac", r.last_whole(), "x"))
            r.note_whole("abc")
            self.assertIsNone(r.overdue("Mac", r.last_whole(), "x"))
            self.assertIn("上次全套是 8 天前，每周要跑一次：x", r.overdue("Mac", r.last_whole() - 8 * 86400 - 5, "x"))
            r.WHOLE_RUN.write_text("{}")
            self.assertIsNone(r.last_whole())


if __name__ == "__main__":
    unittest.main()
