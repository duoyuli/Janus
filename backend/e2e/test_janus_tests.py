"""windows_vm/janus_tests.py 里不用虚拟机就能测的部分：跑哪些、先后、怎样算通过、报告写什么。

    python3 -I backend/e2e/test_janus_tests.py
"""

import argparse
import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "windows_vm")]

import janus_tests as t  # noqa: E402
import release_scope  # noqa: E402
import reports  # noqa: E402


def quiet(_):
    pass


class Steps(unittest.TestCase):
    def test_what_ci_does_not_run_by_default_and_a_group_with_what_it_needs(self):
        self.assertEqual({s.group for s in t.steps() if s.group}, {"scenarios", "window", "install", "agents"})
        self.assertEqual({s.group for s in t.steps(t.GROUPS) if s.group}, set(t.GROUPS))
        self.assertEqual([s.name for s in t.steps(["backend"])], ["service", "backend"])
        # The programs of the tests take minutes to build, and only they use them.
        for only, built in ((["backend"], True), (["window"], False), ((), False)):
            self.assertEqual(any("--build" in argv for argv, _ in t.steps(only)[0].commands), built)
        self.assertIn("start", [s.name for s in t.steps()], "whether another account reads the data is asked nowhere else")
        self.assertEqual([s.name for s in t.steps(["app"])], ["app", "app-tests"])
        self.assertEqual([s.name for s in t.steps(["window:a", "window:b"])], ["service", "app", "window"])
        window = t.steps(["window:a", "window:b"])[-1].commands[0][0]
        self.assertEqual(window[-3:], ["--only", "a", "b"])

    def test_installing_needs_what_is_packed_and_nothing_else(self):
        self.assertEqual([(s.name, s.after) for s in t.steps(["install"])], [("pack", ()), ("install", ("pack",))])
        # rustup goes by the file in the folder it runs in.
        self.assertEqual({cwd for argv, cwd in t.steps(["install"])[0].commands if argv[0] == "rustup"}, {"../packing/backend"})
        # Both would fetch the toolchain at once.
        self.assertEqual(next(s for s in t.steps() if s.name == "pack").after, ("service",))

    def test_the_one_for_people_is_installed_where_the_other_left_nothing(self):
        said = [" ".join(argv) for argv, _ in t.steps(["install"])[-1].commands]
        self.assertEqual([("install.py" in one, "--official" in one, ".janus" in one) for one in said], [(True, False, False), (False, False, True), (True, True, False)])
        official = [" ".join(argv) for argv, _ in t.steps(["install"])[0].commands if "dist/official" in " ".join(argv)]
        self.assertEqual([("--trial" in one) for one in official], [False])

    def test_a_group_that_is_none_is_refused(self):
        for asked in ("windows", "app:one", "lint:x"):
            with self.subTest(asked), self.assertRaisesRegex(SystemExit, "没有这一组"):
                t.steps([asked])


class Order(unittest.TestCase):
    def test_what_needs_a_failed_step_does_not_run_and_the_rest_does(self):
        ran = []

        def run(step):
            ran.append(step.name)
            return (1 if step.name == "service" else 0), 1.0
        came = t.run_all(t.steps(["app", "window"]), run, quiet)
        self.assertEqual(sorted(ran), ["app", "app-tests", "service"])
        self.assertEqual(came["window"], None)
        self.assertEqual(came["app-tests"], (0, 1.0))

    def test_a_step_that_waits_for_one_that_is_not_there_is_said(self):
        run = mock.Mock(return_value=(0, 1.0))
        for steps, said in (([t.Step("pack", "", [], ("service",)), t.Step("install", "", [], ("pack",))], "pack 等 service；install 等 pack"),
                            ([t.Step("app", "", []), t.Step("pack", "", [], ("app", "service"))], "pack 等 service$"),
                            ([t.Step("a", "", [], ("b",)), t.Step("b", "", [], ("a",))], "a 等 b；b 等 a")):
            with self.subTest(said), self.assertRaisesRegex(SystemExit, said):
                t.run_all(steps, run, say=lambda _: None)
        self.assertEqual([c.args[0].name for c in run.call_args_list], ["app"])

    def test_only_one_step_at_a_time_has_the_screen(self):
        self.assertEqual([s.name for s in t.steps() if s.window], ["window", "install", "agents"])
        at_it, lock, most = [], threading.Lock(), []

        def run(step):
            with lock:
                at_it.append(step)
                most.append(sum(s.window for s in at_it))
            time.sleep(0.02)
            with lock:
                at_it.remove(step)
            return (1 if step.name == "window" else 0), 1.0
        came = t.run_all(t.steps(), run, quiet)
        self.assertEqual(max(most), 1)
        self.assertEqual((came["install"], came["agents"]), ((0, 1.0), (0, 1.0)))

    def test_stopping_does_not_wait_for_what_runs(self):
        going, ended = threading.Event(), threading.Event()
        self.addCleanup(ended.set)

        def run(step):
            going.set()
            ended.wait(20)
            return 0, 1

        def interrupted(*_, **__):
            going.wait(20)
            raise KeyboardInterrupt
        began = time.monotonic()
        with mock.patch.object(t.concurrent.futures, "wait", interrupted), self.assertRaises(KeyboardInterrupt):
            t.run_all([t.Step("long", "", [])], run, say=lambda _: None)
        self.assertLess(time.monotonic() - began, 10)

    def test_steps_that_need_nothing_of_each_other_run_side_by_side(self):
        together = threading.Barrier(2, timeout=10)

        def run(step):
            if step.name in ("service", "app"):
                together.wait()
            return 0, 1.0
        self.assertTrue(all(t.run_all(t.steps(["window"]), run, quiet).values()))


class Report(unittest.TestCase):
    def report(self, only=(), code=0, commit="c", known=()):
        todo = t.steps(only)
        came = {s.name: (code if s.name == "scenarios" else 0, 60.0) for s in todo}
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            fine = t.summary("c", todo, came, 100, list(known), out)
            for at, name in (("scenarios/report", "restart"), ("window", "service")):
                (out / "report" / at).mkdir(parents=True)
                (out / "report" / at / "report.json").write_text(json.dumps({"scenarios": [{"name": name}]}))
            t.write_run(commit, argparse.Namespace(only=list(only), all=False), todo, came, 100, list(known), out)
            return fine, (out / "summary.md").read_text(), json.loads((out / "summary.json").read_text())

    def test_it_is_what_marks_a_commit_as_tested(self):
        fine, _, said = self.report()
        self.assertTrue(fine)
        self.assertEqual({k: said[k] for k in ("system", "commit", "args", "command", "passed")},
                         {"system": "windows", "commit": "c", "args": [], "command": "just e2e-windows run", "passed": True})
        self.assertEqual(said["ran"], {"steps": [s.name for s in t.steps()], "scenarios": ["restart"], "window": ["service"]})
        self.assertEqual({tuple(s) for s in said["steps"]}, {("name", "command", "seconds", "passed")})
        self.assertEqual(said["build"], {"seconds": 60.0})

    def test_a_part_says_what_it_ran(self):
        said = self.report(["window"])[2]
        self.assertEqual((said["ran"]["steps"], said["args"]), (["service", "app", "window"], ["--only", "window"]))

    def test_what_did_not_run_or_left_no_report_is_not_said_to_have(self):
        with tempfile.TemporaryDirectory() as tmp:
            todo = t.steps(["window"])
            self.assertEqual(t.what_ran(todo, {"service": (1, 1.0), "app": (0, 1.0), "window": None}, Path(tmp)), {"steps": ["service", "app"], "scenarios": [], "window": []})

    def test_what_passed_only_by_itself_is_told(self):
        with tempfile.TemporaryDirectory() as tmp:
            out, todo = Path(tmp), t.steps(["window"])
            came = {s.name: (0, 1.0) for s in todo}
            (out / "report/window").mkdir(parents=True)
            (out / "report/window/flaky.json").write_text('{"tray": ["图标不在"]}', encoding="utf-8")
            self.assertTrue(t.summary("c", todo, came, 1, [], out))
            t.write_run("c", argparse.Namespace(only=[], all=False), todo, came, 1, [], out)
            said = json.loads((out / "summary.json").read_text(encoding="utf-8"))
            self.assertEqual((said["passed"], said["flaky"]), (True, ["tray"]))
            self.assertIn("偶发，第一次没过、单独再跑才过：tray：图标不在", (out / "summary.md").read_text(encoding="utf-8"))

    def test_a_failure_shows_in_both(self):
        fine, text, said = self.report(code=3)
        self.assertFalse(fine or said["passed"])
        self.assertIn("没通过（3）", text)
        self.assertEqual([s["name"] for s in said["steps"] if not s["passed"]], ["不开界面的场景"])

    def test_what_is_known_to_fail_is_told(self):
        _, text, said = self.report(known=[{"name": "a::b", "why": "还没做"}])
        self.assertIn("1 项\n- a::b：还没做", text)
        self.assertEqual(said["known"], [{"name": "a::b", "why": "还没做"}])

    def test_the_lists_are_those_of_the_commit(self):
        lists = {"known_failures.toml": '[[group]]\nname = "g"\nwhy = "w"\ntests = ["a::b"]\n',
                 "known_scenarios.toml": '[[group]]\nname = "g"\nwhy = "v"\n[group.scenarios]\ns = ["check"]\n'}

        def show(command, **_):
            commit, _, path = command[-1].partition(":")
            self.assertEqual(commit, "abc")
            return mock.Mock(stdout=lists[os.path.basename(path)])
        with mock.patch.object(subprocess, "run", show):
            self.assertEqual(reports.known("abc"), [{"name": "a::b", "why": "w"}, {"name": "s", "why": "v", "checks": ["check"]}])


class Machine(unittest.TestCase):
    def test_however_it_ends_the_machine_is_stopped_and_put_back(self):
        with mock.patch.object(t, "vm") as vm, contextlib.suppress(KeyboardInterrupt), t.machine(8, "--force", "--reset"):
            raise KeyboardInterrupt
        self.assertEqual(vm.call_args.args, ("stop", "--force", "--reset"))

    def test_a_machine_that_cannot_be_stopped_is_said_to_be_on(self):
        def vm(what, *_):
            if what == "stop":
                raise SystemExit(1)
        for left, told in (({"copy": t.COPY, "for": ""}, True), (None, False), ({"copy": "other", "for": ""}, False)):
            for ended in (None, SystemExit("a step failed")):
                with self.subTest(left=left, ended=ended), mock.patch.object(t, "vm", vm), mock.patch.object(t.winvm, "running", return_value=left), \
                        contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit) as raised, t.machine(8):
                    if ended:
                        raise ended
                self.assertEqual("虚拟机还开着" in said.getvalue(), told)
                # What ended the tests is still told.
                self.assertEqual(raised.exception.code, ended.code if ended else 1)

    def test_a_commit_that_is_none_starts_no_machine(self):
        with mock.patch.object(t, "vm") as vm, contextlib.redirect_stderr(io.StringIO()), self.assertRaisesRegex(SystemExit, "没有这个提交"):
            t.run(argparse.Namespace(commit="no-such-commit", only=[], all=False, out=None, memory=8))
        vm.assert_not_called()

    def test_all_of_them_and_some_of_them_is_refused(self):
        with mock.patch.object(t, "vm") as vm, self.assertRaisesRegex(SystemExit, "只能选一个"):
            t.run(argparse.Namespace(commit="HEAD", only=["window"], all=True, out=None, memory=8))
        vm.assert_not_called()


class Whole(unittest.TestCase):
    def run_at(self, *seen, only=(), scope=release_scope.Plan([], [], [], True, True)):
        """A run of the commit "abc" that passes, for which `scope` is to run, with `seen` as what is checked out before and after: (what is printed, its report)."""
        found = mock.Mock(returncode=0, stdout="abc\n")
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()) as printed, contextlib.ExitStack() as patched:
            (Path(tmp) / t.COPY).mkdir()
            (Path(tmp) / t.COPY / "saved").touch()
            out = Path(tmp) / "out"
            for name, value in (("machine", lambda *_: contextlib.nullcontext()), ("put_checkout", mock.Mock()), ("put_packing", mock.Mock()), ("put_npm_cache", mock.Mock()), ("keep_npm_cache", mock.Mock()), ("collect", mock.Mock()), 
                                ("run_all", lambda todo: {s.name: (0, 1.0) for s in todo})):
                patched.enter_context(mock.patch.object(t, name, value))
            patched.enter_context(mock.patch.object(t.winvm, "COPIES", Path(tmp)))
            patched.enter_context(mock.patch.object(reports, "known", return_value=[]))
            patched.enter_context(mock.patch.object(t.release_scope, "plan", return_value=scope))
            patched.enter_context(mock.patch.object(t.lib, "clean_commit", mock.Mock(side_effect=seen)))
            patched.enter_context(mock.patch.object(t.subprocess, "run", return_value=found))
            self.assertEqual(t.run(argparse.Namespace(commit="HEAD", only=list(only), all=False, out=out, memory=8)), 0)
            # What it needs is fetched for the step that packs alone.
            self.assertEqual(t.put_packing.called, "install" in only if only else scope.install)
            self.assertEqual((t.put_npm_cache.called, t.keep_npm_cache.called), (not only or "agents" in only,) * 2)
            return printed.getvalue(), json.loads((out / "summary.json").read_text(encoding="utf-8"))

    def test_it_counts_for_the_commit_checked_out_all_along(self):
        printed, said = self.run_at("abc", "abc")
        self.assertEqual(said["commit"], "abc")
        self.assertIn("just mark-tested", printed)

    def test_what_a_release_needs_runs_and_no_more(self):
        printed, said = self.run_at("abc", "abc", scope=release_scope.Plan([], ["restart"], ["service", "tray"], False, False, ["because"]))
        self.assertIn("- because", printed)
        self.assertEqual(said["ran"]["steps"], ["service", "app", "start", "scenarios", "upgrade", "window", "agents"])
        ran = {s["name"]: s["command"] for s in said["steps"]}
        self.assertTrue(ran["界面场景"].endswith("--only service tray"))
        self.assertTrue(ran["不开界面的场景"].endswith("--only restart"))
        self.assertEqual((said["args"], said["command"]), ([], "just e2e-windows run"))

    def test_changed_before_or_meanwhile_or_in_part_it_marks_nothing(self):
        for seen in ((None, None), ("abc", None), ("abc", "def"), ("def", "def")):
            with self.subTest(seen):
                printed, said = self.run_at(*seen)
                self.assertIsNone(said["commit"])
                self.assertNotIn("just mark-tested", printed)
        self.assertNotIn("just mark-tested", self.run_at("abc", "abc", only=["window"])[0])



class NpmCacheTest(unittest.TestCase):
    def kept(self, copied, limit=100):
        """缓存原来有 `old`，取回时做 `copied`：之后缓存里是什么。"""
        with tempfile.TemporaryDirectory() as tmp:
            at = Path(tmp, "cache.tar")
            at.write_bytes(b"old")
            with mock.patch.multiple(t, NPM_CACHE=at, NPM_CACHE_LIMIT=limit), mock.patch.multiple(t.winvm, powershell=mock.Mock(), copy=copied), \
                    contextlib.redirect_stderr(io.StringIO()):
                t.keep_npm_cache()
            return at.read_bytes() if at.exists() else None

    def test_the_new_one_takes_the_place_of_the_old(self):
        self.assertEqual(self.kept(lambda _, to: Path(to).write_bytes(b"new")), b"new")

    def test_one_that_did_not_come_back_leaves_the_old_and_fails_nothing(self):
        self.assertEqual(self.kept(mock.Mock(side_effect=SystemExit("断了"))), b"old")
        self.assertEqual(self.kept(mock.Mock(side_effect=OSError("满了"))), b"old")

    def test_one_grown_too_large_starts_over(self):
        self.assertIsNone(self.kept(lambda _, to: Path(to).write_bytes(b"new"), limit=2))


if __name__ == "__main__":
    unittest.main()
