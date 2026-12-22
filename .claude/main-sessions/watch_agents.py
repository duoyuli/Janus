"""等后台会话停下：谁停下就输出谁的名字、状态、sessionId 和最后一条回复。给 Monitor 用，只读。

    python3 -I .claude/main-sessions/watch_agents.py <会话名> [<会话名> ...]

只传还在跑的会话，已经停下的会马上报出来；全部停下后退出。
新派的会话另挂一个，不用动已有的；到期后拿还在跑的名字重挂。
"""

import json
import subprocess
import sys
import time
from pathlib import Path

INTERVAL_SECONDS = 60
FAILURES_BEFORE_REPORT = 3


def list_sessions():
    """{名字: 会话}，同名的只留最新启动的。"""
    out = subprocess.run(
        ["claude", "agents", "--json", "--all"],
        capture_output=True, text=True, timeout=60, check=True,
    )
    sessions = sorted(json.loads(out.stdout), key=lambda s: s.get("startedAt", 0))
    return {s.get("name"): s for s in sessions if s.get("kind") == "background"}


def last_reply(session_id):
    """会话转写里最后一条有文字的回复。"""
    reply = "（没有找到回复）"
    for path in Path.home().glob(f".claude/projects/*/{session_id}.jsonl"):
        for line in path.read_text(encoding="utf-8").splitlines():
            try:
                row = json.loads(line)
            except ValueError:  # 正在写的最后一行
                continue
            if row.get("type") != "assistant" or row.get("isSidechain"):
                continue
            blocks = row["message"]["content"]
            text = "\n".join(b["text"] for b in blocks if b["type"] == "text").strip()
            reply = text or reply
    return reply


def main():
    waiting = set(sys.argv[1:])
    if not waiting:
        sys.exit(__doc__)
    failures = 0
    while True:
        try:
            sessions = list_sessions()
            failures = 0
        except (OSError, subprocess.SubprocessError, ValueError) as e:
            failures += 1
            if failures == FAILURES_BEFORE_REPORT:
                print(f"claude agents 连续失败 {failures} 次，还在重试：{e}", flush=True)
        else:
            for name in sorted(waiting):
                session = sessions.get(name)
                if session is None:
                    print(f"## {name} gone（不在会话列表里）", flush=True)
                elif session.get("state") != "working":
                    sid = session["sessionId"]
                    print(f"## {name} {session.get('state')} {sid}\n{last_reply(sid)}", flush=True)
                else:
                    continue
                waiting.discard(name)
            if not waiting:
                return
        time.sleep(INTERVAL_SECONDS)


if __name__ == "__main__":
    main()
