"""盯着后台会话，状态变成需要主会话处理的样子时输出一行，给 Monitor 用。

用法（在仓库根目录）：

    python3 -I .claude/main-sessions/watch_agents.py --state <scratchpad>/watch-agents.json fix-issue- look-issue-
    python3 -I .claude/main-sessions/watch_agents.py --state <scratchpad>/watch-agents.json --exact image-zoom fix-delivery-retry

- 位置参数是会话名的前缀，可以给多个；加 --exact 时是完整的会话名。同名的会话（续跑出来的副本）按同一个处理，看最新启动的那个。
- 每隔 --interval 秒（默认 60）查一次 `claude agents --json --all`，状态变了才输出
  `<名字> <编号> <state>`：做完、blocked、不认识的新状态，以及还没收尾就从列表里消失的（state 记作 gone）。
  working 不报，stopped 是主会话自己停的，也不报。
- 上一次看到的状态存在 --state 指定的文件里，重挂后接着比：报过的不再报，空档里的变化照报。
  文件里有、这次的参数不再匹配的会话不比，所以换了名单重挂不会误报 gone。
  文件不存在时只记下现状，不报，所以要在主会话把现有会话都看过一遍之后再挂。
- 没有匹配的会话还在跑时退出。`claude agents` 偶尔失败不退出，连续失败 3 次报一行。
- 只读，不写仓库。

环境变量 WATCH_AGENTS_CMD 可以换掉 `claude agents --json --all`。
"""

import argparse
import json
import os
import shlex
import subprocess
import sys
import time

DEFAULT_CMD = "claude agents --json --all"
SILENT = {"working", "stopped"}
SETTLED = {"done", "stopped", "blocked"}
FAILURES_BEFORE_REPORT = 3


def matcher(patterns, exact):
    """按前缀或完整名字匹配会话名。"""
    if exact:
        names = set(patterns)
        return lambda name: name in names
    prefixes = tuple(patterns)
    return lambda name: name.startswith(prefixes)


def latest_by_name(sessions, match):
    """同名的会话只留最新启动的那个，返回 {名字: {"id", "state"}}。"""
    latest = {}
    for s in sessions:
        name = s.get("name") or ""
        if not match(name):
            continue
        if name in latest and latest[name]["startedAt"] >= s.get("startedAt", 0):
            continue
        latest[name] = {
            "id": s.get("id", "?"),
            "state": s.get("state") or "?",
            "startedAt": s.get("startedAt", 0),
        }
    return {n: {"id": v["id"], "state": v["state"]} for n, v in latest.items()}


def changes(prev, cur):
    """比较两次的状态，返回要报的行。"""
    lines = []
    for name, now in sorted(cur.items()):
        before = prev.get(name)
        if before == now or now["state"] in SILENT:
            continue
        lines.append(f"{name} {now['id']} {now['state']}")
    for name, before in sorted(prev.items()):
        if name not in cur and before["state"] not in {"done", "stopped"}:
            lines.append(f"{name} {before['id']} gone")
    return lines


def still_running(cur):
    return any(v["state"] not in SETTLED for v in cur.values())


def read_state(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return None


def write_state(path, state):
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(state, f, ensure_ascii=False, indent=1)
    os.replace(tmp, path)


def list_sessions(cmd):
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=60, check=True)
    return json.loads(out.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("names", nargs="+", help="会话名前缀；加 --exact 时是完整的会话名")
    parser.add_argument("--exact", action="store_true", help="位置参数按完整的会话名匹配")
    parser.add_argument("--state", required=True, help="状态文件路径（放在 scratchpad，不放仓库）")
    parser.add_argument("--interval", type=float, default=60, help="查询间隔秒数，默认 60")
    args = parser.parse_args()

    cmd = shlex.split(os.environ.get("WATCH_AGENTS_CMD", DEFAULT_CMD))
    match = matcher(args.names, args.exact)
    prev = read_state(args.state)
    if prev is not None:
        prev = {n: v for n, v in prev.items() if match(n)}
    failures = 0
    while True:
        try:
            cur = latest_by_name(list_sessions(cmd), match)
        except (OSError, subprocess.SubprocessError, ValueError) as e:
            failures += 1
            print(f"watch_agents: claude agents 失败：{e}", file=sys.stderr, flush=True)
            if failures == FAILURES_BEFORE_REPORT:
                print(f"watch_agents: claude agents 连续失败 {failures} 次：{e}", flush=True)
            time.sleep(args.interval)
            continue
        failures = 0
        if prev is not None:
            for line in changes(prev, cur):
                print(line, flush=True)
        write_state(args.state, cur)
        prev = cur
        if not still_running(cur):
            return
        time.sleep(args.interval)


if __name__ == "__main__":
    main()
