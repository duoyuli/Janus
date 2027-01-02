#!/usr/bin/env python3
"""What the Windows app costs to use, on a heavy user's work: each measure as the driver's `smooth` tells it (`Janus.Driver/Smooth.cs`), one JSON line each.

It opens windows: it runs on a machine nobody works on. Usage: python smooth.py --out FILE [--times N]
"""

import argparse
import json
import os
import sys

sys.dont_write_bytecode = True
if not hasattr(os, "getuid"):
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
sys.path[:0] = [HERE, os.path.join(ROOT, "frontend", "macos", "e2e"), os.path.join(ROOT, "backend", "e2e"), os.path.join(ROOT, "backend", "e2e", "perf")]

from app import build_app  # noqa: E402
from lib import build_server, git_repo, say, scratch, wait  # noqa: E402
from scenarios import Ctx  # noqa: E402
import stacks  # noqa: E402

REPLY = """## 第 {n} 步做完了

改了 `billing/export.py`，金额按两位小数输出，时区统一用 UTC。下面是**要点**：

- 分页查询，每页 500 行，不会一次读进内存
- 出错时返回 `413`，写明上限和建议的时间范围
- 列名和顺序照旧，老的脚本不用改

```python
def export(start, end):
    for page in pages(start, end, size=500):
        yield from rows(page)
```

| 文件 | 改动 | 说明 |
| --- | --- | --- |
| `billing/export.py` | +42 −10 | 流式输出 |
| `tests/test_export.py` | +88 | 边界和转义 |

接下来检查导出按钮在窄窗口里的位置，再把文档补上。"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def replied(ctx, chat, first):
    return any(e["type"] == "member.message" and first in e["data"].get("text", "") for e in ctx.run(chat).events())


def long_chat(ctx, replies=40):
    """A long conversation whose person changed forty files, some of them long, in a copy of the repository."""
    t = ctx.team("desk", members=("m1",))
    repo = git_repo(ctx.path("ledger"), {f"src/part{i:02d}.py": "".join(f"value_{n} = {n}\n" for n in range(1500 if i < 4 else 60)) for i in range(20)})
    write(f"{repo}/notes.md", "写到一半\n")
    project = ctx.api("POST", "/api/setup/projects", {"name": "ledger", "path": repo, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"]
    chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": t.member("m1")}, "project": project, "text": "开始"})["id"])
    wait(lambda: replied(ctx, chat.id, "开始"), "对话开始", 60)
    copy = chat.detail()["run"]["workdir"]
    for i in range(20):
        lines = [f"value_{n} = {n}" for n in range(1500 if i < 4 else 60)]
        for n in range(0, len(lines), 3 if i < 4 else 7):
            lines[n] = f"value_{n} = compute({n}, rounding='half-even', currency=CURRENCY)  # 第 {n} 行改过"
        write(f"{copy}/src/part{i:02d}.py", "\n".join(lines) + "\n")
    for n in range(replies):
        chat.act("message", member="lead", text=REPLY.format(n=n))
        wait(lambda: replied(ctx, chat.id, f"## 第 {n} 步做完了"), f"第 {n} 条回复", 60)
    wait(lambda: chat.has("chat.changes") and chat.has("chat.changes")[-1]["data"]["files"] >= 20, "改动都算进来了", 60)
    return chat


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True)
    ap.add_argument("--times", type=int, default=5)
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    tmp = scratch("janus-windows-smooth-")
    ctx = Ctx(build_server(), build_app(), tmp, args.out)
    try:
        ctx.serve()
        chat = long_chat(ctx)
        app = ctx.open(size="1280x860")
        app.ready()
        results = []

        def measure(name, how, *before):
            if before:
                st = app.do(*before)
                if st["unknown"]:
                    raise SystemExit(f"{name}：{st['unknown']}")
            for n in range(args.times + 1):
                at = f"smooth-{n}"
                st = app.do(f"smooth {at} {how}", timeout=90)
                if st["unknown"]:
                    say(f"{name}：{st['unknown']}")
                    app.do(f"shot-frame {at}")
                    return
                with open(os.path.join(app.dir, at + ".json"), encoding="utf-8") as f:
                    got = json.load(f)
                # The first makes what the others find made.
                results.append({"name": name, "round": n, **got})
            say(f"{name}: " + "  ".join(f"{k} {[round(r[k], 2) for r in results if r['name'] == name]}" for k in ("cpu", "process", "dwm", "work50", "work95", "workMost", "dropped", "took")))

        def both(name, there, back):
            """Opened and closed in turn: each measured."""
            for n in range(args.times + 1):
                for kind, command in (("打开", there), ("关闭", back)):
                    app.do(f"smooth one do {command}", timeout=90)
                    with open(os.path.join(app.dir, "one.json"), encoding="utf-8") as f:
                        results.append({"name": f"{kind}-{name}", "round": n, **json.load(f)})
                    app.do()
            for kind in ("打开", "关闭"):
                say(f"{kind}-{name}: " + "  ".join(f"{k} {[round(r[k], 2) for r in results if r['name'] == f'{kind}-{name}']}" for k in ("cpu", "process", "dwm", "workMost", "took")))

        measure("什么都不做", "idle", "front")
        measure("空列表", "down", "floor on")
        measure("对话", "down", "floor off", f"open solo:{chat.id}", "shot-frame talk")
        both("改动", "page changes", "page close")
        measure("面板-改动", "down 0.85", "page changes", "shot-frame changes")
        app.do("page close")
        both("设置", "open settings:steward", "close-sheet")
        for tab in ("steward", "general", "agents", "employees"):
            measure(f"设置-{tab}", "down 0.6", f"open settings:{tab}", f"shot-frame {tab}")
        with open(os.path.join(args.out, "smooth.json"), "w", encoding="utf-8") as f:
            json.dump(results, f, ensure_ascii=False)
        app.quit()
        # Where the time goes: .NET itself writes down the stacks of its threads, a thousand times a second.
        traced = ctx.open(size="1280x860", env={**stacks.WINDOWS, "DOTNET_EventPipeOutputPath": os.path.join(args.out, "talk.nettrace")})
        traced.ready()
        traced.do(f"open solo:{chat.id}", "page changes")
        for n in range(4):
            traced.do("smooth traced down 0.85", timeout=90)
        # By itself: one that is ended does not get to write the names of what was compiled before the trace began.
        traced.hand("quit")
        traced.proc.wait(60)
    finally:
        ctx.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
