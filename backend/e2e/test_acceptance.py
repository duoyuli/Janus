#!/usr/bin/env python3
"""Tests of the acceptance on GitHub's Windows machines (`windows/acceptance.py`): who runs what, and when the report of it all says that it passed.
They start nothing. Run: `python3 -I backend/e2e/test_acceptance.py`.
"""

import json
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE / "windows")]
import acceptance as a  # noqa: E402
import release_scope  # noqa: E402

WORKFLOW = (HERE.parents[1] / ".github/workflows/windows-acceptance.yml").read_text(encoding="utf-8")
SCOPE = release_scope.Plan([], [f"s{n}" for n in range(30)], [f"w{n}" for n in range(20)], True, False)
ENV = {"GITHUB_SHA": "c" * 40, "GITHUB_EVENT_NAME": "push", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": "7", "GITHUB_REPOSITORY": "o/r", "GITHUB_SERVER_URL": "https://g", "WHOLE": "false", "BEGAN": "0"}


class Machines(unittest.TestCase):
    def test_everything_a_release_needs_is_run_by_one_machine(self):
        found = a.machines(SCOPE)
        self.assertEqual(sorted(name for m in found for name in m["only"]), sorted(SCOPE.service + SCOPE.window))
        self.assertLessEqual(max(len(m["only"]) for m in found if m["steps"] == ["window"]), a.EACH["window"])
        self.assertEqual(len({m["name"] for m in found}), len(found))
        # The workflow has the two for installing.
        apart = {step for asked in re.findall(r"MACHINE: '(.+)'", WORKFLOW) for step in json.loads(asked)["steps"]}
        self.assertEqual({step for m in found for step in m["steps"]} | apart, set(SCOPE.needs("windows")["steps"]))
        self.assertEqual(apart, {"pack", "install"})

    def test_it_is_not_run_again_only_when_that_had_all_of_it(self):
        ran = {"steps": SCOPE.needs("windows")["steps"], "scenarios": SCOPE.service, "window": SCOPE.window}
        for summary, tested in (({"ran": ran}, True), ({"ran": {**ran, "window": ["w0"]}}, False), (None, False)):
            found = a.ci_passed.Covered("b" * 40, "u", summary) if summary else None
            with self.subTest(tested), mock.patch.object(a.release_scope, "plan", return_value=SCOPE), mock.patch.object(a.ci_passed, "covered", return_value=(found, "因为")):
                said, why = a.plan(ENV)
                self.assertEqual(said == ["tested=true"], tested)
                if not tested:
                    self.assertEqual(json.loads(dict(one.split("=", 1) for one in said)["needs"]), SCOPE.needs("windows"))

    def test_every_week_and_when_asked_it_is_all_there_is(self):
        for env, whole in (({}, False), ({"GITHUB_EVENT_NAME": "schedule"}, True), ({"GITHUB_EVENT_NAME": "workflow_dispatch", "WHOLE": "true"}, True), ({"GITHUB_EVENT_NAME": "workflow_dispatch"}, False)):
            with self.subTest(env), mock.patch.object(a.release_scope, "plan", return_value=SCOPE) as plan, mock.patch.object(a.ci_passed, "covered", return_value=(None, "")):
                self.assertIn(f"whole={json.dumps(whole)}", a.plan({**ENV, **env})[0])
                self.assertEqual(plan.call_args.args, (ENV["GITHUB_SHA"], whole))


class Run(unittest.TestCase):
    def run_(self, machine, *fail):
        ran = []

        def call(argv, **_):
            ran.append(os.path.basename(argv[1]))
            return mock.Mock(returncode=ran[-1] in fail)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(a, "OUT", Path(tmp)), mock.patch.dict(os.environ, {"RUNNER_TEMP": tmp}), mock.patch("builtins.print"):
            fine = a.run(machine, call)
            return fine, ran, json.loads((Path(tmp) / "piece.json").read_text(encoding="utf-8"))

    def test_a_step_that_failed_does_not_hold_up_the_next(self):
        fine, ran, said = self.run_({"name": "data", "steps": ["start", "upgrade"], "only": []}, "start.py")
        self.assertEqual((fine, ran), (False, ["tests.py", "start.py", "upgrade.py"]))
        self.assertEqual([(s["id"], s["passed"]) for s in said["steps"]], [("start", False), ("upgrade", True)])

    def test_every_step_has_commands(self):
        for step in SCOPE.needs("windows")["steps"]:
            with self.subTest(step):
                self.assertTrue(self.run_({"name": step, "steps": [step], "only": ["x"]})[0])


class Report(unittest.TestCase):
    NEEDS = {"steps": ["start", "window"], "scenarios": [], "window": ["a", "b"]}

    def report(self, *pieces, **env):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(a.reports, "known", return_value=[]):
            passed, words = a.report(pieces, self.NEEDS, {**ENV, **env}, Path(tmp, "s"))
            said = json.loads(Path(tmp, "s").read_text(encoding="utf-8"))
        self.assertEqual(said["passed"], passed)
        return said, words

    @staticmethod
    def piece(step, *window, passed=True, flaky=()):
        return {"steps": [{"id": step, "name": step, "command": "x", "seconds": 61, "passed": passed}], "scenarios": [], "window": window, "flaky": {name: ["坏了"] for name in flaky}}

    def test_it_puts_the_pieces_together(self):
        said, words = self.report(self.piece("window", "a"), self.piece("window", "b", flaky=["b"]), self.piece("start"))
        self.assertEqual(said["ran"], self.NEEDS)
        self.assertEqual((said["passed"], said["system"], said["commit"], said["args"], said["flaky"], said["run"]), (True, "windows", "c" * 40, [], ["b"], "https://g/o/r/actions/runs/7"))
        self.assertIn("**偶发**，第一次没过、单独再跑才过：b：坏了", words)
        self.assertEqual(self.report(WHOLE="true")[0]["args"], ["--all"])

    def test_a_piece_that_failed_or_did_not_come_is_a_failure(self):
        a_, b, start = self.piece("window", "a"), self.piece("window", "b"), self.piece("start")
        for pieces, said in (((), "start、window"), ((a_, start), "没有结果**：b"), ((a_, b), "没有结果**：start"), ((a_, b, self.piece("start", passed=False)), "| start | 没通过")):
            with self.subTest(said):
                summary, words = self.report(*pieces)
                self.assertFalse(summary["passed"])
                self.assertIn(said, words)


if __name__ == "__main__":
    unittest.main()
