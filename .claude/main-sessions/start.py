"""启动 just cc-hub、just cc-fix 的主会话。

同名的会话还活着（比如被放到了后台）时，把它接回当前终端，不另起一个：
另起的会被 Claude Code 改成自动生成的名字，cc-fix 就按名字找不到它了。
想重新开始时，先 `claude stop <名字>`。

用法：start.py <名字> [交给 claude 的其他参数...]
"""

import json
import os
import subprocess
import sys


def live_session(name):
    out = subprocess.run(
        ["claude", "agents", "--json"], capture_output=True, text=True, check=True
    ).stdout
    for agent in json.loads(out):
        if agent.get("name") == name:
            return agent
    return None


def main():
    name, rest = sys.argv[1], sys.argv[2:]
    agent = live_session(name)
    if agent is None:
        os.execvp("claude", ["claude", "-n", name, *rest])
    if agent.get("kind") == "background":
        print(f"{name} 已在后台运行，接回当前终端。想重新开始，先 claude stop {agent['id']}。")
        os.execvp("claude", ["claude", "attach", agent["id"]])
    sys.exit(f"{name} 已在另一个终端里打开（pid {agent.get('pid')}），到那里继续，或先退出它。")


if __name__ == "__main__":
    main()
