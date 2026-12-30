#!/usr/bin/env python3
"""That what one script takes from another is there: a name that moved is otherwise missed only when the script runs, and some run in a release alone. They are
read, not run, so it holds for those of another system too. Run: `python3 -I backend/e2e/test_imports.py`.
"""

import ast
import subprocess
import sys
import unittest
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def names(tree):
    """What a module has at its top, also under an `if`, a `try` or a `with`."""
    found, left = set(), list(tree.body)
    while left:
        node = left.pop()
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            found.add(node.name)
            continue
        found |= {(a.asname or a.name).split(".")[0] for a in node.names} if isinstance(node, (ast.Import, ast.ImportFrom)) else set()
        found |= {node.id} if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store) else {name for name in getattr(node, "names", []) if isinstance(name, str)}
        left += ast.iter_child_nodes(node)
    return found


def wrong(files):
    """What the modules `files` (path: text) take from each other that is not there."""
    trees = {path: ast.parse(text) for path, text in files.items()}
    there, found = defaultdict(set), []
    # Two of a name are told apart by the path of whoever asks; either will do here.
    for path, tree in trees.items():
        name = path.stem if path.stem != "__init__" else path.parent.name
        # A stand-in of Python's own is what Windows alone takes.
        if name not in sys.stdlib_module_names:
            there[name] |= names(tree)
    for path, tree in trees.items():
        ours, bound = {}, defaultdict(int)
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                ours |= {a.asname or a.name: a.name for a in node.names if a.name in there}
            elif isinstance(node, ast.ImportFrom) and not node.level and node.module in there:
                found += [f"{path}:{node.lineno} {node.module} 里没有 {a.name}" for a in node.names if a.name != "*" and a.name not in there[node.module] and a.name not in there]
            # A name used for something else as well is not followed.
            elif isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
                bound[node.id] += 1
            elif isinstance(node, ast.arg):
                bound[node.arg] += 1
        found += [f"{path}:{node.lineno} {ours[node.value.id]} 里没有 {node.attr}" for node in ast.walk(tree)
                  if isinstance(node, ast.Attribute) and isinstance(node.ctx, ast.Load) and isinstance(node.value, ast.Name) and node.value.id in ours and not bound[node.value.id]
                  and node.attr not in there[ours[node.value.id]] and not node.attr.startswith("__")]
    return found


class Imports(unittest.TestCase):
    def test_what_is_taken_is_there(self):
        listed = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-z", "*.py"], check=True, capture_output=True, encoding="utf-8").stdout
        files = {Path(at): (ROOT / at).read_text(encoding="utf-8") for at in listed.split("\0") if at and (ROOT / at).is_file()}
        self.assertGreater(len(files), 50)
        self.assertEqual(wrong(files), [])

    def test_what_moved_is_found(self):
        a = "if 1:\n    x = 1\ndef f(): pass\n"
        for b, found in (("from a import f, x", 0), ("from a import gone", 1), ("import a\na.f()", 0), ("import a\ndef g(): a.gone()", 1), ("import a as b\nb.gone", 1), ("import os\nos.gone", 0),
                         ("import a\ndef g(a): a.gone()", 0)):
            with self.subTest(b):
                self.assertEqual(len(wrong({Path("a.py"): a, Path("b.py"): b})), found)


if __name__ == "__main__":
    unittest.main()
