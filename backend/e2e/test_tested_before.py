#!/usr/bin/env python3
"""Tests of when a push to main is not tested again (`.github/scripts/tested_before.py`), and that the workflows go by it. GitHub is a stand-in
`gh` that answers from a file. Run: `python3 -I backend/e2e/test_tested_before.py`.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
SHA, OTHER = "a" * 40, "b" * 40
GH = '''#!%s -I
import json, os, sys
said = json.load(open(os.environ["GH_SAYS"])).get(sys.argv[2])
if said is None: sys.exit("HTTP 502")
print(said if isinstance(said, str) else json.dumps(said))
''' % sys.executable
RUNS = f"repos/o/r/actions/workflows/windows.yml/runs?head_sha={SHA}&event=push&per_page=100"


def run(n=1, **changed):
    return {"id": n, "status": "completed", "conclusion": "success", "head_sha": SHA, "event": "push", "head_branch": "win/next", "html_url": f"https://github.com/o/r/actions/runs/{n}", **changed}


def jobs(**ended):
    listed = [{"name": name.replace("_", " "), "conclusion": how} for name, how in {"Clippy": "success", "Build": "success", "Real_agents": "skipped", **ended}.items()]
    return {"total_count": len(listed), "jobs": listed}


# As a run that was left out ends: green, with nothing run but the question.
LEFT_OUT = jobs(**{"Tested before / Look for a run of this commit": "success"}, Clippy="skipped", Build="skipped")


class TestedBefore(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-tested-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        (self.tmp / "gh").write_text(GH, encoding="utf-8")
        (self.tmp / "gh").chmod(0o755)

    def look(self, runs, of=None, says=None, **env):
        """Whether the jobs are left out, and what the page of the run says; `of` has the jobs of a run by its number."""
        said = {RUNS: {"workflow_runs": runs}, **{f"repos/o/r/actions/runs/{n}/jobs?filter=latest&per_page=100": j for n, j in (of or {1: jobs()}).items()}, **(says or {})}
        (self.tmp / "says").write_text(json.dumps(said), encoding="utf-8")
        for name in ("output", "summary"):
            (self.tmp / name).write_text("")
        given = {**os.environ, "PATH": f"{self.tmp}{os.pathsep}{os.environ['PATH']}", "GH_SAYS": str(self.tmp / "says"),
                 "GITHUB_REPOSITORY": "o/r", "GITHUB_SHA": SHA, "GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/main", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": "9",
                 "GITHUB_WORKFLOW_REF": "o/r/.github/workflows/windows.yml@refs/heads/main", "GITHUB_OUTPUT": str(self.tmp / "output"), "GITHUB_STEP_SUMMARY": str(self.tmp / "summary"), **env}
        done = subprocess.run([sys.executable, "-I", ROOT / ".github/scripts/tested_before.py", "--by-hand", "Real agents"],
                              env={name: value for name, value in given.items() if value is not None}, capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(done.returncode, 0, done.stderr)
        output = (self.tmp / "output").read_text()
        self.assertIn(output, ("", "tested=true\n"))
        return output != "", (self.tmp / "summary").read_text(encoding="utf-8")

    def test_a_commit_that_passed_as_a_whole_is_not_tested_again(self):
        left_out, said = self.look([run(9, status="in_progress", conclusion=None, head_branch="main"), run()])
        self.assertTrue(left_out)
        self.assertIn("没有重跑测试", said)
        self.assertIn("(https://github.com/o/r/actions/runs/1)", said)

    def test_anything_less_is(self):
        for why, runs, of in (
            ("没有整套通过的记录", [], {}),
            ("取消", [run(conclusion="cancelled")], None),
            ("失败", [run(conclusion="failure")], None),
            ("超时", [run(conclusion="timed_out")], None),
            ("还没跑完", [run(status="in_progress", conclusion=None)], None),
            ("还没跑完", [run(status="queued", conclusion=None)], None),
            ("没有跑或没有通过：Build", [run()], {1: jobs(Build="skipped")}),
            ("没有跑或没有通过：Build", [run()], {1: jobs(Build="failure")}),
            ("没有跑或没有通过：Real agents", [run()], {1: jobs(Real_agents="failure")}),
            ("任务没有列全", [run()], {1: {**jobs(), "total_count": 101}}),
            ("任务没有列全", [run()], {1: {"total_count": 0, "jobs": []}}),
            # GitHub is asked for this commit and for pushes alone; what it answers is looked at all the same.
            ("没有整套通过的记录", [run(head_sha=OTHER)], None),
            ("没有整套通过的记录", [run(event="workflow_dispatch")], None),
            ("没有整套通过的记录", [run(event="pull_request")], None),
        ):
            with self.subTest(why, runs=runs):
                left_out, said = self.look(runs, of)
                self.assertFalse(left_out)
                self.assertIn(why, said)
                self.assertIn("照常跑", said)

    def test_a_run_that_was_left_out_proves_nothing_by_itself(self):
        self.assertFalse(self.look([run(2)], {2: LEFT_OUT})[0])
        left_out, said = self.look([run(2), run()], {1: jobs(), 2: LEFT_OUT})
        self.assertTrue(left_out)
        self.assertIn("runs/1)", said)

    def test_no_answer_is_no_proof(self):
        of = "repos/o/r/actions/runs/1/jobs?filter=latest&per_page=100"
        for says in ({RUNS: None}, {of: None}, {RUNS: "<html>"}, {RUNS: {"message": "Not Found"}}, {RUNS: {"workflow_runs": None}}, {of: {"jobs": [{}], "total_count": 1}}, {of: "[]"}):
            with self.subTest(says):
                left_out, said = self.look([run()], says=says)
                self.assertFalse(left_out)
                self.assertIn("查不到", said)
        self.assertFalse(self.look([run()], PATH="/nowhere")[0])
        self.assertFalse(self.look([run()], GITHUB_WORKFLOW_REF=None)[0])

    def test_who_asks_for_the_tests_gets_them(self):
        for env in ({"GITHUB_EVENT_NAME": "workflow_dispatch"}, {"GITHUB_RUN_ATTEMPT": "2"}, {"GITHUB_REF": "refs/heads/win/next"}, {"GITHUB_REF": "refs/tags/main"}):
            with self.subTest(env):
                self.assertFalse(self.look([run()], **env)[0])


class Workflows(unittest.TestCase):
    def test_every_job_waits_for_the_answer(self):
        for name in ("windows", "windows-app", "windows-package"):
            text = (ROOT / ".github/workflows" / f"{name}.yml").read_text(encoding="utf-8").split("\njobs:\n")[1]
            parts = re.split(r"(?m)^  ([\w-]+):\n", text)[1:]
            jobs_ = dict(zip(parts[::2], parts[1::2]))
            before = jobs_.pop("before")
            self.assertIn("    uses: ./.github/workflows/tested-before.yml\n", before)
            by_hand = [re.search("name: (.+)", job)[1] for job in jobs_.values() if "\n    if: github.event_name == 'workflow_dispatch'\n" in job]
            self.assertEqual(re.findall(r"by-hand: ([^}]+) \}", before), by_hand)
            for job, body in jobs_.items():
                with self.subTest(f"{name} {job}"):
                    needs = re.search(r"(?m)^    needs: \[?([^\]\n]+)", body)[1].split(", ")
                    # The first ones go by the answer; one that needs a job that was left out is left out too.
                    self.assertEqual("before" in needs, "\n    if: needs.before.outputs.tested != 'true'\n" in body)
                    self.assertTrue(set(needs) <= {"before", *jobs_})


if __name__ == "__main__":
    unittest.main()
