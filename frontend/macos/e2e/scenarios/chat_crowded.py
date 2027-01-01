"""All that a chat's page can hold at once: over the composer, and under what the person reads further up."""

import time

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.chat_turns import settled, stays, moves
from scenarios.chats import _lead as lead

LONG = "排在最后的一条：" + "把客户列表也查一下，按地区分好，注明最近一次联系的时间；" * 6


@scenario("chat-crowded", own=True, app=True, budget=120)
def chat_crowded(ctx, c):
    """对话的一页上凑在一起：往上翻着读长回复时，排着的消息接着开始下一轮，读的地方不动；计划、后台命令、几个审批和排队的消息同时在输入框上方，窗口最小、深浅色和英文时输入框都还在窗口里，也都按得到"""
    # Of its own: it turns the app, and with it the service, to English and back.
    with ctx.private("chat-crowded") as ctx:
        _run(ctx, c)


def _run(ctx, c):
    t = ctx.team("chat-crowded", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat, app = h.id, ctx.app
    here = f"open {ctx.owner(chat)}:{chat}"
    say = lambda text: h.act("message", member="lead", text=text)  # noqa: E731
    served = lambda: ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")  # noqa: E731
    head = lambda s: [r for r in lead(s)["rows"] if r["kind"] == "head"][-1]  # noqa: E731

    # A long answer is over and the message in the queue starts the next turn, while the person is at the answer.
    app.do("size 1000x700", "density summary")
    say("[long] [stay] 写一份长的")
    app.until(lambda s: head(s)["running"] and settled(s["run"]["conversation"]) and s["run"]["conversation"]["content"] > 4000, "长回复写出来了", here)
    say("[stream] [stay] 接着做")
    app.until(lambda s: len(lead(s)["pending"]) == 1, "下一条排着队")
    app.until(lambda s: not s["run"]["conversation"]["following"], "往上翻了", "swipe 900")
    time.sleep(1)
    before = app.do(f"shot {chat}-reading-before")["run"]["conversation"]
    t.fake.touch("chat-go")
    app.until(lambda s: len([r for r in lead(s)["rows"] if r["kind"] == "head"]) == 2 and head(s)["running"], "下一轮开始")
    # It says something: from then on the service has only the beginning of the long answer.
    wait(lambda: any(r["kind"] == "text" and r.get("open") is False for r in served()["sessions"]["member:lead"]["rows"]), "上一轮的长回复只剩开头", 60)
    time.sleep(1)
    after = app.do(f"shot {chat}-reading-after")["run"]["conversation"]
    c(not after["following"] and stays(before, after) and after["content"] >= before["content"],
      f"应用：读着的长回复不因为下一轮开始而缩短，看着的地方不动（{before['content']} → {after['content']}，动了的 {moves(before, after)}）")
    st = app.until(lambda s: settled(s["run"]["conversation"]) and s["run"]["conversation"]["content"] < 3000, "回到最新一行，上一轮的长回复收成开头一段", "scroll-end",
                   show=lambda s: s["run"]["conversation"]["content"])
    t.fake.touch("chat-go")
    app.until(lambda s: not head(s)["running"], "第二轮做完")

    # Everything at once.
    say("[plan] [bg:web] [bg:jobs:2000] [ask-two] 都要")
    wait(lambda: len([k for k in served()["cards"] if k["kind"] == "approval"]) == 2, "两个审批", 60)
    for text in ("先看看文档", "再把测试跑一遍", LONG):
        say(text)
    st = app.until(lambda s: len(lead(s)["pending"]) == 3 and len(lead(s)["requests"]) == 2 and lead(s)["background"] and lead(s)["plan"]["shown"], "计划、后台命令、审批和排队都在")
    for language in ("zh-Hans", "en"):
        app.do(f"guide-language {language}")
        for size in ("980x640", "1280x860"):
            for look in ("light", "dark"):
                name = f"{chat}-crowded-{language}-{size}-{look}"
                st = app.do(f"size {size}", f"appearance {look}", f"shot {name}")
                c(st["composerInWindow"] and drawn(app.picture(name)), f"应用：都凑在一起，输入框还在窗口里（{name}.png）")
    app.do("guide-language zh-Hans", "appearance system", "size 980x640")
    st = app.do("click 2 个命令在后台运行", f"shot {chat}-crowded-open")
    c(st["composerInWindow"] and drawn(app.picture(f"{chat}-crowded-open")), f"应用：后台命令再展开，输入框还在窗口里（{chat}-crowded-open.png）")
    c(not st.get("unknown"), f"没有不认识的命令（{st.get('unknown')}）")
