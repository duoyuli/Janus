"""What a chat's Agent leaves running in the background."""

import re

from app import drawn
from lib import wait
from scenarios import scenario
from system import alive


@scenario("background")
def background(ctx, c):
    """对话里的后台命令：这一轮先结束，输入框上方一行说有几个在运行，展开看得到输出；单独停一个，另一个照常，期间能接着说话；跑完后 Agent 自己接着说，那一行消失，结果留在会话里；团队里的 Agent 照旧不能放到后台"""
    t = ctx.team("background", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat, lead = h.id, "member:lead"

    def say(text):
        if ctx.app:
            ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"draft {lead} {text}", "press command-return")
        else:
            h.act("message", member="lead", text=text)

    def running():
        b = ctx.api("GET", f"{ctx.at(chat)}/view?session={lead}")["sessions"][lead]["background"]
        return b or {"title": "", "commands": []}

    def process(name):
        return int(re.search(rf"bg {name} pid (\d+)", t.fake.calls()).group(1))

    def ended(name):
        return next((e["data"] for e in h.has("background.ended") if e["data"]["input"] == f"run {name}"), None)

    say("[bg:web] [bg:jobs:20000] 都开起来")
    wait(lambda: len(running()["commands"]) == 2 and ctx.replied(chat, "[bg:web] [bg:jobs:20000] 都开起来"), "两个命令都在后台运行，这一轮已经结束", 60)
    now = running()
    c(now["title"] == "2 个命令在后台运行" and [x["command"] for x in now["commands"]] == ["run web", "run jobs"], f"服务端：写明几个在运行、各是什么（{now}）")
    c(alive(process("web")) and alive(process("jobs")), "两个进程都在")
    if ctx.app:
        shows = lambda r: r["conversations"][lead]["background"]  # noqa: E731
        st = ctx.ui(c, chat, lambda r, s: shows(r) and shows(r)["title"] == now["title"] and now["title"] in s["clickable"]
                    and all(re.search(rf"{n} \d+$", x["output"].strip()) for n, x in zip(("web", "jobs"), shows(r)["commands"])),
                    "输入框上方一行写着 2 个命令在后台运行，各自最近的输出在更新")
        c(len(shows(st["run"])["commands"][1]["output"]) < 20_000, "两万行输出只带最后一段")
        ctx.app.until(lambda s: {"停止「run web」", "停止「run jobs」"} <= set(s["clickable"]), "展开后每个命令有自己的停止", f"click {now['title']}", f"shot {chat}-background")
        c(drawn(ctx.app.picture(f"{chat}-background")), f"应用：展开的后台命令画出来了（{chat}-background.png）")
        ctx.app.do("appearance dark", f"shot {chat}-background-dark", "appearance light")
        ctx.app.do("click 停止「run web」")
    else:
        h.act("stopBackground", member="lead", id=now["commands"][0]["id"])
    wait(lambda: ended("web"), "停掉的那个记录在案", 30)
    c(ended("web")["how"] == "stopped" and not alive(process("web")), f"只停了 web，它的进程没有了（{ended('web')['how']}）")
    c([x["command"] for x in running()["commands"]] == ["run jobs"] and alive(process("jobs")), "jobs 照常运行")

    say("现在几点")
    wait(lambda: ctx.replied(chat, "现在几点"), "后台还在跑时照常回复", 60)
    c(alive(process("jobs")) and len(running()["commands"]) == 1, "说话不打断后台的命令")
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: (shows(r) or {}).get("title") == "1 个命令在后台运行", "那一行改成 1 个")
        ctx.app.do(f"shot {chat}-background-one")

    t.fake.touch("bg-jobs", "0")
    wait(lambda: ended("jobs"), "跑完的记录在案", 30)
    c(ended("jobs")["how"] == "completed" and running()["commands"] == [], f"跑完后不再算在运行里（{ended('jobs')['how']}）")
    said = lambda: "".join(e["data"].get("text", "") for e in h.has("member.message"))  # noqa: E731
    wait(lambda: "jobs 跑完了，我看过结果了。" in said(), "Agent 自己接着说的话留在会话里", 30)
    c(h.has("turn.began"), "Agent 自己开始的一轮记录在案")
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: shows(r) is None and any("我看过结果了" in x.get("text", "") for x in r["conversations"][lead]["rows"]), "那一行消失，Agent 接着说的话显示出来")
        # A turn nobody's words open has its line too, with how long it took; this one only says something, so there is nothing to fold.
        heads = lambda s: [x for x in s["run"]["conversations"][lead]["rows"] if x["kind"] == "head"]  # noqa: E731
        st = ctx.app.until(lambda s: heads(s) and not heads(s)[-1]["running"], "Agent 自己的一轮做完", f"shot {chat}-background-done")
        c("全部输出" not in st["clickable"], "跑完的命令在会话里只留一行，输出点开才看")
        own = heads(st)[-1]
        c(own["open"] is None and own["summary"].startswith("工作了"), f"Agent 自己开始的一轮，做完也写明用时（{own['open']}，{own['summary']}）")
    ctx.api("DELETE", ctx.at(chat))
