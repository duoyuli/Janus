#!/usr/bin/env python3
"""Tests of `windows/run_scenarios.py`, which runs the product's scenarios on Windows against the list of what
does not hold there yet: when a run is red. They run anywhere.
Run: `python3 -I backend/e2e/test_windows_scenarios.py`.
"""

import importlib.util
import json
import os
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("run_scenarios", os.path.join(HERE, "windows", "run_scenarios.py"))
w = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(w)


def result(name, *failed, error=None, checks=1):
    """A scenario of the report: `checks` that held and the `failed` ones."""
    return {"name": name, "error": error, "checks": [{"ok": True, "what": "成立"}] * checks + [{"ok": False, "what": f} for f in failed]}


class Judge(unittest.TestCase):
    def red(self, results, known=None, chosen=("a", "b"), sometimes=frozenset(), whole=True):
        return [names for names in w.judge(results, chosen, known or {}, sometimes, whole).values() if names]

    def test_all_as_the_list_says_is_green(self):
        self.assertEqual(self.red([result("a"), result("b", "窗口没有打开（3）")], {"b": ["窗口没有打开"]}), [])

    def test_a_new_failure_is_red_in_a_scenario_on_the_list_too(self):
        self.assertEqual(self.red([result("a", "坏了"), result("b", "旧的", "新的")], {"b": ["旧的"]}), [["a：坏了", "b：新的"]])

    def test_what_ends_a_scenario_early_is_red(self):
        self.assertEqual(self.red([result("a", error="等待超时"), result("b")]), [["a：等待超时"]])

    def test_a_fixed_one_left_on_the_list_is_red(self):
        self.assertEqual(self.red([result("a"), result("b")], {"b": ["旧的"]}), [["b：旧的"]])

    def test_one_that_holds_at_times_is_green_both_ways_and_hides_nothing_else(self):
        known, sometimes = w.read_known('[[group]]\nname = "g"\nwhy = "x"\nsometimes = true\nscenarios = { b = ["占用"] }\n')
        self.assertEqual(self.red([result("a"), result("b")], known, sometimes=sometimes), [])
        self.assertEqual(self.red([result("a"), result("b", error="被占用")], known, sometimes=sometimes), [])
        self.assertEqual(self.red([result("a"), result("b", "别的")], known, sometimes=sometimes), [["b：别的"]])

    def test_a_scenario_without_a_result_is_red(self):
        self.assertEqual(self.red([result("a")]), [["b"]])

    def test_a_scenario_that_checked_nothing_is_red(self):
        self.assertEqual(self.red([result("a"), result("b", checks=0)]), [["b"]])

    def test_a_name_that_is_no_scenario_is_red(self):
        self.assertEqual(self.red([result("a"), result("b")], {"gone": ["x"]}), [["gone"]])
        self.assertEqual(self.red([result("a")], {"b": ["x"]}, chosen=("a",), whole=False), [])


class List(unittest.TestCase):
    def test_the_list_reads_and_gives_reasons(self):
        with open(w.KNOWN, encoding="utf-8") as f:
            w.read_known(f.read())

    def test_one_without_a_reason_or_without_words_is_refused(self):
        for text in ('[[group]]\nname = "g"\nwhy = " "\nscenarios = {}\n', '[[group]]\nname = "g"\nwhy = "x"\nscenarios = { a = [] }\n'):
            with self.assertRaises(ValueError):
                w.read_known(text)


class Run(unittest.TestCase):
    """`main` around a product.py that is a stand-in."""

    def main(self, folder, writes, code=0):
        def product(cmd, env, timeout):
            if writes is not None:
                os.makedirs(os.path.join(folder, "report"))
                with open(os.path.join(folder, "report", "report.json"), "w") as f:
                    json.dump({"scenarios": writes}, f)
            return mock.Mock(returncode=code)
        with mock.patch.object(w.subprocess, "run", product), mock.patch.object(w, "chosen_scenarios", lambda only: ["a"]), \
             mock.patch.object(w, "read_known", lambda text: ({}, set())), mock.patch.object(sys, "argv", ["x", folder, "--report", folder]), \
             mock.patch.dict(os.environ, {"GITHUB_STEP_SUMMARY": ""}), mock.patch("builtins.print"):
            return w.main()

    def test_a_run_is_green_only_with_its_own_whole_report(self):
        with tempfile.TemporaryDirectory() as at:
            self.assertEqual(self.main(at, [result("a")]), 0)
            # The report is there from before.
            with self.assertRaises(SystemExit):
                self.main(at, None)
        with tempfile.TemporaryDirectory() as at, self.assertRaises(SystemExit):
            self.main(at, None)
        with tempfile.TemporaryDirectory() as at:
            self.assertEqual(self.main(at, [result("a")], code=1), 1)


if __name__ == "__main__":
    unittest.main()
