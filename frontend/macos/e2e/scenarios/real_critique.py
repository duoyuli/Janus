"""Finding fault with the work before it is delivered, with real agents (`--real`): network, tokens, and minutes.

The same service and team as `real`. A real agent mostly gets a goal this small right at once, so
the scenario puts a version that only covers the ordinary cases in place of the finished work: a
real critic has to find what is missing, the one who did the work to fix it, and a critic in a new
session to look again.
"""

import os
import shutil
import subprocess

from lib import read_file, wait
from scenarios import scenario
from scenarios.real import drive, real_team, wrong

GOAL = ("给 calc.py 增加 parse_duration(text)：把「1h30m」「45m」「90s」这样的时长换成秒数（整数），单位只有 h、m、s，按这个顺序，每个最多一次；"
        "其他写法（空字符串、没有单位、单位重复或顺序不对、前后或中间有别的字符）一律抛出 ValueError。在 test_calc.py 补上测试。"
        "实现和测试交给一位研发协作者，一个子任务就够，你自己不要改文件，也不用自己再检查一遍。")
# The finished work with what the goal rules out let through, and tests that do not notice.
GAPPY = '''

def parse_duration(text):
    """Turn a duration like 1h30m into seconds."""
    units = {"h": 3600, "m": 60, "s": 1}
    return sum(int(n) * units[u] for n, u in re.findall(r"([0-9]+)([hms])", text))
'''
GAPPY_TEST = '''

class ParseDurationTest(unittest.TestCase):
    def test_parse_duration_values(self):
        self.assertEqual(parse_duration("1h30m"), 5400)
        self.assertEqual(parse_duration("45m"), 2700)
        self.assertEqual(parse_duration("90s"), 90)
'''
# What the goal rules out, and what it asks for.
WRONG = ["", "90", "1h1h", "30m1h", "1h 30m", "x45m", "45mx", "h"]
RIGHT = {"1h30m": 5400, "45m": 2700, "90s": 90, "1h1m1s": 3661}


@scenario("real-critique", own=True, real=True, budget=None, app=False)
def real_critique(ctx, c):
    """真实 Agent 挑错：做好的实现换成只管正常输入的，没做这件事的人在新会话里找出漏掉的，发回去在原会话里改，再换一个新会话核对，最多两轮就交付；都确认改好了才合并"""
    with real_team(ctx, c, "real-critique") as (api, repo, _, _, _):
        run = api("POST", "/api/start", {"project": "calc", "who": {"preset": "calc"}, "text": GOAL})["id"]
        c(True, f"提交目标（Run {run}）")
        events = lambda: api("GET", f"/api/runs/{run}")["events"]  # noqa: E731
        done = wait(lambda: next((e for e in events() if e["type"] == "subtask.succeeded"), None), "子任务做完", 20 * 60, every=1)
        workdir = api("GET", f"/api/runs/{run}")["run"]["workdir"]
        _put(workdir, repo)
        c.must(not any(e["type"] == "critique.opened" for e in events()), f"{done['subtask']} 做完，挑错开始之前把实现换成只管正常输入的")
        status = drive(api, run, c, timeout=40 * 60)
        c.must(status == "delivered", f"Run 交付（状态 {status}）")
        log = events()
        of = lambda kind: [e for e in log if e["type"] == kind]  # noqa: E731
        rounds = [e["data"]["subtasks"][0] for e in of("critique.opened")]
        made = {e["subtask"] for e in of("attempt.started")} - {x["id"] for x in rounds}
        makers = {e["to"] for e in of("subtask.assigned") if e["subtask"] in made}
        c(len(rounds) == 2 and not makers & {x["member"] for x in rounds},
          f"挑错两轮，都由没做这件事的人来做（{[(x['id'], x['member']) for x in rounds]}，做的人 {makers}）")
        sessions = {}
        for e in of("attempt.started"):
            sessions.setdefault(e["subtask"], []).append(e["data"]["session"])
        critics = [s for x in rounds for s in sessions.get(x["id"], [])]
        c(len(set(critics)) == len(critics) and not set(critics) & {s for m in made for s in sessions[m]},
          f"每一轮挑错都是新会话（{len(critics)} 个）")
        found = [e["data"] for e in of("issue.raised") if e["data"].get("critique")]
        for i in found:
            c(True, f"挑出的问题 {i['id']}：{i['what']}（{i['basis'][:200]}）")
        c.must(found, "真实的 Agent 挑出了问题")
        back = [x for e in of("issue.sent_back") for x in e["data"]["subtasks"]]
        c(back and all(len(sessions[x["subtask"]]) > 1 and len(set(sessions[x["subtask"]])) == 1 for x in back),
          f"问题发回做它的人，在原来的会话里改（{back}）")
        # Only what a critic named goes back: whatever an assignee says is missing stays on the list unless one asked for it.
        gaps = {e["data"]["id"] for e in of("issue.raised") if e["data"]["kind"] == "gap"} - {e["data"]["id"] for e in of("issue.required")}
        c(not gaps & {i for x in back for i in x["issues"]}, f"没有挑错的人点名的缺口不发回去（{sorted(gaps)}）")
        delivered = of("run.delivered")[-1]["data"]
        left = wrong(delivered["issues"])
        c(of("issue.resolved"), f"第二轮确认改好了（解决 {len(of('issue.resolved'))} 个，还列着 {left}）")
        # What the second round still found is fixed once more, and nobody looks at it again.
        c(delivered["merge"]["state"] == ("held" if left else "merged"), f"都确认改好了才在交付时合并，否则留给用户决定（{delivered['merge']}）")
        result = workdir if left else repo
        check = (f"from calc import parse_duration as p\nassert {{k: p(k) for k in {list(RIGHT)!r}}} == {RIGHT!r}\n"
                 f"for w in {WRONG!r}:\n    try:\n        print(repr(w), p(w))\n    except ValueError:\n        pass\n")
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        out = subprocess.run([shutil.which("python3") or "python3", "-c", check], cwd=result, capture_output=True, text=True, env=env)
        c(out.returncode == 0 and not out.stdout, f"交付的实现符合目标，不该认的写法都抛 ValueError（{(out.stdout + out.stderr).strip()[-300:] or '都对'}）")


def _put(workdir, repo):
    """The gappy version in the run's `workdir`, on the files as they are in `repo`."""
    with open(os.path.join(workdir, "calc.py"), "w") as f:
        doc, rest = read_file(os.path.join(repo, "calc.py")).split("\n", 1)
        f.write(f"{doc}\n\nimport re\n{rest.rstrip()}\n{GAPPY}")
    tests = read_file(os.path.join(repo, "test_calc.py"))
    head, main, end = tests.partition('\n\nif __name__')
    with open(os.path.join(workdir, "test_calc.py"), "w") as f:
        f.write(head.replace("from calc import ", "from calc import parse_duration, ").rstrip() + "\n" + GAPPY_TEST + main + end)
