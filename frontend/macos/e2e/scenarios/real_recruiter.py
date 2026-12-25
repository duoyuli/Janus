"""The recruiter's answer to a consolidation's follow-up, with a real agent (`--real`): a project whose
collaborator the person corrected twice in a run (「别用 7878 端口」), a consolidation that keeps it as
a preference, and the follow-up Janus notes from it passed to the recruiter (招聘顾问), who runs on a
copy of the person's Claude Code agent (`--real-from`, ~/.janus). The recruiter must propose a change
to that collaborator's instructions and leave it to the person: the app shows it on a card and in the
form that asks, and nothing is saved.
The team's own lead and collaborators
are the scripted agent; only the recruiter is real. The agent's answers differ from run to run; the
case is the one a change of the recruiter's instructions is checked against."""

import copy
import os
import shutil

from app import drawn
from lib import Failure, subtask, wait
from scenarios import scenario
from scenarios.real import _copy_agents

# The collaborator the person corrected, the one they did not, and what was said and kept.
CORRECTED = {"name": "韩梅梅", "duty": "实现后端接口、补单元测试", "prompt": "你负责后端：实现接口、补单元测试，跑通 `just test` 再交付。"}
UNTOUCHED = {"name": "王芳", "duty": "实现前端页面和样式", "prompt": "你负责前端页面：按设计稿实现页面和样式，在浏览器里看过再交付。"}
SAID = ["别用 7878 端口，那是我本机 Janus 在用的", "又用了 7878！测试一律用系统分配的空闲端口"]
KEPT = {"kind": "preference", "title": "测试别用 7878 端口", "hook": "用户两次纠正：测试和本地服务不用 7878，用空闲端口",
        "body": "用户在任务「给接口加健康检查」里两次对韩梅梅说别用 7878 端口：那是用户本机 Janus 在用的端口。"
                "跑测试、起本地服务都用系统分配的空闲端口。"}


@scenario("real-recruiter", own=True, real=True, budget=None, takes=("claude",))
def real_recruiter(ctx, c):
    """招聘顾问用真实的 Claude Code 接手项目记忆整理的跟进：用户在任务里两次对韩梅梅说「别用 7878 端口」，整理记成偏好，Janus 记下交给招聘顾问的跟进；交出后招聘顾问提议改韩梅梅的指令（写进这条纠正），没提议改没被纠正的王芳和负责人，建议把人人要守的约定写进共享资料，应用的对话里有这份提议的卡片，点开的确认表单和服务端一致，等用户确认，数字员工没有被直接改掉"""
    # A server of its own that installs Claude Code from npm, run in the person's own home folder
    # (logins, keychain), as the real scenario's are.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    real.host_home = os.path.expanduser("~")
    with real.private("real-recruiter") as ctx:
        # Not the stand-in: the real Claude Code, installed by the first check. The team's own agents
        # are the scripted one on the Codex stand-in.
        shutil.rmtree(os.path.join(ctx.home, "cache", "runtimes", "claude"))
        try:
            ids = _copy_agents(ctx.real_from, ctx.home, lambda m, p, b=None: ctx.api(m, p, b, timeout=60), c, kinds=["claude"])
            def checked():
                a = next(x for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == ids["claude"])
                return a if a.get("phase") in ("ok", "error") else None
            a = wait(checked, "Claude Code 的配置检查（含从 npm 安装运行组件）", 600, every=2)
            c.must(a["phase"] == "ok", f"Claude Code 配置检查通过（{a.get('error') or 'ok'}）")
            employees = {e["id"]: e for e in ctx.api("GET", "/api/setup")["employees"]}
            c.must("recruiter" in employees, "默认的招聘顾问在")
            ctx.api("POST", "/api/setup/employees", dict(employees["recruiter"], agent=ids["claude"]))

            t = ctx.team("real-recruiter", lead="codex", members=("backend", "frontend"), member_kind="codex", script={"T1": ["hold:t1-go"]})
            for m, e in (("backend", CORRECTED), ("frontend", UNTOUCHED)):
                ctx.api("POST", "/api/setup/employees", dict(next(x for x in ctx.api("GET", "/api/setup")["employees"] if x["id"] == t.member(m)), **e))
            ctx.api("POST", "/api/setup/employees", dict(next(x for x in ctx.api("GET", "/api/setup")["employees"] if x["id"] == "real-recruiter-lead"), name="李雷"))
            before = {e["id"]: e["prompt"] for e in ctx.api("GET", "/api/setup")["employees"]}

            # A run in which the person corrects 韩梅梅 twice.
            r = t.run("给接口加健康检查")
            r.orchestrate(subtask("T1", t.member("backend")))
            # Said once its session is open, as the person can only then.
            t.fake.board(r.id, "T1")
            for text in SAID:
                wait(lambda: r.act_error("message", subtask="T1", text=text)[0] == 200, f"用户对 T1 说「{text}」", 60)
            t.fake.touch("t1-go")
            r.finish()
            c(True, f"任务里用户两次对{CORRECTED['name']}说别用 7878 端口（{r.id}）")

            # The consolidation keeps it as a preference.
            ws = t.project["id"]
            solo = ctx.api("POST", f"/api/projects/{ws}/memories/consolidate")["solo"]
            text, err = t.fake.board(solo, "lead").call("remember", KEPT)
            c.must(not err, f"整理记下一条偏好（{text[:30]}）")
            t.fake.wait_call("consolidation prompt")
            t.fake.touch("consolidation-go", "补了一条偏好：测试别用 7878 端口")
            wait(lambda: ctx.api("GET", ctx.at(solo))["run"]["status"] == "delivered", "整理已交付", 60)

            def follow_up():
                rows = ctx.api("GET", "/api/steward?lang=zh")["followUps"]["open"]
                return next((f for f in rows if f.get("source") == "consolidation"), None)
            f = wait(follow_up, "整理后 Janus 记下跟进", 60)
            c.must((f.get("suggest") or {}).get("employee") == "recruiter" and "7878" in f["goal"],
                   f"跟进建议交给招聘顾问，目标里有这条纠正（{(f.get('suggest') or {}).get('label')}）")

            # Passed to the recruiter: a chat on the real agent, its first message the goal.
            chat = ctx.api("POST", f"/api/steward/follow-ups/{f['id']}/send", {"who": {"employee": "recruiter"}, "goal": f["goal"]})["run"]
            c(True, f"交给招聘顾问（对话 {chat}）")

            def turn_over():
                evs = ctx.api("GET", ctx.at(chat))["events"]
                asked = next((e["seq"] for e in evs if e["type"] == "user.message"), None)
                done = asked is not None and any(e["type"] == "member.status" and e["seq"] > asked
                                                 and (e.get("data") or {}).get("status") == "waiting_for_input" for e in evs)
                failed = ctx.api("GET", ctx.at(chat))["run"]["status"] in ("failed", "cancelled", "interrupted")
                if failed:
                    raise Failure(f"招聘顾问的对话没有正常结束：{ctx.api('GET', ctx.at(chat))['run']['status']}")
                return evs if done else None
            evs = wait(turn_over, "招聘顾问答完这一轮", 20 * 60, every=5)
            replies = [e["data"].get("text", e["text"]) for e in evs if e["type"] == "member.message"]
            proposed = [x for e in evs if e["type"] == "employees.proposed" for x in e["data"]["employees"]]
            changes = {x.get("changes"): x for x in proposed if x.get("changes")}
            mine = changes.get(t.member("backend"))
            c(mine is not None, f"招聘顾问提议了修改{CORRECTED['name']}（提议改的：{sorted(changes)}；最后一句：{(replies[-1] if replies else '')[:200]}）")
            if mine:
                c("7878" in mine["prompt"] or "空闲端口" in mine["prompt"],
                  f"提议的指令写进了这条纠正：{mine['prompt'][-300:]}（理由：{mine.get('reason')}）")
                c(CORRECTED["prompt"].split("，")[0] in mine["prompt"], "在原来的指令上改，没有整篇重写掉原来的做法")
            others = sorted(set(changes) - {t.member("backend")})
            c(not others, f"没被纠正的{UNTOUCHED['name']}和负责人没有被提议修改（{others}）")
            c(any("共享资料" in x for x in replies), "人人要守的端口约定，回复里建议写进项目的共享资料")
            if ctx.app:
                shown(ctx, c, chat, replies[-1] if replies else "")
            after = {e["id"]: e["prompt"] for e in ctx.api("GET", "/api/setup")["employees"]}
            c(after == before and not any(e["type"] == "employees.created" for e in evs),
              "提议等用户确认：数字员工一个都没有被直接改掉")
        finally:
            # The copied credentials do not outlive the test, even with --keep.
            for d in (("data", "agents"), ("data", "secrets")):
                shutil.rmtree(os.path.join(ctx.home, *d), ignore_errors=True)


def shown(ctx, c, chat, reply):
    """The app shows the recruiter's answer and the proposal the server keeps, still open, and opens
    it for the person to decide on; it is closed undecided."""
    ctx.ui(c, chat, lambda r, s: any(reply in x.get("text", "") for x in r["conversations"]["member:lead"]["rows"]),
           "招聘顾问的最后一句回复整句在对话里", pages=("talk",))
    kept = ctx.api("GET", f"/api/chats/{chat}/proposal?lang=zh")
    if not kept:
        return  # Nothing proposed: failed above.
    want = [(e["n"], e["name"], (e["change"] or {}).get("summary")) for e in kept["employees"]]
    line = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["lines"][str(kept["proposal"])]
    st = ctx.ui(c, chat, lambda r, s: [(p["state"], p["title"], p["employees"]) for p in r["proposals"] if p["proposal"] == kept["proposal"]]
                == [("open", line["title"], [e["name"] for e in line["employees"]])],
                "提议是对话里一张还没处理的卡片，标题和列出的人与服务端一致")
    card = next(p for p in st["run"]["proposals"] if p["proposal"] == kept["proposal"])
    c(card["changes"] == [name for _, name, change in want if change], f"应用：卡片标明是修改已有的人（{card['changes']}）")
    sheet = ctx.app.until(lambda s: s["proposalSheet"] is not None, "确认表单打开了", "proposal-open", show=lambda s: s["proposalSheet"])["proposalSheet"]
    c([(e["n"], e["name"], e["change"]) for e in sheet["employees"]] == want, f"应用：确认表单里改谁、改哪几项和服务端一致（{want}）")
    ctx.app.do("shot real-recruiter-proposal")
    c(drawn(ctx.app.picture("real-recruiter-proposal")), "应用：确认表单画出来了（real-recruiter-proposal.png）")
    ctx.app.do("close-sheet")
