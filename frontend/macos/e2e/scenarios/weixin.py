"""The assistant over WeChat (docs/domains/20261202-assistant.md#weixin): connecting by the code the
app draws, a number typed on the Mac, a message from the phone answered back in its context, and
disconnecting, against a stand-in for Tencent's iLink on the loopback (`JANUS_WEIXIN_URL`)."""

import json
import os
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.assistant import stand_in_sidecar


class ILink:
    """A stand-in iLink: what it answers next (`statuses`, `updates`) and what it was sent."""

    def __init__(self):
        self.lock = threading.Lock()
        self.statuses, self.updates, self.polls, self.sent, self.notices = [], [], [], [], []
        stand_in = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def answer(self, body):
                data = json.dumps(body).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                with stand_in.lock:
                    stand_in.polls.append(self.path)
                    nxt = stand_in.statuses.pop(0) if stand_in.statuses else None
                if nxt is None:
                    time.sleep(0.3)
                self.answer(nxt or {"status": "wait"})

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
                path = self.path.split("?")[0]
                if path.endswith("/get_bot_qrcode"):
                    return self.answer({"qrcode": "q1", "qrcode_img_content": "https://liteapp.weixin.qq.com/q/janus-e2e"})
                if path.endswith("/getupdates"):
                    with stand_in.lock:
                        nxt = stand_in.updates.pop(0) if stand_in.updates else None
                    if nxt is None:
                        time.sleep(0.3)
                    return self.answer(nxt or {"ret": 0, "msgs": [], "get_updates_buf": ""})
                if path.endswith("/sendmessage"):
                    with stand_in.lock:
                        stand_in.sent.append(body["msg"])
                    return self.answer({"ret": 0})
                if path.endswith("/getconfig"):
                    return self.answer({"ret": 0, "typing_ticket": "tk"})
                if path.endswith("/notifystart") or path.endswith("/notifystop"):
                    with stand_in.lock:
                        stand_in.notices.append(path.rsplit("/", 1)[1])
                return self.answer({"ret": 0})

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def then(self, **kw):
        with self.lock:
            for k, v in kw.items():
                getattr(self, k).extend(v)


def message(mid, sender, text, context):
    return {"message_id": mid, "from_user_id": sender, "to_user_id": "bot-e2e", "message_type": 1, "message_state": 2,
            "create_time_ms": int(time.time() * 1000), "context_token": context,
            "item_list": [{"type": 1, "text_item": {"text": text}}]}


@scenario("weixin", own=True, budget=45)
def weixin(ctx, c):
    """助理接微信：助理设置的「微信」页签先写明经过微信的服务器才连；应用画出服务端给的二维码，在 Mac 上输入手机显示的数字（输错一次重输）后连上，凭据只在密钥文件里；手机上扫码的人发来的话写进对话、标着「微信」，回答带着那条消息的 context_token 发回去，回答下写「已发回微信」；别人发的不进对话；在简报面板里选了「简报同时发到 微信」后，写好的简报带着最近那条消息的 context_token 发到微信，简报页写「已发到微信」；令牌失效时页签写着连接失效；断开后凭据删掉、通知了 iLink；应用显示的每一块都和服务端的视图一致"""
    ilink = ILink()
    try:
        with ctx.private("weixin", JANUS_WEIXIN_URL=ilink.url) as ctx:
            run(ctx, c, ilink)
    finally:
        ilink.server.shutdown()


def run(ctx, c, ilink):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server_weixin = lambda: ctx.api("GET", "/api/assistant?lang=zh")["weixin"]
    def same(what, pick, *lines, want=lambda _: True):
        """Until the app's WeChat tab shows `pick` as the server's does, and it is what `want` waits for."""
        return app.until(lambda s: s.get("assistant") is not None and want(pick(s["assistant"]["weixin"]))
                         and pick(s["assistant"]["weixin"]) == pick(server_weixin()), what, *lines)

    c(ctx.api_error("POST", "/api/assistant/weixin/connect")[0] == 400, "助理没设置好时不能连微信")
    ctx.api("PUT", "/api/assistant/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-weixin-0123456789"})
    ctx.api("POST", "/api/assistant/consent", {"agree": True})

    st = same("应用的微信页签：没连", lambda w: (w["state"], w["intro"], w["button"]), "assistant-page weixin", want=lambda p: p[0] == "off")
    w = st["assistant"]["weixin"]
    c(st["assistantSettings"] is True and st["assistantSettingsTab"] == "weixin" and w["state"] == "off", "助理设置有「微信」页签，没连")
    c(any("微信的服务器" in line for line in w["intro"]) and w["button"] == "我知道了，连接微信", "连接前写明经过微信的服务器，按钮是「我知道了，连接微信」")
    app.do("assistant-page weixin", "shot assistant-weixin-off")
    c(drawn(app.picture("assistant-weixin-off")), "应用：没连时的页签画出来了（assistant-weixin-off.png）")

    # Connect as the button does: the code shows, the phone asks for a number, the Mac types it.
    st = app.do("assistant-weixin connect")
    st = same("应用画出二维码", lambda w: (w["state"], (w["binding"] or {}).get("step"), (w["binding"] or {}).get("qr")),
              want=lambda p: p[1] == "scan")
    b = st["assistant"]["weixin"]["binding"]
    c(b["step"] == "scan" and b["qr"] == "https://liteapp.weixin.qq.com/q/janus-e2e", "正在连：应用拿到服务端给的二维码内容")
    app.do("assistant-page weixin", "shot assistant-weixin-scan")
    c(drawn(app.picture("assistant-weixin-scan")), "应用：二维码和接下来的几步画出来了（assistant-weixin-scan.png）")
    ilink.then(statuses=[{"status": "scaned"}, {"status": "need_verifycode"}])
    st = same("手机要数字", lambda w: (w["binding"] or {}).get("step"), want=lambda p: p == "code")
    c(st["assistant"]["weixin"]["binding"]["step"] == "code" and st["assistant"]["weixin"]["binding"]["qr"] is None, "手机要数字：页签换成输入框，不再画二维码")
    app.do("assistant-page weixin", "shot assistant-weixin-code")
    c(drawn(app.picture("assistant-weixin-code")), "应用：输入数字的一步画出来了（assistant-weixin-code.png）")
    # A wrong number: the phone asks again, the tab says so, and the next one goes through.
    polled = len(ilink.polls)
    ilink.then(statuses=[{"status": "need_verifycode"}])
    app.do("assistant-weixin pin 135790")
    st = same("数字不对", lambda w: (w["line"], (w["binding"] or {}).get("wrong")), want=lambda p: p[1] is True)
    w = st["assistant"]["weixin"]
    c(w["line"] == "数字不对，重新输入。" and w["binding"]["step"] == "code", "数字不对：页签说重新输入，还是输入框")
    c(any("verify_code=135790" in p for p in ilink.polls[polled:]), "输错的数字也随下一次轮询发给了 iLink")
    app.do("assistant-page weixin", "shot assistant-weixin-wrong")
    c(drawn(app.picture("assistant-weixin-wrong")), "应用：数字不对的一步画出来了（assistant-weixin-wrong.png）")
    polled = len(ilink.polls)
    ilink.then(statuses=[{"status": "scaned"}, {"status": "confirmed", "bot_token": "bt-e2e-secret", "ilink_bot_id": "bot-e2e",
                                                  "baseurl": ilink.url, "ilink_user_id": "me@im.wechat"}])
    app.do("assistant-weixin pin 246810")
    st = same("连上了", lambda w: (w["state"], w["rows"]), want=lambda p: p[0] == "connected")
    c(st["assistant"]["weixin"]["state"] == "connected", "在 Mac 上输入数字后连上了")
    c(any("verify_code=246810" in p for p in ilink.polls[polled:]), "数字随下一次轮询发给 iLink")
    secret = os.path.join(ctx.home, "data", "secrets", "assistant", "weixin.json")
    view = json.dumps(ctx.api("GET", "/api/assistant?lang=zh"))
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
    st = app.until(lambda s: s.get("assistant") is not None and pick(s["assistant"]) == pick(ctx.api("GET", "/api/assistant?lang=zh"))
                   and len(s["assistant"]["messages"]) == 2 and s["assistant"]["messages"][1]["delivery"] is not None,
                   "应用的对话和服务端一致", "open assistant", "assistant-page home")
    msgs = st["assistant"]["messages"]
    c([m["text"] for m in msgs] == ["今天有什么要做的", "收到"], "只有扫码的人说的话进了对话，陌生人的没有")
    c(msgs[0]["viaLabel"] == "微信" and msgs[1]["delivery"] == {"ok": True, "text": "已发回微信"}, "微信来的话标着「微信」，回答下写「已发回微信」")
    app.do("open assistant", "assistant-page home", "shot assistant-weixin-chat")
    c(drawn(app.picture("assistant-weixin-chat")), "应用：对话里微信的标记和发回的结果画出来了（assistant-weixin-chat.png）")

    st = same("已连接的几行", lambda w: (w["state"], w["rows"]), "assistant-page weixin", want=lambda p: p[0] == "connected")
    rows = {r["label"]: r["value"] for r in st["assistant"]["weixin"]["rows"]}
    c("24 小时内能回你" in rows.get("回复期限", ""), f"已连接：写着回复期限 {rows}")
    app.do("assistant-page weixin", "shot assistant-weixin-connected")
    c(drawn(app.picture("assistant-weixin-connected")), "应用：已连接的页签画出来了（assistant-weixin-connected.png）")

    # The brief also goes to WeChat once chosen in its panel: at once, within the 24 hours of the
    # person's message, in its context; the brief page says it went.
    server = lambda: ctx.api("GET", "/api/assistant?lang=zh")
    st = app.until(lambda s: s.get("assistant") is not None and s["assistant"]["setup"]["briefTo"] == server()["setup"]["briefTo"],
                   "应用的「简报同时发到」和服务端一致", "open assistant", "assistant-page briefs")
    to = st["assistant"]["setup"]["briefTo"]
    c(len(to) == 1 and to[0]["label"] == "微信" and to[0]["on"] is False and to[0]["enabled"] is True and "24 小时" in to[0]["note"],
      f"连上微信后，简报面板里能选「简报同时发到 微信」，默认不发，写明经过微信的服务器和 24 小时（{to}）")
    app.do("open assistant", "assistant-page briefs", "assistant-brief-at off briefWeixin", "assistant-schedule open")
    st = app.until(lambda s: s.get("assistantScheduleOpen") is True and s["assistant"]["setup"]["briefTo"][0]["on"] is True,
                   "选了发到微信，面板打开", "open assistant")
    app.do("open assistant", "shot assistant-brief-weixin")
    c(drawn(app.picture("assistant-brief-weixin")), "应用：简报面板里「简报同时发到 微信」画出来了（assistant-brief-weixin.png）")
    app.do("open assistant", "assistant-schedule")
    brief = ctx.api("POST", "/api/assistant/brief", timeout=120)["id"]
    wait(lambda: len(ilink.sent) == 2, "简报发到微信", 60)
    sent = ilink.sent[1]
    c(sent["context_token"] == "ctx-me" and sent["item_list"][0]["text_item"]["text"].startswith("今天的简报 · "),
      f"简报带着最近那条消息的 context_token 发到微信，开头写明是今天的简报（{sent['item_list'][0]['text_item']['text'][:30]}）")
    st = app.until(lambda s: s.get("assistant") is not None and (s["assistant"].get("brief") or {}).get("id") == brief
                   and s["assistant"]["brief"]["sent"] == server()["brief"]["sent"] and s["assistant"]["brief"]["sent"] is not None,
                   "应用的简报写着发到了微信", "open assistant", "assistant-page briefs", "assistant-brief latest")
    c(st["assistant"]["brief"]["sent"] == {"ok": True, "text": "已发到微信"}, "简报页写着「已发到微信」，和服务端一致")
    app.do("open assistant", "assistant-page briefs", "shot assistant-brief-sent")
    c(drawn(app.picture("assistant-brief-sent")), "应用：简报页的「已发到微信」画出来了（assistant-brief-sent.png）")

    # iLink says the token is no longer good: the tab says the connection lapsed.
    ilink.then(updates=[{"ret": -14, "errcode": -14, "errmsg": "session timeout"}])
    st = same("连接失效", lambda w: (w["state"], w["title"], w["line"], w["note"], w.get("button")), want=lambda p: p[0] == "lapsed")
    w = st["assistant"]["weixin"]
    c(w["title"] == "连接失效" and "一小时后" in w["note"] and w["button"] == "重新连接" and w["disconnect"] == "断开",
      "iLink 说令牌失效后，页签写着连接失效、一小时后再试，可以重新连接或断开")
    c(w["confirm"] == ctx.api("GET", "/api/assistant?lang=zh")["weixin"]["confirm"] and w["confirm"]["ok"] == "断开",
      "断开前确认框的文字来自服务端")
    app.do("assistant-page weixin", "shot assistant-weixin-lapsed")
    c(drawn(app.picture("assistant-weixin-lapsed")), "应用：连接失效的页签画出来了（assistant-weixin-lapsed.png）")

    st = app.do("assistant-weixin disconnect")
    st = same("断开了", lambda w: w["state"], "assistant-page weixin", want=lambda p: p == "off")
    c(st["assistant"]["weixin"]["state"] == "off" and not os.path.exists(secret), "断开后回到没连，凭据文件删掉了")
    wait(lambda: "notifystop" in ilink.notices, "通知 iLink 停止", 30)
    c(True, "断开时通知了 iLink")
    c(len(ctx.api("GET", "/api/assistant?lang=zh")["messages"]) == 2, "对话里的消息留着")
