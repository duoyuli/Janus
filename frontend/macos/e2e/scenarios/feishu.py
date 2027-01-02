"""The steward over Feishu: an app made by scanning the code the app draws, a question answered with a button of its
card, the connection lost and the app turned off, then an app filled in by hand and bound by a number, against a stand-in
for the open platform on the loopback (`JANUS_FEISHU_URL`)."""

import json
import os
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import channel, press, same_view, shot
from stand_in_feishu import SECRET, TICKET, Feishu, buttons, card_words, made, message, pressed
from stand_in_steward import stand_in_sidecar

LINK = "/api/steward/channels/feishu"


@scenario("feishu", own=True, budget=90)
def feishu(ctx, c):
    """管家接飞书：「聊天渠道」先写明经过飞书的服务器、公司管理员可能看得到才连；应用画出二维码，扫码后机器人先打招呼，App Secret 只在密钥文件里；只有扫码的人单独发的话进对话，群里的和别人的不进，同一条重发也只答一次；负责人提问发成带按钮的卡片，别人点没有用，本人点了就回答负责人、卡片换成结果，再点不会再答；断线后自己重连；应用停用时说清去哪里看，恢复后自己接着收；断开后手填 App ID 和 Secret，把 Mac 上的数字发给机器人的人才是本人；连接失效后「重新连接」先列出两种连法，不断开就能换成手填的重新连上"""
    f = Feishu()
    try:
        with ctx.private("feishu", JANUS_FEISHU_URL=f.url) as ctx:
            run(ctx, c, f)
    finally:
        f.server.shutdown()


def run(ctx, c, f):
    stand_in_sidecar(ctx.home, ctx.python)
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    def same(what, pick, *lines, want=lambda _: True):
        """Until the app's Feishu part shows `pick` as the server's does, and it is what `want` waits for."""
        st = same_view(ctx, what, lambda a: pick(channel(a, "feishu")), *(lines or ("open settings:channels",)), want=want)
        return channel(st["steward"], "feishu")

    def both(name, what, *lines):
        for look in ("light", "dark"):
            shot(ctx, c, f"{name}-{look}", f"应用：{what}（{name}-{look}.png）", f"appearance {look}", *lines)

    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                             "key": "sk-e2e-feishu-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    w = same("飞书没连", lambda w: (w["state"], w["intro"], w["ways"]), want=lambda p: p[0] == "off")
    c(any("飞书的服务器" in line and "管理员也可能看得到" in line for line in w["intro"]), "连接前写明经过飞书的服务器，公司管理员可能看得到")
    c([x["id"] for x in w["ways"]] == ["scan", "app"] and w["ways"][1]["inputs"][2]["secret"], "两种连法：扫码，或者手填 App ID 和 App Secret")
    both("steward-feishu-off", "连接前要知道的几句画出来了", "open settings:channels", "steward-channel feishu open")

    # Scanned: the bot is theirs, and writes first.
    press(ctx, "steward-channel feishu connect", "POST", f"{LINK}/connect", {})
    w = same("二维码", lambda w: (w["state"], (w["binding"] or {}).get("step"), (w["binding"] or {}).get("qr")), want=lambda p: p[1] == "scan")
    c(w["binding"]["qr"].startswith(f"{f.url}/page/launcher?user_code=JANUS-E2E"), "应用拿到服务端给的二维码内容")
    both("steward-feishu-scan", "二维码和接下来要做的画出来了", "open settings:channels")
    f.registers.append(made())
    w = same("连上了", lambda w: (w["state"], w["title"]), want=lambda p: p[0] == "connected")
    wait(lambda: f.conn, "长连接", 20)
    c("管家连上了" in f.words(0) and f.sent[0]["receive_id"] == "ou_me", "连上后机器人先给扫码的人发一条")
    c(w["title"] == "已连接 · Janus 管家", f"写着机器人的名字（{w['title']}）")
    secret = os.path.join(ctx.home, "data", "secrets", "steward", "feishu.json")
    shown = json.dumps(view())
    c(SECRET in open(secret).read() and SECRET not in shown and TICKET not in shown and "t-e2e" not in shown, "App Secret 只在密钥文件里，视图里没有它、令牌和票据")
    both("steward-feishu-connected", "已连接的飞书一节画出来了", "open settings:channels")

    f.hand("e1", message("om_1", "ou_x", "我是陌生人"))
    f.hand("e2", message("om_2", "ou_me", "群里的话", chat="group"))
    for key in ("e3", "e3"):
        f.hand(key, message("om_3", "ou_me", "今天有什么要做的\n😀"))
    wait(lambda: len(f.sent) == 2, "回答发回飞书", 120)
    wait(lambda: len([a for a in f.acks if a[0] == "e3"]) == 2, "两次都确认", 20)
    time.sleep(1)
    st = same_view(ctx, "应用的对话和服务端一致", lambda a: [(m["text"], m["viaLabel"], m["delivery"]) for m in a["messages"]], "open steward", "steward-tab",
                   want=lambda p: len(p) == 2 and p[1][2] is not None)
    msgs = st["steward"]["messages"]
    c([m["text"] for m in msgs] == ["今天有什么要做的\n😀", "收到"] and len(f.sent) == 2, "只有本人单独说的话进了对话，重发的只答一次")
    c(msgs[0]["viaLabel"] == "飞书" and msgs[1]["delivery"] == {"ok": True, "text": "已发回飞书"}, "标着「飞书」，回答下写「已发回飞书」")

    # A lead's question is a card with buttons.
    lead = ctx.team("fsdesk").run("把登录页的报错改清楚").lead()
    _, err = lead.call("ask", {"question": "报错写中文还是英文？", "options": ["中文", "英文"]})
    c(not err, "负责人提问")
    wait(lambda: len(f.sent) == 3, "提问发到飞书", 60)
    card = json.loads(f.sent[2]["content"])
    marks = buttons(card)
    c(f.sent[2]["msg_type"] == "interactive" and "报错写中文还是英文？" in card_words(card) and ["中文" in marks[0][0], "英文" in marks[1][0]] == [True, True],
      f"提问发成带按钮的卡片（{[b[0] for b in marks]}）")
    team = lambda: next(m for m in view()["messages"] if m["kind"] == "team")
    asked = team()
    f.hand("p1", pressed("ev-p1", "ou_x", "om_sent_3", marks[0][1]))
    wait(lambda: any(a[0] == "p1" for a in f.acks), "确认别人的点击", 20)
    time.sleep(1)
    c(not f.edited and team() == asked, "别人点了没有用")
    f.hand("p2", pressed("ev-p2", "ou_me", "om_sent_3", marks[1][1]))
    wait(lambda: f.edited, "卡片更新", 60)
    mid, after = f.edited[-1]
    c(mid == "om_sent_3" and not buttons(after) and "英文" in card_words(after), f"本人点了：卡片换成结果，按钮没有了（{card_words(after)[-60:]}）")
    n = (len(f.edited), len(f.sent))
    f.hand("p3", pressed("ev-p3", "ou_me", "om_sent_3", marks[0][1]))
    wait(lambda: any(a[0] == "p3" for a in f.acks), "确认再点的一次", 20)
    time.sleep(1)
    c((len(f.edited), len(f.sent)) == n and "英文" in json.dumps(team(), ensure_ascii=False), "再点不会再答一次")
    shot(ctx, c, "steward-feishu-chat", "应用：对话里飞书来的话和那条提问画出来了（steward-feishu-chat.png）", "open steward", "steward-tab")

    # Lost, it comes back; turned off, it says where to look, and comes back by itself.
    opened = f.opened
    f.cut()
    wait(lambda: f.opened > opened and f.conn, "断线后重连", 30)
    f.off = 10014
    f.cut()
    w = same("应用停用", lambda w: (w["state"], w["problem"]), want=lambda p: p[1] is not None)
    c("是不是停用了" in json.dumps(w["problem"], ensure_ascii=False), "应用停用时说清去开放平台看什么")
    both("steward-feishu-off-there", "应用停用时要做的画出来了", "open settings:channels")
    f.off = None
    same("自己恢复", lambda w: (w["state"], w["problem"]), want=lambda p: p == ("connected", None))
    f.hand("e4", message("om_4", "ou_me", "回来了吗"))
    wait(lambda: len(f.sent) == n[1] + 1, "恢复后照样回答", 120)

    press(ctx, "steward-channel feishu disconnect", "DELETE", LINK)
    same("断开了", lambda w: w["state"], want=lambda p: p == "off")
    wait(lambda: f.conn is None, "长连接关了", 20)
    c(not os.path.exists(secret), "断开后长连接关掉，凭据文件删掉")

    # An app of theirs, filled in: whoever sends the number is the person.
    if ctx.app:
        ctx.app.do("open settings:channels", "steward-channel feishu open", "steward-channel feishu way app")
    both("steward-feishu-by-hand", "手填的几步和输入框画出来了", "open settings:channels")
    given = {"site": "feishu", "app": "cli_e2e", "secret": SECRET}
    press(ctx, "steward-channel feishu connect " + " ".join(f"{k}={v}" for k, v in given.items()), "POST", f"{LINK}/connect", {"way": "app", "given": given})
    w = same("要发的数字", lambda w: (w["line"], (w["binding"] or {}).get("say")), want=lambda p: p[1] is not None)
    c("card.action.trigger" in w["line"] and w["binding"]["link"]["url"].endswith("/app"), "写清在开放平台还要做什么，并给出网址")
    both("steward-feishu-number", "要发给机器人的数字画出来了", "open settings:channels")
    wait(lambda: f.conn, "等数字的长连接", 20)
    number = w["binding"]["say"]["text"]
    f.hand("n1", message("om_n1", "ou_x", "你好"))
    f.hand("n2", message("om_n2", "ou_me", number))
    same("认出本人", lambda w: w["state"], want=lambda p: p == "connected")
    wait(lambda: f.sent[-1]["msg_type"] == "text" and "管家连上了" in f.words(-1), "打招呼", 20)
    c(f.sent[-1]["receive_id"] == "ou_me", "发来数字的人就是本人")
    c(number not in [m["text"] for m in view()["messages"]], "数字不进对话")

    # No longer known there: connected again by either way, with no need to disconnect first.
    f.off = 20002
    f.cut()
    w = same("连接失效", lambda w: (w["state"], w["problem"], w["ways"]), want=lambda p: p[0] == "lapsed")
    c([a["label"] for a in w["problem"]["actions"]] == ["重新连接"], "失效时给出「重新连接」")
    if ctx.app:
        st = ctx.app.until(lambda s: s["stewardChannelsOpen"] == ["feishu"], "「重新连接」先列出连法", "open settings:channels", "steward-channel feishu again", show=lambda s: s["stewardChannelsOpen"])
        c(channel(st["steward"], "feishu")["state"] == channel(view(), "feishu")["state"] == "lapsed", "还没开始扫码，能换成「用已有的应用」")
    both("steward-feishu-again", "失效后点了「重新连接」，两种连法画出来了", "open settings:channels", "steward-channel feishu again")
    f.off = None
    press(ctx, ["steward-channel feishu way app", "steward-channel feishu connect " + " ".join(f"{k}={v}" for k, v in given.items())], "POST", f"{LINK}/connect", {"way": "app", "given": given})
    w = same("重新连接的数字", lambda w: (w["state"], (w["binding"] or {}).get("say")), want=lambda p: p[1] is not None)
    wait(lambda: f.conn, "等数字的长连接", 20)
    f.hand("n3", message("om_n3", "ou_me", w["binding"]["say"]["text"]))
    same("重新连上", lambda w: (w["state"], w["problem"]), want=lambda p: p == ("connected", None))
    if ctx.app:
        ctx.app.do("appearance light")
