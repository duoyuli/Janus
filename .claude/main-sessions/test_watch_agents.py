"""watch_agents.py 的自测：用假的 `claude agents` 输出跑真脚本，核对报出的行。

运行：python3 -I .claude/main-sessions/test_watch_agents.py
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "watch_agents.py")


def fake(argv):
    """假的 `claude agents`：每调一次吐出下一份快照，吐完后一直吐最后一份；快照是 "FAIL" 时失败退出。"""
    folder = argv[0]
    with open(os.path.join(folder, "snapshots.json"), encoding="utf-8") as f:
        snapshots = json.load(f)
    counter = os.path.join(folder, "calls")
    calls = int(open(counter).read()) if os.path.exists(counter) else 0
    with open(counter, "w") as f:
        f.write(str(calls + 1))
    snap = snapshots[min(calls, len(snapshots) - 1)]
    if snap == "FAIL":
        sys.exit(1)
    print(json.dumps(snap))


def s(name, sid, state, started=1):
    return {"id": sid, "name": name, "state": state, "startedAt": started, "kind": "background"}


class WatchAgents(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.state = os.path.join(self.dir, "state.json")

    def run_with(self, snapshots, prefixes=("fix-issue-", "look-issue-")):
        with open(os.path.join(self.dir, "snapshots.json"), "w") as f:
            json.dump(snapshots, f)
        if os.path.exists(os.path.join(self.dir, "calls")):
            os.remove(os.path.join(self.dir, "calls"))
        env = dict(os.environ, WATCH_AGENTS_CMD=f"{sys.executable} -I {__file__} --fake {self.dir}")
        out = subprocess.run(
            [sys.executable, "-I", SCRIPT, "--state", self.state, "--interval", "0", *prefixes],
            env=env, capture_output=True, text=True, timeout=30, check=True,
        )
        return out.stdout.splitlines()

    def test_first_run_records_without_reporting(self):
        lines = self.run_with([
            [s("fix-issue-1", "a1", "done"), s("fix-issue-2", "b1", "working"), s("cc-fix", "c1", "working")],
            [s("fix-issue-1", "a1", "done"), s("fix-issue-2", "b1", "done"), s("cc-fix", "c1", "working")],
        ])
        self.assertEqual(lines, ["fix-issue-2 b1 done"])

    def test_rearm_does_not_repeat_and_catches_gap(self):
        # 上一轮报过 fix-issue-2 做完，在 look-issue-3 还在跑时到期；重挂后前者不再报，空档里后者停下要问人，照报
        with open(self.state, "w") as f:
            json.dump({"fix-issue-2": {"id": "b1", "state": "done"},
                       "look-issue-3": {"id": "c1", "state": "working"}}, f)
        lines = self.run_with([[s("fix-issue-2", "b1", "done"), s("look-issue-3", "c1", "blocked")]])
        self.assertEqual(lines, ["look-issue-3 c1 blocked"])

    def test_stop_and_resume(self):
        # 主会话停掉唯一在跑的会话：不报，脚本退出
        lines = self.run_with([[s("fix-issue-4", "a1", "working")], [s("fix-issue-4", "a1", "stopped")]])
        self.assertEqual(lines, [])
        # 在原编号上续跑，重挂后照常报
        lines = self.run_with([[s("fix-issue-4", "a1", "working")], [s("fix-issue-4", "a1", "done")]])
        self.assertEqual(lines, ["fix-issue-4 a1 done"])

    def test_resume_copy_counts_as_same_session(self):
        # 续跑成了副本（新编号、同名）：看最新的那个，旧的停了不报
        lines = self.run_with([
            [s("fix-issue-8", "a1", "working"), s("fix-issue-9", "b1", "working")],
            [s("fix-issue-8", "a1", "stopped"), s("fix-issue-9", "b1", "working")],
            [s("fix-issue-8", "a1", "stopped"), s("fix-issue-8", "a2", "working", started=2),
             s("fix-issue-9", "b1", "working")],
            [s("fix-issue-8", "a1", "stopped"), s("fix-issue-8", "a2", "done", started=2),
             s("fix-issue-9", "b1", "done")],
        ])
        self.assertEqual(lines, ["fix-issue-8 a2 done", "fix-issue-9 b1 done"])

    def test_unknown_state_and_gone_are_reported(self):
        lines = self.run_with([
            [s("fix-issue-5", "a1", "working"), s("fix-issue-6", "b1", "working")],
            [s("fix-issue-5", "a1", "crashed"), s("fix-issue-6", "b1", "working")],
            [s("fix-issue-5", "a1", "done")],
        ])
        self.assertEqual(lines, ["fix-issue-5 a1 crashed", "fix-issue-5 a1 done", "fix-issue-6 b1 gone"])

    def test_failures_do_not_stop_the_watch(self):
        lines = self.run_with([
            [s("fix-issue-7", "a1", "working")],
            "FAIL", "FAIL", "FAIL",
            [s("fix-issue-7", "a1", "done")],
        ])
        self.assertEqual(len(lines), 2)
        self.assertIn("连续失败 3 次", lines[0])
        self.assertEqual(lines[1], "fix-issue-7 a1 done")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--fake"]:
        fake(sys.argv[2:])
    else:
        unittest.main()
