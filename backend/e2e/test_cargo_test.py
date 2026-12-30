#!/usr/bin/env python3
"""Tests of `cargo_test.py`, the script behind `just test`: which runs count as a part of the tests,
and what `--changed` runs for a set of changed files. Run: `python3 -I backend/e2e/test_cargo_test.py`
(run as a script, it writes no bytecode into the checkout).
"""

import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from cargo_test import narrowed, plan  # noqa: E402

PACKAGES = {"janus": "backend", "janus-runs": "backend/crates/janus-runs",
            "janus-holding": "backend/crates/janus-holding", "janus-code-mode": "backend/crates/code-mode",
            **{f"janus-{n}": f"backend/crates/janus-{n}" for n in ("base", "view", "store", "steward", "setup")}}
USES = {"janus": ["janus-runs", "janus-view"], "janus-runs": ["janus-base"], "janus-holding": ["janus-base", "janus-store"], "janus-view": ["janus-base"],
        "janus-store": ["janus-base"], "janus-steward": ["janus-base"], "janus-setup": [], "janus-code-mode": [], "janus-base": []}


class Narrowed(unittest.TestCase):
    def test_the_full_run(self):
        for args in ([], ["--no-run"], ["--workspace"], ["-j", "4"], ["--features=x"], ["--", "--nocapture"],
                     ["--", "--test-threads", "2"], ["-p", "janus-runs", "--workspace"], ["--all", "--package=janus"]):
            self.assertFalse(narrowed(args), args)

    def test_packages_are_a_part(self):
        for args in (["-p", "janus-runs"], ["-pjanus-runs"], ["--package", "janus"], ["--package=janus"],
                     ["--no-run", "-p", "a", "-p", "b"], ["-p", "janus-runs", "--", "--nocapture"]):
            self.assertTrue(narrowed(args), args)

    def test_names_are_a_part(self):
        for args in (["wiki"], ["--workspace", "wiki"], ["--test", "architecture"], ["--", "wiki"],
                     ["--", "--exact", "a::b"], ["--", "--skip", "slow", "wiki"]):
            self.assertTrue(narrowed(args), args)

    def test_a_value_is_not_a_name(self):
        for args in (["-j", "4"], ["--features", "x"], ["--target-dir", "t"], ["--", "--skip", "slow"],
                     ["--", "--test-threads", "2"]):
            self.assertFalse(narrowed(args), args)


class Plan(unittest.TestCase):
    def test_files_of_packages(self):
        self.assertEqual(plan(["backend/crates/janus-runs/src/lib.rs", "backend/crates/janus-runs/Cargo.toml",
                               "backend/crates/janus-holding/src/a.rs"], PACKAGES, USES),
                         ("packages", ["janus-holding", "janus-runs"], ["janus"]))

    def test_the_name_comes_from_the_manifest(self):
        self.assertEqual(plan(["backend/crates/code-mode/src/main.rs"], PACKAGES, USES), ("packages", ["janus-code-mode"], []))

    def test_the_composition_root(self):
        self.assertEqual(plan(["backend/src/start.rs", "backend/src/tests/flow/mod.rs"], PACKAGES, USES),
                         ("packages", ["janus"], []))

    def test_shared_inputs_run_everything(self):
        for path in ("backend/Cargo.toml", "backend/Cargo.lock", "backend/testdata/fake_acp.py",
                     "backend/rust-toolchain.toml", "backend/crates/janus-gone/src/lib.rs"):
            what, reason = plan(["backend/crates/janus-runs/src/lib.rs", path], PACKAGES, USES)
            self.assertEqual(what, "full", path)
            self.assertIn(path, reason)

    def test_who_uses_a_changed_package_directly_is_tested_with_it(self):
        self.assertEqual(plan(["backend/crates/janus-store/src/lib.rs"], PACKAGES, USES), ("packages", ["janus-store"], ["janus-holding"]))
        # Not who uses only those.
        self.assertEqual(plan(["backend/crates/janus-view/src/lib.rs"], PACKAGES, USES), ("packages", ["janus-view"], ["janus"]))

    def test_one_that_most_use_runs_everything(self):
        self.assertEqual(plan(["backend/crates/janus-base/src/lib.rs"], PACKAGES, USES), ("full", "janus-base 连同直接用到它的包超过一半"))

    def test_the_reason_counts_the_files(self):
        self.assertEqual(plan(["backend/Cargo.toml", "backend/Cargo.lock"], PACKAGES, USES),
                         ("full", "backend/Cargo.toml 等 2 个文件不属于某一个包，每个包的测试都可能受影响"))

    def test_nothing_of_the_backend(self):
        for files in ([], ["docs/index.md", "frontend/macos/Package.swift"], ["backend/e2e/lib.py"]):
            self.assertEqual(plan(files, PACKAGES, USES), ("none", None), files)

    def test_a_prefix_is_not_a_package(self):
        self.assertEqual(plan(["backend/crates/janus-runs-extra/src/lib.rs"], PACKAGES, USES)[0], "full")


if __name__ == "__main__":
    unittest.main()
