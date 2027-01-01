"""An earlier chat gone back into after Janus restarts: its agent still has the session, cannot open it for now, or
no longer has it."""

import json

from app import drawn
from lib import wait
from scenarios import openings, scenario, why_failed


@scenario("chat-reopened", own=True, budget=60)
def chat_reopened(ctx, c):
    """重开旧对话：服务重启后再说一句，Agent 用自己的恢复回到原来的会话，不重放、不说换了；登录失效、恢复到一半服务停了时，原来的会话还在，对话页写着没能回去、原因和怎么办，再说一句就接着原来的；Agent 说会话已经没了，才换新会话，页面写明换了和为什么，新会话知道之前说过什么"""
    with ctx.private("chat-reopened") as ctx:
        t = ctx.team("reopened", members=("m1",), member_kind="opencode")
        chat = ctx.open_chat(t.member("m1"))

        def session():
            return [e["data"]["session"] for e in chat.has("member.status") if e["data"].get("session")][-1]

        def say(text):
            """Say it, and wait for what it is answered."""
            n = len(chat.has("member.message"))
            chat.act("message", member="lead", text=text)
            wait(lambda: len(chat.has("member.message")) > n, f"「{text}」有回复", 60)

        def restart(**left):
            ctx.server.stop()
            for name, text in left.items():
                t.fake.touch(name.replace("_", "-"), text)
            ctx.server.start()
            if ctx.app:
                ctx.app.ready()

        say("暗号是鹈鹕")
        first = session()

        restart()
        before = len(t.fake.calls())
        say("还在吗")
        since = t.fake.calls()[before:]
        c(session() == first and "asked session/resume" in since and "asked session/load" not in since and not chat.has("session.replaced"),
          f"服务重启后再说一句：Agent 用自己的恢复回到原来的会话（{first}），没有重放历史，也没有说换了")

        not_now(ctx, c, chat, t, first, session, say, restart)
        gone(ctx, c, chat, t, first, session, say, restart)


def given(chat, session):
    """What session `session` was given to do, in Janus's own words of it."""
    return "\n".join(e["data"]["prompt"] for e in chat.has("session.prompt") if e["data"].get("session") == session and not e["data"].get("via"))


def not_now(ctx, c, chat, t, first, session, say, restart):
    """It cannot be opened now: it is still there."""
    restart(fail_load=json.dumps({"code": -32000, "message": "Authentication required"}))
    path = f"{ctx.at(chat.id)}/view?session=member:lead&detail=1"
    chat.act("message", member="lead", text="第一次说的话")
    wait(lambda: chat.has("run.failed"), "登录失效，没能回到原来的会话", 60)
    problem = ctx.api("GET", path + "&lang=zh")["run"]["problem"]
    english = ctx.api("GET", path + "&lang=en")["run"]["problem"]
    c(chat.has("run.failed")[-1]["data"]["reason"] == "not_reopened" and "没有登录" in problem["title"] and problem["fix"]
      and problem["context"] == "没能回到原来的会话，它还在" and "still there" in english["context"] and not chat.has("session.replaced"),
      f"登录失效：写明原因和怎么办，没有换新会话（{problem}，{english}）")
    if ctx.app:
        ctx.app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["loaded"] and why_failed(s)[0].get("title") == problem["title"]
                      and len(chat.has("run.failed")) > 1 and len(why_failed(s)[1]) == 1,
                      "应用：对话页写着没能回到原来的会话，打开时又试过一次，原因只写一行", "open inbox", f"open solo:{chat.id}", show=why_failed)
        ctx.app.do("shot chat-not-reopened")
        c(drawn(ctx.app.picture("chat-not-reopened")), "应用：对话页写着没能回到原来的会话，和服务端一致（chat-not-reopened.png）")
    t.fake.remove("fail-load")
    say("登录好了")
    heard = given(chat, first)
    c(session() == first and "第一次说的话" in heard and "登录好了" in heard and not chat.has("session.replaced"), "登录好了再说一句：还是原来的会话，两句话都送到")

    # Janus stops while the agent is still at it.
    restart(fail_load="hang")
    mark = len(t.fake.calls())
    opened = openings(chat)
    chat.act("message", member="lead", text="恢复到一半")
    wait(lambda: "refused session/resume" in t.fake.calls()[mark:], "Agent 正在恢复", 60)
    ctx.server.stop()
    t.fake.remove("fail-load")
    ctx.server.start()
    if ctx.app:
        ctx.app.ready()
    say("接着说")
    c(session() == first and openings(chat) >= opened and "恢复到一半" in given(chat, first) and not chat.has("session.replaced"),
      "恢复到一半时服务停了：再说一句，还是原来的会话，那句话也送到了")


def gone(ctx, c, chat, t, first, session, say, restart):
    """Its agent has it no more."""
    restart(fail_load="")
    say("你还记得暗号吗")
    replaced = chat.has("session.replaced")
    c(session() != first and len(replaced) == 1 and replaced[0]["data"]["why"] == "gone" and replaced[0]["data"]["earlier"] == first,
      f"Agent 说会话没了：换了新会话，记下是哪一个、为什么（{replaced and replaced[0]['data']}）")
    layers = [e["data"]["prompt"] for e in chat.has("session.prompt") if e["seq"] > replaced[0]["seq"] - 20]
    c(any("暗号是鹈鹕" in p for p in layers), "新会话知道之前说过什么")

    def line(lang):
        view = ctx.api("GET", f"{ctx.at(chat.id)}/view?session=member:lead&detail=1&lang={lang}")
        return view["lines"][str(replaced[0]["seq"])]["text"]
    c("换了新会话" in line("zh") and "找不到原来的会话了" in line("zh") and "New session" in line("en"), f"服务端写明换了和为什么（{line('zh')}，{line('en')}）")
    if ctx.app:
        said = line("zh")
        ctx.app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["loaded"]
                      and said in [n["text"] for n in s["run"]["conversations"]["member:lead"]["notes"]] and not why_failed(s)[0],
                      "应用：对话里写着换了新会话", f"open solo:{chat.id}")
        ctx.app.do("shot chat-replaced")
        c(drawn(ctx.app.picture("chat-replaced")), "应用：对话里写着换了新会话和为什么（chat-replaced.png）")
    say("再说一句")
    c(len(chat.has("session.replaced")) == 1, "之后再说，不再说换了新会话")
