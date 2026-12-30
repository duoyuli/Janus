#!/usr/bin/env python3
"""Tests of when what passed is not run again (`.github/scripts/ci_passed.py`), and that ci.yml goes by it. GitHub is a stand-in `gh` that answers from
files; the commits are real ones. Run: `python3 -I backend/e2e/test_ci_passed.py`.
"""

import io
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / ".github/scripts"))
import ci_passed  # noqa: E402
from ci_passed import ACCEPTANCE, CI  # noqa: E402

KEY = "windows-crates-1"
CACHES = f"repos/o/r/actions/caches?ref=refs/heads/main&per_page=100&key={KEY}"
WHOLE, LEFT_OUT = ("success", "success"), ("success", "skipped")


def jobs(*conclusions):
    said = [{"name": f"job {n}", "conclusion": one} for n, one in enumerate(conclusions)]
    return {"total_count": len(said), "jobs": said}


class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.at, self.runs, self.said = Path(tmp.name), [], {CACHES: {"actions_caches": [{"key": KEY}]}}
        self.git("init", "-q", "-b", "main")
        self.first = self.commit({"backend/a.rs": "1", "docs/a.md": "1", "CHANGELOG.md": "1"})

    def git(self, *args):
        env = {"PATH": os.environ["PATH"], "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull,
               **{f"GIT_{who}_{what}": "t@example.invalid" for who in ("AUTHOR", "COMMITTER") for what in ("NAME", "EMAIL")}}
        return subprocess.run(["git", "-C", str(self.at), *args], check=True, capture_output=True, text=True, env=env).stdout.strip()

    def commit(self, files):
        """A commit in which these files say this; None takes one away, a `Path` makes a link."""
        for name, text in files.items():
            at = self.at / name
            at.parent.mkdir(parents=True, exist_ok=True)
            if text is None or at.is_symlink():
                at.unlink()
            if isinstance(text, Path):
                at.unlink(missing_ok=True)
                at.symlink_to(text)
            elif text is not None:
                at.write_text(text)
        self.git("add", "-A")
        self.git("commit", "-qm", "x", "--allow-empty")
        return self.git("rev-parse", "HEAD")

    def ran(self, commit, *conclusions, workflow=CI, report=None, **more):
        """A run on `commit`, later than those before it: with the jobs of ci.yml, or the report of the acceptance."""
        at = len(self.runs) + 1
        self.runs.append((workflow, {"id": at, "status": "completed", "conclusion": "success", "head_sha": commit, "event": "push", "head_branch": "ci/next",
                                     "html_url": f"https://github.com/o/r/actions/runs/{at}", "run_started_at": f"2026-12-29T00:00:{at:02}Z", **more}))
        self.said[f"repos/o/r/actions/runs/{at}/jobs?filter=latest&per_page=100"] = jobs(*conclusions or WHOLE)
        self.said[f"repos/o/r/actions/runs/{at}/artifacts?name=acceptance-windows&per_page=100"] = {
            "artifacts": [{"id": at, "name": "acceptance-windows", "expired": False}] if report else []}
        if report:
            self.said[f"repos/o/r/actions/artifacts/{at}/zip"] = report
        return at

    def gh(self, path):
        """What GitHub answers; what is not there, or None, is an error."""
        if found := re.fullmatch(r"repos/o/r/actions/workflows/([\w.-]+)/runs\?head_sha=(\w+)&per_page=100", path):
            if path not in self.said:
                return json.dumps({"workflow_runs": [run for workflow, run in self.runs if (workflow, run["head_sha"]) == found.groups()]}).encode()
        said = self.said.get(path)
        if said is None:
            raise OSError("HTTP 502")
        return said if isinstance(said, bytes) else json.dumps(said).encode()

    def asked(self, call, *args):
        with mock.patch.object(ci_passed, "get", self.gh):
            return call(*args)


class Documents(Case):
    def test_only_documents_may_have_changed(self):
        for files in ({"docs/a.md": "2"}, {"CHANGELOG.md": "2"}, {"docs/deep/b.md": "new"}, {"docs/a.md": None}, {"docs/a.md": None, "docs/b.md": "1"}, {}):
            with self.subTest(files):
                before = self.git("rev-parse", "HEAD")
                self.assertEqual(ci_passed.stands_for(self.commit(files), self.at)[:2], [self.git("rev-parse", "HEAD"), before])
                self.commit({"docs/a.md": "1", "backend/a.rs": before})

    def test_anything_else_is_not_stood_for(self):
        for files in ({"backend/a.rs": "2"}, {"docs/a.md": "2", "backend/a.rs": "2"}, {"backend/a.rs": None}, {"backend/a.rs": None, "docs/a.rs.md": "1"}, {"README.md": "x"},
                      {"docs/a.py": "x"}, {"docs/assets/a.png": "x"}, {"AGENTS.md": "x"}, {"backend/docs/a.md": "x"}, {"docs/a.md": Path("../backend/a.rs")}, {"docs/a.md\nb": "x"}):
            with self.subTest(files):
                self.assertEqual(ci_passed.stands_for(self.commit(files), self.at), [self.git("rev-parse", "HEAD")])
                self.git("reset", "-q", "--hard", self.first)

    def test_one_between_that_changed_code_ends_it_though_it_was_taken_back(self):
        self.commit({"backend/a.rs": "2"})
        last = self.commit({"backend/a.rs": "1"})
        self.assertEqual(ci_passed.stands_for(last, self.at), [last])

    def test_it_compares_with_the_commit_asked_about_not_step_by_step(self):
        steps = [self.first, *(self.commit({"docs/a.md": str(n)}) for n in range(3))]
        self.assertEqual(ci_passed.stands_for("HEAD", self.at), steps[::-1])


class Covered(Case):
    def covered(self, commit, workflow=CI, mine=None):
        return self.asked(ci_passed.covered, "o/r", commit, workflow, self.at, mine)

    def none(self, why, *args, **more):
        found, said = self.covered(*args, **more)
        self.assertIsNone(found, said)
        self.assertIn(why, said)

    def test_a_commit_that_ran_itself(self):
        self.ran(self.first)
        found, why = self.covered(self.first)
        self.assertEqual((found.commit, found.summary), (self.first, None))
        self.assertIn("runs/1", why)

    def test_an_earlier_one_stands_for_one_that_changed_documents_once_its_own_passed(self):
        self.ran(self.first)
        last = self.commit({"docs/a.md": "2"})
        self.none("没有跑过", last)
        self.assertEqual(self.covered(last, mine="9")[0].commit, self.first)
        self.ran(last, *LEFT_OUT)
        self.assertEqual(self.covered(last)[0].commit, self.first)
        # And past that one, to what ran.
        after = self.commit({"docs/a.md": "3"})
        self.ran(after, *LEFT_OUT)
        self.assertEqual(self.covered(after)[0].commit, self.first)

    def test_one_left_out_stands_for_nothing_by_itself(self):
        self.ran(self.first, *LEFT_OUT)
        self.none("没有整套通过", self.first)
        self.ran(self.commit({"docs/a.md": "2"}), *LEFT_OUT)
        self.none("没有整套通过", self.git("rev-parse", "HEAD"))

    def test_its_own_failure_is_not_made_up_for(self):
        self.ran(self.first)
        last = self.commit({"docs/a.md": "2"})
        for more in ({"conclusion": "failure"}, {"conclusion": "cancelled"}, {"status": "in_progress", "conclusion": None}):
            with self.subTest(more):
                self.ran(last, *LEFT_OUT, **more)
                self.none("自己没有通过", last)
                self.none("自己没有通过", last, mine="99")
                self.runs.pop()
        self.ran(last, *LEFT_OUT, conclusion="failure")
        self.ran(last)
        self.assertEqual(self.covered(last)[0].commit, last)
        # Of one that passed and then failed, the later counts.
        self.ran(last, conclusion="failure")
        self.none("自己没有通过", last)

    def test_an_earlier_failure_ends_it(self):
        self.ran(self.first)
        between = self.commit({"docs/a.md": "2"})
        self.ran(between, conclusion="failure")
        last = self.commit({"docs/a.md": "3"})
        self.none("没有通过", last, mine="9")
        self.runs.pop()
        # One that was ended by the next push says nothing.
        self.ran(between, conclusion="cancelled")
        self.assertEqual(self.covered(last, mine="9")[0].commit, self.first)

    def test_code_that_failed_is_not_passed_over(self):
        self.ran(self.first)
        self.ran(self.commit({"backend/a.rs": "2"}), conclusion="failure")
        self.none("没有通过", self.commit({"docs/a.md": "2"}), mine="9")

    def test_only_a_push_counts_for_ci(self):
        self.ran(self.first, event="workflow_dispatch")
        self.none("没有跑过", self.first)

    def test_the_acceptance_goes_by_its_report(self):
        def packed(**more):
            made = io.BytesIO()
            with zipfile.ZipFile(made, "w") as z:
                z.writestr("summary.json", json.dumps({"system": "windows", "commit": self.first, "passed": True, "ran": {"steps": ["start"]}, **more}))
            return made.getvalue()
        # Jobs that were not needed do not matter.
        self.ran(self.first, *LEFT_OUT, workflow=ACCEPTANCE, report=packed(), event="workflow_dispatch")
        self.assertEqual(self.covered(self.first, ACCEPTANCE)[0].summary["ran"], {"steps": ["start"]})
        self.none("没有跑过", self.first)
        last = self.commit({"docs/a.md": "2"})
        self.ran(last, workflow=ACCEPTANCE)
        self.assertEqual(self.covered(last, ACCEPTANCE)[0].commit, self.first)
        for more in ({"passed": False}, {"commit": last}, {"system": "mac"}):
            with self.subTest(more), self.assertRaises(ci_passed.UNKNOWN):
                self.ran(self.first, workflow=ACCEPTANCE, report=packed(**more))
                self.covered(self.first, ACCEPTANCE)

    def test_what_a_report_misses(self):
        self.assertEqual(ci_passed.missing({"ran": {"steps": ["start"], "window": ["a", "b"]}}, {"steps": ["start", "window"], "window": ["b"]}), {"steps": ["window"]})


class Answers(Case):
    def look(self, commit=None, **env):
        env = {"GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/main", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": "99", "GITHUB_REPOSITORY": "o/r", "GITHUB_SHA": commit or self.first, **env}
        with mock.patch.object(ci_passed, "stands_for", lambda one, _, find=ci_passed.stands_for: find(one, self.at)):
            return self.asked(ci_passed.answers, env, KEY)

    def test_the_same_commit_and_one_with_new_documents(self):
        self.ran(self.first)
        self.assertEqual(self.look()[0], ["tested=true", "code=true", "cached=true"])
        last = self.commit({"docs/a.md": "2"})
        for ref in ("main", "ci/next"):
            answered, said = self.look(last, GITHUB_REF=f"refs/heads/{ref}")
            self.assertEqual(answered, ["code=true", "cached=true"])
            self.assertIn("runs/1", said)

    def test_no_answer_is_no_proof(self):
        of, runs = "repos/o/r/actions/runs/1/jobs?filter=latest&per_page=100", f"repos/o/r/actions/workflows/ci.yml/runs?head_sha={self.first}&per_page=100"
        self.ran(self.first)
        for says in ({runs: b""}, {of: None}, {runs: b"<html>"}, {runs: {"message": "Not Found"}}, {runs: {"workflow_runs": None}}, {of: {"jobs": [{}], "total_count": 1}},
                     {of: {"jobs": jobs(*WHOLE)["jobs"], "total_count": 101}}, {of: jobs()}, {of: b"[]"}):
            with self.subTest(says), mock.patch.dict(self.said, says):
                answered, said = self.look()
                self.assertEqual(answered, [])
                self.assertIn("查不到", said)
        # Nor is a commit that is not there to compare.
        self.assertEqual(self.look("b" * 40)[0], [])

    def test_who_asks_for_the_tests_gets_them(self):
        self.ran(self.first)
        for env in ({"GITHUB_RUN_ATTEMPT": "2"}, {"GITHUB_EVENT_NAME": "workflow_dispatch"}, {"GITHUB_EVENT_NAME": "schedule"}):
            with self.subTest(env):
                self.assertEqual(self.look(**env)[0], [])

    def test_a_cache_that_is_not_there_is_filled_on_main_alone(self):
        self.ran(self.first)
        for says in ({"actions_caches": []}, {"actions_caches": [{"key": KEY + "2"}]}, None, {}):
            with self.subTest(says), mock.patch.dict(self.said, {CACHES: says}):
                answered, said = self.look()
                self.assertEqual(answered, ["tested=true", "code=true"])
                self.assertIn("编译一次", said)
                self.assertIn("cached=true", self.look(GITHUB_REF="refs/heads/ci/next")[0])


class Workflow(unittest.TestCase):
    def test_every_job_goes_by_the_answer(self):
        parts = re.split(r"(?m)^  ([\w-]+):\n", (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8").split("\njobs:\n")[1])[1:]
        jobs_ = dict(zip(parts[::2], parts[1::2]))
        self.assertNotIn("needs:", jobs_.pop("before"))
        for job, body in jobs_.items():
            with self.subTest(job):
                needs = re.search(r"(?m)^    needs: \[?([^\]\n]+)", body)[1].split(", ")
                self.assertIn("before", needs)
                asked = re.search(r"(?m)^    if: (.+)$", body)[1]
                # The documents, the rules and the scripts are looked at whenever the commit is another. The one that fills the cache runs for that, too.
                self.assertEqual(asked, {"repository": "needs.before.outputs.tested != 'true'", "windows-build": "needs.before.outputs.code != 'true' || needs.before.outputs.cached != 'true'"}
                                 .get(job, "needs.before.outputs.code != 'true'"))


if __name__ == "__main__":
    unittest.main()
