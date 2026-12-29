#!/usr/bin/env python3
"""Tests of when a push to main is not tested again (`.github/scripts/ci_passed.py`), and that ci.yml and ci-mac.yml go by it. GitHub is a stand-in `gh` that
answers from a file. Run: `python3 -I backend/e2e/test_ci_passed.py`.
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
SHA, KEY = "a" * 40, "windows-crates-1"
RUNS, MAC_RUNS = (f"repos/o/r/actions/workflows/{name}/runs?head_sha={SHA}&event=push&per_page=100" for name in ("ci.yml", "ci-mac.yml"))
CACHES = f"repos/o/r/actions/caches?ref=refs/heads/main&per_page=100&key={KEY}"
GH = """#!/bin/sh
exec "$PYTHON" -I -c 'import json, os, sys
said = json.load(open(os.environ["SAYS"])).get(sys.argv[2])
sys.exit("HTTP 502") if said is None else print(said if isinstance(said, str) else json.dumps(said))' "$@"
"""


def run(at=1, **more):
    return {"id": at, "status": "completed", "conclusion": "success", "head_sha": SHA, "event": "push", "head_branch": "ci/next", "html_url": f"https://github.com/o/r/actions/runs/{at}", **more}


def jobs(*conclusions):
    said = [{"name": f"job {n}", "conclusion": one} for n, one in enumerate(conclusions or ("success", "success"))]
    return {"total_count": len(said), "jobs": said}


def on_a_mac(mac, no_mac):
    """The jobs of a run of ci-mac.yml, by how its two ended."""
    return {"total_count": 3, "jobs": [{"name": name, "conclusion": one} for name, one in (("Tested before", "success"), ("Lint, build and test (Mac)", mac), ("No Mac was free", no_mac))]}


class Passed(unittest.TestCase):
    def look(self, runs=(), of=None, caches=(KEY,), says=None, asks=("--cache", KEY), **env):
        """What it answers, and what it says; `of` is the jobs of each run, by its id."""
        said = {MAC_RUNS if "ci-mac.yml" in asks else RUNS: {"workflow_runs": list(runs)}, CACHES: {"actions_caches": [{"key": key} for key in caches]},
                **{f"repos/o/r/actions/runs/{at}/jobs?filter=latest&per_page=100": one for at, one in (of or {1: jobs()}).items()}, **(says or {})}
        with tempfile.TemporaryDirectory() as tmp:
            at = Path(tmp)
            (at / "gh").write_text(GH)
            (at / "gh").chmod(0o755)
            (at / "says").write_text(json.dumps(said))
            env = {"PATH": f"{tmp}:{os.environ['PATH']}", "PYTHON": sys.executable, "SAYS": str(at / "says"), "GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/main",
                   "GITHUB_RUN_ATTEMPT": "1", "GITHUB_REPOSITORY": "o/r", "GITHUB_SHA": SHA, "GITHUB_OUTPUT": str(at / "output"), "GITHUB_STEP_SUMMARY": str(at / "summary"), **env}
            done = subprocess.run([sys.executable, "-I", ROOT / ".github/scripts/ci_passed.py", *asks], env={k: v for k, v in env.items() if v is not None}, capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual((at / "summary").read_text(), done.stdout)
            return (at / "output").read_text().split() if (at / "output").exists() else [], done.stdout

    def test_what_passed_as_a_whole_is_left_out(self):
        answered, said = self.look([run()])
        self.assertEqual(answered, ["tested=true", "cached=true"])
        self.assertIn("runs/1", said)

    def test_anything_less_is_no_proof(self):
        for why, runs, of in (
            ("没有整套通过", [], None),
            ("还没跑完", [run(status="in_progress", conclusion=None)], None),
            ("failure", [run(conclusion="failure")], None),
            ("cancelled", [run(conclusion="cancelled")], None),
            ("没有跑：job 1", [run()], {1: jobs("success", "skipped")}),
            ("没有列全", [run()], {1: {"total_count": 101, "jobs": jobs()["jobs"]}}),
            ("没有列全", [run()], {1: jobs() | {"jobs": [], "total_count": 0}}),
            ("没有整套通过", [run(head_sha="b" * 40)], None),
            ("没有整套通过", [run(event="workflow_dispatch")], None),
        ):
            with self.subTest(why, runs=runs):
                answered, said = self.look(runs, of)
                self.assertEqual(answered, [])
                self.assertIn(why, said)

    def test_a_run_that_was_left_out_or_only_filled_the_cache_proves_nothing(self):
        for left_out in (jobs("success", "skipped", "skipped"), jobs("success", "success", "skipped")):
            self.assertEqual(self.look([run(2, head_branch="main")], {2: left_out})[0], [])
            self.assertIn("runs/1", self.look([run(2, head_branch="main"), run()], {1: jobs(), 2: left_out})[1])

    def test_a_mac_that_was_not_there_proves_nothing_though_it_is_green(self):
        mac = ("--workflow", "ci-mac.yml")
        self.assertEqual(self.look([run()], {1: on_a_mac("success", "skipped")}, asks=mac)[0], ["tested=true"])
        for why, ended in (("没排到 Mac", ("skipped", "success")), ("没有跑：Lint, build and test (Mac)", ("skipped", "skipped"))):
            with self.subTest(why):
                answered, said = self.look([run()], {1: on_a_mac(*ended)}, asks=mac)
                self.assertEqual(answered, [])
                self.assertIn(why, said)
        # Each workflow answers for itself.
        self.assertEqual(self.look([run()], asks=mac, says={MAC_RUNS: {"workflow_runs": []}})[0], [])

    def test_no_answer_is_no_proof(self):
        of = "repos/o/r/actions/runs/1/jobs?filter=latest&per_page=100"
        for says in ({RUNS: None}, {of: None}, {RUNS: "<html>"}, {RUNS: {"message": "Not Found"}}, {RUNS: {"workflow_runs": None}}, {of: {"jobs": [{}], "total_count": 1}}, {of: "[]"}):
            with self.subTest(says):
                answered, said = self.look([run()], says=says)
                self.assertEqual(answered, [])
                self.assertIn("查不到", said)
        self.assertEqual(self.look([run()], PATH="/nowhere")[0], [])

    def test_who_asks_for_the_tests_gets_them(self):
        for env in ({"GITHUB_RUN_ATTEMPT": "2"}, {"GITHUB_REF": "refs/heads/ci/next"}, {"GITHUB_REF": "refs/tags/main"}, {"GITHUB_EVENT_NAME": None}):
            with self.subTest(env):
                self.assertEqual(self.look([run()], **env)[0], [])

    def test_a_cache_that_is_not_there_is_filled(self):
        for caches, says in (((), None), ((KEY + "2",), None), ((), {CACHES: None}), ((), {CACHES: {}})):
            with self.subTest(caches, says=says):
                answered, said = self.look([run()], caches=caches, says=says)
                self.assertEqual(answered, ["tested=true"])
                self.assertIn("编译一次", said)


class Workflow(unittest.TestCase):
    @staticmethod
    def jobs(name):
        parts = re.split(r"(?m)^  ([\w-]+):\n", (ROOT / ".github/workflows" / name).read_text(encoding="utf-8").split("\njobs:\n")[1])[1:]
        return dict(zip(parts[::2], parts[1::2]))

    def test_every_job_goes_by_the_answer(self):
        jobs_ = self.jobs("ci.yml")
        self.assertNotIn("needs:", jobs_.pop("before"))
        for job, body in jobs_.items():
            with self.subTest(job):
                needs = re.search(r"(?m)^    needs: \[?([^\]\n]+)", body)[1].split(", ")
                self.assertIn("before", needs)
                asked = re.search(r"(?m)^    if: (.+)$", body)[1]
                # The one that fills the cache runs for that, too.
                fills = "actions/cache/save" in body
                self.assertEqual(asked, "needs.before.outputs.tested != 'true'" + (" || needs.before.outputs.cached != 'true'" if fills else ""))

    def test_only_a_mac_that_was_not_there_turns_green(self):
        """The Mac's job is left out only when GitHub itself starts the run again, which it does for want of a machine alone (test_release.py,
        `Retrying`). One that ran and failed is not `skipped`, so nothing says in its place that all is well."""
        jobs_ = self.jobs("ci-mac.yml")
        self.assertEqual(list(jobs_), ["before", "mac", "no-mac"])
        again = "github.triggering_actor == 'github-actions[bot]'"
        self.assertIn(f"\n    if: needs.before.outputs.tested != 'true' && {again.replace('==', '!=')}\n", jobs_["mac"])
        self.assertNotIn("continue-on-error", jobs_["mac"])
        self.assertIn(f"\n    name: No Mac was free\n    needs: [before, mac]\n    if: ${{{{ !cancelled() && {again} && needs.mac.result == 'skipped' }}}}\n", "\n" + jobs_["no-mac"])
        self.assertIn("没排到 Mac，这次没测", jobs_["no-mac"])
        name = re.search(r"(?m)^name: (.+)$", (ROOT / ".github/workflows/ci-mac.yml").read_text(encoding="utf-8"))[1]
        self.assertIn(f"    workflows: [Release, {name}]\n", (ROOT / ".github/workflows/no-mac.yml").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
