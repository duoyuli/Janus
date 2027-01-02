"""The steward over WeChat: connecting by the code the
app draws, a number typed on the Mac, a message from the phone answered back in its context, and
disconnecting, against a stand-in for Tencent's iLink on the loopback (`JANUS_WECHAT_URL`)."""

import json
import os
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import channel, press, same_view, shot
from stand_in_ilink import ILink, message
from stand_in_steward import stand_in_sidecar


@scenario("wechat", own=True, budget=45)
def wechat(ctx, c):
    """管家接微信：设置 › 管家的「聊天渠道」先写明经过微信的服务器才连；应用画出服务端给的二维码，在 Mac 上输入手机显示的数字（输错一次重输）后连上，凭据只在密钥文件里；手机上扫码的人发来的话写进对话、标着「微信」，回答带着那条消息的 context_token 发回去，回答下写「已发回微信」；别人发的不进对话；在简报页的面板里选了「简报同时发到 微信」后，写好的简报带着最近那条消息的 context_token 发到微信，简报页写「已发到微信」；过了 24 小时，任务的两条提问不发，用户再说话时合成一条「期间有 2 件事」先发出，团队消息卡片下写着合成一条发到了微信；令牌失效时微信一节写着连接失效；断开后凭据删掉、通知了 iLink；应用显示的每一块都和服务端的视图一致"""
    ilink = ILink()
    try:
        with ctx.private("wechat", JANUS_WECHAT_URL=ilink.url) as ctx:
            run(ctx, c, ilink)
    finally:
        ilink.server.shutdown()


def run(ctx, c, ilink):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    def same(what, pick, *lines, want=lambda _: True):
        """Until the app's WeChat tab shows `pick` as the server's does, and it is what `want` waits for."""
        return same_view(ctx, what, lambda a: pick(channel(a, "wechat")), *(lines or ("open settings:channels",)), want=want)

    code, said = ctx.api_error("POST", "/api/steward/channels/wechat/connect", {})
    c(code == 400 and "先设置好管家" in str(said), f"管家没设置好时不能连微信（{said}）")
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-wechat-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    st = same("应用的微信一节：没连", lambda w: (w["state"], w["intro"], w["ways"]), "open settings:channels", want=lambda p: p[0] == "off")
    w = channel(st["steward"], "wechat")
    c(w["state"] == "off", "微信没连")
    if app:
        c(st["settings"] is True and st["settingsTab"] == "steward", "设置 › 管家里有「微信」一节")
    c(any("微信的服务器" in line for line in w["intro"]) and any("超过时等你下次在微信里说话再发" in line for line in w["intro"])
      and w["ways"][0]["button"] == "我知道了，连接微信", "连接前写明经过微信的服务器、24 小时外等用户下次说话再发，按钮是「我知道了，连接微信」")
    shot(ctx, c, "steward-wechat-off", "应用：没连时，点了「连接」之后要知道的几句画出来了（steward-wechat-off.png）", "open settings:channels", "steward-channel wechat open")

    # Connect as the button does: the code shows, the phone asks for a number, the Mac types it.
    press(ctx, "steward-channel wechat connect", "POST", "/api/steward/channels/wechat/connect", {})
    st = same("应用画出二维码", lambda w: (w["state"], (w["binding"] or {}).get("step"), (w["binding"] or {}).get("qr")),
              want=lambda p: p[1] == "scan")
    b = channel(st["steward"], "wechat")["binding"]
    c(b["step"] == "scan" and b["qr"] == "https://liteapp.weixin.qq.com/q/janus-e2e", "正在连：应用拿到服务端给的二维码内容")
    shot(ctx, c, "steward-wechat-scan", "应用：二维码和接下来的几步画出来了（steward-wechat-scan.png）", "open settings:channels")
    ilink.then(statuses=[{"status": "scaned"}, {"status": "need_verifycode"}])
    st = same("手机要数字", lambda w: (w["binding"] or {}).get("step"), want=lambda p: p == "code")
    c(channel(st["steward"], "wechat")["binding"]["step"] == "code" and channel(st["steward"], "wechat")["binding"]["qr"] is None, "手机要数字：微信一节换成输入框，不再画二维码")
    shot(ctx, c, "steward-wechat-code", "应用：输入数字的一步画出来了（steward-wechat-code.png）", "open settings:channels")
    # A wrong number: the phone asks again, the tab says so, and the next one goes through.
    polled = len(ilink.polls)
    ilink.then(statuses=[{"status": "need_verifycode"}])
    press(ctx, "steward-channel wechat pin 135790", "POST", "/api/steward/channels/wechat/pin", {"code": "135790"})
    st = same("数字不对", lambda w: (w["line"], (w["binding"] or {}).get("wrong")), want=lambda p: p[1] is True)
    w = channel(st["steward"], "wechat")
    c(w["line"] == "数字不对，重新输入。" and w["binding"]["step"] == "code", "数字不对：微信一节说重新输入，还是输入框")
    c(any("verify_code=135790" in p for p in ilink.polls[polled:]), "输错的数字也随下一次轮询发给了 iLink")
    shot(ctx, c, "steward-wechat-wrong", "应用：数字不对的一步画出来了（steward-wechat-wrong.png）", "open settings:channels")
    polled = len(ilink.polls)
    ilink.then(statuses=[{"status": "scaned"}, {"status": "confirmed", "bot_token": "bt-e2e-secret", "ilink_bot_id": "bot-e2e",
                                                  "baseurl": ilink.url, "ilink_user_id": "me@im.wechat"}])
    press(ctx, "steward-channel wechat pin 246810", "POST", "/api/steward/channels/wechat/pin", {"code": "246810"})
    st = same("连上了", lambda w: (w["state"], w["title"], w["line"]), want=lambda p: p[0] == "connected")
    c(channel(st["steward"], "wechat")["state"] == "connected", "在 Mac 上输入数字后连上了")
    c(any("verify_code=246810" in p for p in ilink.polls[polled:]), "数字随下一次轮询发给 iLink")
    secret = os.path.join(ctx.home, "data", "secrets", "steward", "wechat.json")
    view = json.dumps(ctx.api("GET", "/api/steward?lang=zh"))
    c(os.path.exists(secret) and "bt-e2e-secret" in open(secret).read() and "bt-e2e-secret" not in view and "246810" not in view,
      "凭据只在密钥文件里，视图里没有凭据和数字")
    wait(lambda: "notifystart" in ilink.notices, "开始收消息", 30)

    # The person writes from the phone; a stranger too.
    ilink.then(updates=[{"ret": 0, "get_updates_buf": "c1", "msgs": [
        message(1001, "stranger@im.wechat", "我是陌生人", "ctx-x"),
        message(1002, "me@im.wechat", "今天有什么要做的", "ctx-me"),
    ]}])
    wait(lambda: len(ilink.sent) == 1, "回答发回微信", 120)
    sent = ilink.sent[0]
    c(sent["to_user_id"] == "me@im.wechat" and sent["context_token"] == "ctx-me" and sent["item_list"][0]["text_item"]["text"] == "收到",
      "回答发给扫码的人，带着它回答的那条消息的 context_token")
    pick = lambda a: [(m["text"], m["via"], m["viaLabel"], m["delivery"]) for m in a["messages"]]
    st = same_view(ctx, "应用的对话和服务端一致", pick, "open steward", "steward-tab", want=lambda p: len(p) == 2 and p[1][3] is not None)
    msgs = st["steward"]["messages"]
    c([m["text"] for m in msgs] == ["今天有什么要做的", "收到"], "只有扫码的人说的话进了对话，陌生人的没有")
    c(msgs[0]["viaLabel"] == "微信" and msgs[1]["delivery"] == {"ok": True, "text": "已发回微信"}, "微信来的话标着「微信」，回答下写「已发回微信」")
    shot(ctx, c, "steward-wechat-chat", "应用：对话里微信的标记和发回的结果画出来了（steward-wechat-chat.png）", "open steward", "steward-tab")

    st = same("已连接的一行", lambda w: (w["state"], w["title"], w["line"]), "open settings:channels", want=lambda p: p[0] == "connected")
    w = channel(st["steward"], "wechat")
    c(w["line"].startswith("最近收到 ") and w["line"].endswith("之后 24 小时内能回你"), f"已连接：一行写着最近收到和回复期限（{w['line']}）")
    shot(ctx, c, "steward-wechat-connected", "应用：已连接的微信一节画出来了（steward-wechat-connected.png）", "open settings:channels")

    # The brief also goes to WeChat once chosen in its panel: at once, within the 24 hours of the
    # person's message, in its context; the brief page says it went.
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    st = same_view(ctx, "应用的「简报同时发到」和服务端一致", lambda a: a["setup"]["briefTo"], "open steward", "steward-tab briefs")
    to = st["steward"]["setup"]["briefTo"]
    c(len(to) == 1 and to[0]["label"] == "微信" and to[0]["on"] is False and to[0]["enabled"] is True and "24 小时" in to[0]["note"],
      f"连上微信后，简报面板里能选「简报同时发到 微信」，默认不发，写明经过微信的服务器和 24 小时（{to}）")
    press(ctx, ["open steward", "steward-tab briefs", "steward-brief-at off briefPush", "steward-schedule open"],
          "PUT", "/api/steward/settings", {"briefOn": False, "briefPush": True})
    same_view(ctx, "选了发到微信", lambda a: a["setup"]["briefTo"], want=lambda to: to[0]["on"] is True)
    if app:
        app.until(lambda s: s.get("stewardScheduleOpen") is True, "面板打开", "open steward")
    shot(ctx, c, "steward-brief-wechat", "应用：简报面板里「简报同时发到 微信」画出来了（steward-brief-wechat.png）", "open steward")
    if app:
        app.do("open steward", "steward-schedule")
    brief = ctx.api("POST", "/api/steward/brief", timeout=120)["id"]
    wait(lambda: len(ilink.sent) == 2, "简报发到微信", 60)
    sent = ilink.sent[1]
    c(sent["context_token"] == "ctx-me" and sent["item_list"][0]["text_item"]["text"].startswith("今天的简报 · "),
      f"简报带着最近那条消息的 context_token 发到微信，开头写明是今天的简报（{sent['item_list'][0]['text_item']['text'][:30]}）")
    st = same_view(ctx, "应用的简报写着发到了微信", lambda a: a["brief"] and (a["brief"]["id"], a["brief"]["meta"]),
                   "open steward", "steward-tab briefs", "steward-brief latest", want=lambda b: b and b[0] == brief and "微信" in b[1])
    c(st["steward"]["brief"]["meta"].endswith("已发到微信"), f"简报页写着「已发到微信」，和服务端一致（{st['steward']['brief']['meta']}）")
    shot(ctx, c, "steward-brief-sent", "应用：简报页的「已发到微信」画出来了（steward-brief-sent.png）", "open steward", "steward-tab briefs")

    # Past the 24 hours, the runs' questions wait; when the person writes again, they go as one
    # message, then the answer.
    kept = json.load(open(secret))
    kept["contextAt"] = int(time.time() * 1000) - 30 * 3600 * 1000
    with open(secret, "w") as f:
        json.dump(kept, f)
    t = ctx.team("wxdesk")
    for goal, q in [("把登录页的报错改清楚", "报错写中文还是英文？"), ("首页改成深色", "深色用纯黑还是深灰？")]:
        r = t.run(goal)
        text, err = r.lead().call("ask", {"question": q, "options": ["A", "B"]})
        c(not err, f"负责人提问：{q}")
    teams = lambda a: [m for m in a["messages"] if m["kind"] == "team"]
    wait(lambda: len(teams(ctx.api("GET", "/api/steward?lang=zh"))) == 2, "两条提问写进对话", 60)
    time.sleep(1)
    c(len(ilink.sent) == 2, "过了 24 小时，提问没有发到微信")
    ilink.then(updates=[{"ret": 0, "get_updates_buf": "c2", "msgs": [message(1003, "me@im.wechat", "在吗", "ctx-me2")]}])
    wait(lambda: len(ilink.sent) == 4, "攒下的提问合成一条发出，再回答", 120)
    digest = ilink.sent[2]["item_list"][0]["text_item"]["text"]
    c(ilink.sent[2]["context_token"] == "ctx-me2" and digest.startswith("期间有 2 件事：\n- 「wxdesk」项目的团队「") and "」 · 提问 #1" in digest
      and "#2" in digest and "回复时带上编号" in digest, f"两条提问合成一条「期间有 2 件事」发到微信（{digest[:60]}）")
    merged = {"ok": True, "text": "已和期间的其他消息合成一条发到微信"}
    same_view(ctx, "应用的团队消息写着合成一条发到了微信", lambda a: [m["parts"] for m in teams(a)], "open steward", "steward-tab",
              want=lambda parts: [p["delivery"] for p in parts] == [merged, merged])
    c(True, "团队消息卡片下写「已和期间的其他消息合成一条发到微信」，和服务端一致")
    shot(ctx, c, "steward-wechat-digest", "应用：合成一条发出的团队消息画出来了（steward-wechat-digest.png）", "open steward", "steward-tab")

    # iLink says the token is no longer good: the tab says the connection lapsed.
    ilink.then(updates=[{"ret": -14, "errcode": -14, "errmsg": "session timeout"}])
    st = same("连接失效", lambda w: (w["state"], w["title"], w["line"], w["problem"]), want=lambda p: p[0] == "lapsed")
    w = channel(st["steward"], "wechat")
    c(w["title"].startswith("连接失效") and w["problem"]["title"] == "微信的连接失效了" and "一小时后" in w["problem"]["fix"] and w["problem"]["actions"][0]["label"] == "重新连接" and w["disconnect"] == "断开",
      "iLink 说令牌失效后，微信一节写着连接失效、一小时后再试，可以重新连接或断开")
    c(w["confirm"] == channel(ctx.api("GET", "/api/steward?lang=zh"), "wechat")["confirm"] and w["confirm"]["ok"] == "断开",
      "断开前确认框的文字来自服务端")
    shot(ctx, c, "steward-wechat-lapsed", "应用：连接失效的微信一节画出来了（steward-wechat-lapsed.png）", "open settings:channels")

    press(ctx, "steward-channel wechat disconnect", "DELETE", "/api/steward/channels/wechat")
    st = same("断开了", lambda w: w["state"], "open settings:channels", want=lambda p: p == "off")
    c(channel(st["steward"], "wechat")["state"] == "off" and not os.path.exists(secret), "断开后回到没连，凭据文件删掉了")
    wait(lambda: "notifystop" in ilink.notices, "通知 iLink 停止", 30)
    c(True, "断开时通知了 iLink")
    kinds = [m["kind"] for m in ctx.api("GET", "/api/steward?lang=zh")["messages"]]
    c(kinds.count("team") == 2 and len(kinds) == 7, f"对话里的消息留着：微信来的两问两答、写了简报的那一行和两条团队消息（{kinds}）")
