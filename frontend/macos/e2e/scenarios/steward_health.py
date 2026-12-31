"""The steward on Janus itself: what is wrong with an Agent, a source or the wiki's sync is told once in the
conversation, the overview says how each stands, and the settings show the same words."""

import json
import os
import shutil
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward_health", own=True, budget=75)
def steward_health(ctx, c):
    """管家知道 Janus 自身的状况：都正常时什么也不说，概况末尾逐项写着 Agent、运行组件、信息源、Wiki 同步和微信；额度用到 92% 时对话里说一次快用完了，写明还剩多少、何时重置，用得更多时不再说，用完时再说一次；Agent 在对话里被拒绝登录后，设置里显示「登录失效」和处理办法，管家用同样的话说一次，概况里也写着，重启服务后不重复说；重新答上之后设置恢复，再失效才再说；信息源的文件夹没了，概况写明是哪个；应用显示的对话和服务端一致"""
    with ctx.private("steward-health", **ctx.short_waits) as ctx:
        run(ctx, c)


def used(five, week):
    """What the stand-in reports of its account, in the shape of the official ones: how much of the
    five hours and of the week is used."""
    def meter(id_, label, window, percent, hours):
        resets = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + hours * 3600))
        return {"meterId": id_, "label": label, "usedPercent": percent, "window": window, "resetsAt": resets,
                "status": "exceeded" if percent == 100 else "warning" if percent >= 90 else "ok"}  # Claude Code's own word goes before the percent.
    meters = [meter("five_hour", "5-hour limit", "PT5H", five, 3), meter("seven_day", "Weekly limit", "P7D", week, 70)]
    return json.dumps({"fake": {"report": {"pools": [{"poolId": "plan", "label": "Plan usage", "state": "available", "meters": meters}]}}})


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")  # noqa: E731
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-health-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    note = server()["setup"]["actsNote"]
    c("Janus 自己的状况" in note and "能用命令改 Janus 的设置" in note, "同意之前的说明写着它看得到 Janus 自己的状况，你让它做时能改设置")
    c("it can change Janus's settings with commands" in ctx.api("GET", "/api/steward?lang=en")["setup"]["actsNote"], "英文也这样写")

    # The collaborator's Agent, whose chat this is: it reports its quota from its first session on.
    t = ctx.team("health", members=("m1",))
    agent, m1 = t.member_agent["id"], t.member("m1")
    name = t.member_agent["name"]
    t.fake.touch("quota-status.json", used(40, 40))
    ctx.api("POST", f"/api/agents/{agent}/check")
    card = lambda: next(a for a in ctx.api("GET", "/api/setup?lang=zh")["agents"] if a["id"] == agent)  # noqa: E731
    wait(lambda: card()["phase"] == "ok", "Agent 检查通过", 90)
    notes = ctx.path("health", "notes")
    source = ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": notes})["id"]
    ctx.api("POST", "/api/steward/collect", timeout=60)

    trouble = lambda view: [m["text"] for m in view["messages"] if m["kind"] == "trouble"]  # noqa: E731
    overview = lambda: said(ask(ctx, "Janus 现在正常吗", call("status", {})))  # noqa: E731
    said = lambda answer: next(m["text"] for m in server()["messages"] if m["id"] == answer["id"])  # noqa: E731

    def told(n, what):
        """The conversation has `n` lines on Janus itself, in the app as on the server; then two more looks add none."""
        st = same_view(ctx, f"应用的对话和服务端一致：{what}", trouble, "open steward", "steward-tab", want=lambda all_: len(all_) == n)
        time.sleep(5)  # Two of the server's minutes, which are 2 seconds here.
        again = trouble(server())
        c(len(again) == n, f"{what}，只说一次（{again[-1] if again else '什么也没说'}）")
        return trouble(st["steward"])

    seen = overview()
    part = seen.split("Janus 自身", 1)[-1]
    c(all(x in part for x in (f"- Agent {name} · 可用", "的运行组件 · ", "- 信息源 ", "- Wiki 同步 · 没有设置同步", "- 微信 · 没有连接")),
      f"概况末尾逐项写着 Janus 自身的状况（{part[:200]}）")
    told(0, "都正常时什么也不说")

    # Almost used up: the stand-in tells of its account as a turn ends.
    chat = ctx.open_chat(m1, opened=False)

    def turn(text):
        chat.act("message", member="lead", text=text)

    def answered(text):
        turn(text)
        wait(lambda: ctx.replied(chat.id, text), f"对话回复「{text}」", 60)
    t.fake.touch("quota-status.json", used(92, 40))
    answered("第一句")
    low = told(1, "用到 92% 时说快用完了")[0]
    c(low.startswith(f"{name} 的额度快用完了：5 小时还剩 8%，") and "重置" in low and "每周" not in low, f"写明是谁的、还剩多少、何时重置（{low}）")
    t.fake.touch("quota-status.json", used(97, 40))
    answered("第二句")
    told(1, "同一个窗口用得更多，不再说")
    t.fake.touch("quota-status.json", used(100, 40))
    answered("第三句")
    out = told(2, "用完时再说")[1]
    c(out.startswith(f"{name} 的额度用完了：") and "设置 › Agent" in out, f"用完了，写明去哪里换（{out}）")
    shot(ctx, c, "steward-health-quota", "应用：对话里的额度提醒画出来了（steward-health-quota.png）", "open steward")

    # Its sign-in refused in the middle of the work: the settings and the steward say the same.
    expired = os.path.join(t.fake.dir, "signed-out-fake")
    t.fake.touch("signed-out-fake")
    turn("第四句")
    wait(lambda: card()["pill"]["text"] == "登录失效", "设置里显示登录失效", 60)
    problem = card()["problem"]
    line = told(3, "登录失效时说")[2]
    c(problem["title"] in line and problem["fix"] in line, f"管家和设置页说的一样（{line}）")
    seen = overview()
    c("登录失效" in seen and problem["title"] in seen, "问起来，概况里写着登录失效")
    c("e2e-token" not in seen + line, "密钥没有出现在给管家的内容里")
    if app:
        shown = [{"id": agent, "pill": "登录失效", "title": problem["title"]}]
        app.until(lambda s: s["agentProblems"] == shown, "应用的设置里写着登录失效和原因", "open settings:agents", show=lambda s: s["agentProblems"])
        shot(ctx, c, "steward-health-agent", "应用：设置里的「登录失效」和处理办法画出来了（steward-health-agent.png）", "open settings:agents")
        app.do("close-sheet")
    ctx.server.stop()
    ctx.server.start()
    told(3, "重启服务后不重复说")

    # It answers again: right again, and told anew when it expires anew.
    os.remove(expired)
    answered("第五句")
    wait(lambda: card()["pill"]["text"] != "登录失效" and not card().get("problem"), "重新答上后设置里不再写登录失效", 30)
    told(3, "好了不另外说")
    t.fake.touch("signed-out-fake")
    turn("第六句")
    told(4, "再失效时再说一次")

    # The source's folder is gone: the overview names it.
    shutil.rmtree(notes)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    label = next(s for s in server()["sources"] if s["id"] == source)["name"]
    line = next((x for x in overview().splitlines() if x.startswith(f"- 信息源 {label} · ")), "")
    c(line and "正常" not in line, f"文件夹没了，概况写明是哪个信息源（{line}）")
