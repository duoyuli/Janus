#!/usr/bin/env python3
"""Tests of `windows/tests.py`, which runs the orchestrator's tests on Windows against the list of those that
do not pass there yet: when a run is red, and what it reads off a test program. They run anywhere.
Run: `python3 -I backend/e2e/test_windows_tests.py`.
"""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("windows_tests", os.path.join(HERE, "windows", "tests.py"))
w = importlib.util.module_from_spec(_spec)
sys.modules["windows_tests"] = w
_spec.loader.exec_module(w)

OUTPUT = """
running 4 tests
test a::fine ... ok
test a::talks ... it says so on its own line
ok
test a::breaks ... FAILED
test a::panics - should panic ... ok

failures:

---- a::breaks stdout ----

thread 'a::breaks' (1) panicked at src/a.rs:1:1:
left != right

failures:
    a::breaks
"""


class Judge(unittest.TestCase):
    TESTS = {"p::a", "p::b", "p::c"}

    def red(self, failed, known, still):
        return [names for names in w.judge(failed, known, still, self.TESTS).values() if names]

    def test_all_as_the_list_says_is_green(self):
        self.assertEqual(self.red({}, {"p::a"}, {"p::a": "why"}), [])

    def test_a_new_failure_is_red(self):
        self.assertEqual(self.red({"p::b": "why"}, {"p::a"}, {"p::a": "why"}), [["p::b"]])

    def test_a_fixed_one_left_on_the_list_is_red(self):
        self.assertEqual(self.red({}, {"p::a", "p::c"}, {"p::c": "why"}), [["p::a"]])

    def test_a_name_that_is_no_test_is_red(self):
        self.assertEqual(self.red({}, {"p::gone"}, {}), [["p::gone"]])


class Reading(unittest.TestCase):
    def test_what_a_program_printed(self):
        passed, failed = w.read_results(OUTPUT)
        self.assertEqual(passed, {"a::fine", "a::panics"})
        self.assertEqual(list(failed), ["a::breaks"])
        self.assertIn("left != right", failed["a::breaks"])

    def test_the_list(self):
        groups, wrong = w.read_known('[[group]]\nname = "A"\nwhy = "x"\ntests = ["p::b", "p::a"]\n'
                                     '[[group]]\nname = "B"\nwhy = "y"\ntests = ["p::a"]')
        self.assertEqual([g.name for g in groups], ["A", "B"])
        self.assertEqual(len(wrong), 2, "out of order, and twice")

    def test_the_real_list_is_in_order(self):
        with open(w.KNOWN, encoding="utf-8") as f:
            self.assertEqual(w.read_known(f.read())[1], [])

    def test_every_test_is_in_one_part(self):
        tests = {f"p::t{n}" for n in range(10)}
        parts = [w.share(tests, f"{k}/4") for k in range(1, 5)]
        self.assertEqual(sorted(t for part in parts for t in part), sorted(tests))
        self.assertLessEqual(max(map(len, parts)) - min(map(len, parts)), 1)
        self.assertEqual(w.share(tests, None), tests)
        for no_part in ("0/4", "5/4"):
            with self.assertRaises(ValueError):
                w.share(tests, no_part)

    def test_batches_fit_a_command_line(self):
        names = ["x" * 10] * 7
        got = w.batches(names, 25)
        self.assertEqual([len(b) for b in got], [2, 2, 2, 1])


class Running(unittest.TestCase):
    """With a script in place of a test program."""

    def program(self, body):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        exe = os.path.join(folder.name, "program")
        with open(exe, "w") as f:
            f.write(f"#!{sys.executable} -I\nimport sys, time\n{body}\n")
        os.chmod(exe, 0o755)
        return w.Program("p", exe, folder.name)

    @unittest.skipIf(os.name == "nt", "the stand-in program is a script")
    def test_one_that_dies_fails_what_had_not_ended(self):
        p = self.program("print('test a ... ok', flush=True); sys.exit(3)")
        passed, failed = w.run(p, ["a", "b"], 30, 1)
        self.assertEqual((passed, list(failed)), ({"a"}, ["b"]))
        self.assertIn("3", failed["b"])

    def test_a_program_left_out_has_to_be_one(self):
        with mock.patch.object(w, "built", return_value=[w.Program("architecture", "", "")]), mock.patch.object(w, "tests_of", return_value=[]) as asked:
            for name, said in (("architecture", 0), ("architectures", "没有这个测试程序")):
                with self.subTest(name), mock.patch.object(sys, "argv", ["tests.py", "--built", "--without", name]), contextlib.redirect_stdout(io.TextIOWrapper(io.BytesIO())):
                    if said:
                        self.assertRaisesRegex(SystemExit, said, w.main)
                    else:
                        self.assertEqual(w.main(), said)
        asked.assert_not_called()


if __name__ == "__main__":
    unittest.main()
