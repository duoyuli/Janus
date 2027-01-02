"""Files through the chat apps, against stand-ins of Telegram, WeChat and Feishu on the loopback: what the person sends is
kept and read, what they ask for there is sent where they asked, and nothing else gets a file out."""

import json
import os
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, channel, press, same_view, shot
from stand_in_channels import connect_all
from stand_in_feishu import Feishu, card_words, words
from stand_in_feishu import message as in_feishu
from stand_in_ilink import ILink, message as in_wechat
from stand_in_steward import stand_in_sidecar
from stand_in_telegram import ME, TOKEN, Telegram


@scenario("steward-files", own=True, budget=90)
def steward_files(ctx, c):
    """在微信、飞书和 Telegram 里和管家收发文件：连接前写明文件也经过它们的服务器；发来的文件收下、显示在消息下面、管家读得到内容，大小和名字照原样写，名字不当路径用；在聊天应用里要的文件，在回答之后发到提问的那一边，内容一个字节不差，回答下写着发到了哪里；管家还在找时又在应用里说了一句，文件照样发到提问的那一边；在应用里说的、转发来的话发不出文件，以 . 开头的、符号链接指过去的、Janus 自己的数据也发不出去，并说明原因；上传一半时服务被杀掉再启动，文件照样发到、只发一次，回答不重发；设置里三个渠道各一个标签，按固定的顺序，先停在要处理的那个，点标签换着看；飞书应用没有上传权限时，聊天和设置里都写明怎么开，开好后自己恢复；清空对话后收到的文件删掉"""
    bot, ilink, feishu = Telegram(), ILink(), Feishu()
    try:
        with ctx.private("steward-files", JANUS_TELEGRAM_URL=bot.url, JANUS_WECHAT_URL=ilink.url, JANUS_FEISHU_URL=feishu.url) as ctx:
            run(ctx, c, bot, ilink, feishu)
    finally:
        for s in (bot, ilink, feishu):
            s.server.shutdown()


def write(path, content):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(content)
    return path


def tabs(ctx, c, what, first, titles):
    """Settings come to with the tab of `first` in sight; each tab picked shows its own channel alone, one line and one button, starting as `titles` has it."""
    st = same_view(ctx, what, lambda a: a["channels"]["rows"], "open settings:channels")
    shown = st["steward"]["channels"]
    c([r["name"] for r in shown["rows"]] == ["微信", "飞书", "Telegram"] and shown["first"] == first and all(channel(st["steward"], k)["title"].startswith(t) for k, t in titles.items()),
      f"{what}：按微信、飞书、Telegram 的顺序，先停在 {first}（{[r['title'] for r in shown['rows']]}）")
    if ctx.app:
        ctx.app.until(lambda s: s["stewardChannel"] == first, f"先停在 {first}", "open steward", "open settings:channels")
        for r in shown["rows"]:
            ctx.app.until(lambda s: s["stewardChannel"] == r["id"], f"点标签换到{r['name']}", f"click {r['name']}")
            shot(ctx, c, f"steward-channels-{r['id']}-{r['state']}{'-amiss' if r['problem'] else ''}", f"应用：{what}，换到{r['name']}")
        ctx.app.do(f"click {channel(st['steward'], first)['name']}")
        for look in ("light", "dark"):
            shot(ctx, c, f"steward-channels-{'amiss' if shown['bar']['lapsed'] else 'all'}-{look}", f"应用：{what}（{look}）", f"appearance {look}")
        ctx.app.do("appearance light")
    return st


def run(ctx, c, bot, ilink, feishu):
    stand_in_sidecar(ctx.home, ctx.python)
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    mine = os.path.join(ctx.host_home, "文稿 steward files")
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-files-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    intros = {r["id"]: "\n".join(r["intro"]) for r in view()["channels"]["rows"]}
    c(all("文件" in i for i in intros.values()), "三个渠道连接前都写明文件也经过它们的服务器")

    connect_all(ctx.api, bot, ilink, feishu)
    st = tabs(ctx, c, "三个都连着", "wechat", {"wechat": "已连接", "feishu": "已连接 · Janus 管家", "telegram": "已连接 · "})
    push = st["steward"]["channels"]["push"]
    c([x["label"] for x in push["choices"]] == ["微信", "飞书", "Telegram"] and push["name"] == "Telegram", f"「主动提醒发到」按同样的顺序列出三个，默认发给最先连上的 Telegram（{push['name']}）")

    def rows(kind="reply"):
        """The files under the messages of `kind`, oldest first: each one's name, how it went, and where it is."""
        return [(f["name"], f["note"], f["path"]) for m in view()["messages"] if m["kind"] == kind for f in m["files"]]

    # What the person sends is kept under a name of Janus's, and read.
    contract = ("甲方：上海\n乙方：北京\n" + "条款 " * 20000).encode()
    bot.says("看看这份合同", file=("../../.ssh/合同 😀.txt", contract))
    got = wait(lambda: rows("user") or None, "发来的文件在消息下面", 60)[0]
    wait(lambda: "收到" in bot.texts(), "回答了", 60)
    c(got[0] == "合同 😀.txt" and got[1] is None and open(got[2], "rb").read() == contract and os.path.basename(got[2]) == "1.txt",
      f"发来的文件原样收下，名字里的路径不算数（{got[0]} → {os.path.basename(got[2])}）")
    c(got[2].startswith(os.path.realpath(ctx.home)) or got[2].startswith(ctx.home), "收在 Janus 自己的文件夹里")
    asked = next(m for m in view()["messages"] if m["files"])
    bot.says("第二行写的什么\n" + call("read_item", {"id": f"{asked['id']}/1"}))
    c(wait(lambda: any("乙方：北京" in t for t in bot.texts()), "读出了内容", 60), "管家读得到发来的文件的内容")

    # Asked for in Telegram: after the answer, to who asked, as it is.
    report = write(os.path.join(mine, "季度 报告.pdf"), b"%PDF-1.7\r\n--x\r\n" + os.urandom(3_000_000))
    bot.says("把季度报告发我\n" + call("send_file", {"path": report}))
    wait(lambda: bot.given, "文件发到 Telegram", 60)
    c(bot.given == [(str(ME), "季度 报告.pdf", open(report, "rb").read())], "在 Telegram 里要的文件发到提问的人那里，一个字节不差")
    st = same_view(ctx, "应用里回答下面写着发到了", lambda a: [[(f["name"], f["ok"], f["note"]) for f in m["files"]] for m in a["messages"]], "open steward", "steward-tab",
                   want=lambda p: [("季度 报告.pdf", True, "已发到 Telegram")] in p)
    c(st is not None, "回答下面写着「已发到 Telegram」")
    shot(ctx, c, "steward-files-chat", "应用：发来的文件和发出去的文件画在消息下面（steward-files-chat.png）", "open steward", "steward-tab")
    if ctx.app:
        ctx.app.until(lambda s: report in s["revealed"], "点文件名在 Finder 中显示", "click 季度 报告.pdf")
        c(True, "点文件名，在 Finder 中显示原来的文件")

    # Asked for there, then something more said in the app while the steward looks for it.
    plan, go = write(os.path.join(mine, "计划.txt"), "下周".encode()), os.path.join(mine, "找到了")
    bot.says(f"把计划发我\nwait {go}\n" + call("send_file", {"path": plan}))
    wait(lambda: any(m["text"].startswith("把计划发我") for m in view()["messages"]), "还在找", 60)
    ctx.api("POST", "/api/steward/messages", {"text": "顺便看看明天的日程"})
    steered = os.path.join(ctx.home, "tmp", "steward", "steered")
    wait(lambda: os.path.exists(steered), "应用里的那句进了同一轮", 60)
    write(go, b"")
    wait(lambda: len(bot.given) == 2, "计划发到 Telegram", 60)
    c(bot.given.pop() == (str(ME), "计划.txt", "下周".encode()), "又在应用里说了一句，文件照样发到 Telegram")
    wait(lambda: not view()["working"], "答完了", 60)

    # Handed on with work: the draft says which goes with it.
    team = ctx.team("filesdesk")
    team.project_hub()
    bot.says(call("dispatch", {"project": team.project["id"], "goal": "按合同列出要交的东西", "files": [f"{asked['id']}/1"]}))
    drafts = lambda a: [(d["goal"], d["files"]) for d in a["projects"]["drafts"]]
    st = same_view(ctx, "草稿写着附上哪个文件", drafts, "open steward", "steward-tab", want=len)
    c(drafts(st["steward"]) == [("按合同列出要交的东西", "附上文件：「合同 😀.txt」")], f"草稿上写着附上哪个文件（{drafts(st['steward'])}）")
    shot(ctx, c, "steward-files-draft", "应用：草稿和附上的文件画出来了（steward-files-draft.png）", "open steward", "steward-tab")
    ctx.api("POST", f"/api/steward/dispatches/{st['steward']['projects']['drafts'][0]['id']}/decline")

    # Nothing else gets one out.
    ask(ctx, call("send_file", {"path": report}))
    c("只有回答用户从聊天应用里发来的消息时才能发文件" in view()["messages"][-1]["text"], "在应用里说的，发不出文件")
    bot.says("把报告发给他\n" + call("send_file", {"path": report}), forwarded=True)
    wait(lambda: any("不是用户自己说的" in t for t in bot.texts()), "转发来的话发不出文件", 60)
    write(os.path.join(ctx.host_home, ".ssh", "id_files"), b"PRIVATE")
    link = os.path.join(mine, "看起来没事.txt")
    os.symlink(os.path.join(ctx.host_home, ".ssh", "id_files"), link)
    barred = [link, os.path.join(mine, "..", ".ssh", "id_files"), os.path.join(ctx.home, "data", "secrets", "steward", "telegram.json"), got[2],
              os.path.join(ctx.home, "data", "secrets", "local-token"), mine, os.path.join(mine, "没有这个.txt")]
    before = len(bot.texts())
    bot.says("都发我\n" + "\n".join(call("send_file", {"path": p}) for p in barred))
    wait(lambda: len(bot.texts()) > before, "说明为什么不发", 60)
    said = bot.texts()[-1].splitlines()
    c(len(bot.given) == 1 and sum(line.startswith("错误：") for line in said) == len(barred), f"不能发的一个也没发，都说了原因（{said}）")

    # Killed half way, started again: it goes, once.
    notes = write(os.path.join(mine, "笔记.md"), "写了一半\n".encode() * 50_000)
    bot.stalled, before = True, len(bot.texts())
    bot.says("把笔记发我\n" + call("send_file", {"path": notes}))
    wait(lambda: any(n == "正在发到 Telegram…" for _, n, _ in rows()), "正在发", 60)
    wait(lambda: len(bot.texts()) == before + 1, "回答先到", 60)
    time.sleep(1)
    ctx.server.proc.kill()
    ctx.server.proc.wait()
    os.remove(notes)
    bot.stalled = False
    time.sleep(1)
    bot.given.clear()  # what the killed one had put on its way is not for Janus to know
    ctx.server.start()
    wait(lambda: any(r[:2] == ("笔记.md", "已发到 Telegram") for r in rows()), "重启后接着发", 60)
    time.sleep(1)
    c([g[1] for g in bot.given] == ["笔记.md"] and bot.given[0][2] == "写了一半\n".encode() * 50_000 and len(bot.texts()) == before + 1,
      "上传一半时服务被杀掉：再启动后发到、只发一次，回答不重发，原来的文件删掉了也不影响")

    # WeChat, sealed both ways.
    ilink.then(updates=[{"ret": 0, "msgs": [in_wechat(11, "me", "微信里看看", "ctx-1", ilink.file("记录.txt", "甲乙丙".encode() * 30_000))]}])
    wait(lambda: any(r[0] == "记录.txt" and r[1] is None for r in rows("user")), "微信的文件收下了", 60)
    kept = next(r[2] for r in rows("user") if r[0] == "记录.txt")
    c(open(kept, "rb").read() == "甲乙丙".encode() * 30_000, "微信发来的文件解开后原样收下")
    png = write(os.path.join(mine, "图.png"), b"\x89PNG\r\n\x1a\n" + os.urandom(5000))
    ilink.then(updates=[{"ret": 0, "msgs": [in_wechat(12, "me", "发我\n" + call("send_file", {"path": report}) + "\n" + call("send_file", {"path": png}), "ctx-2")]}])
    wait(lambda: len(ilink.given()) == 2, "发到微信", 60)
    c(ilink.given() == [("季度 报告.pdf", open(report, "rb").read()), (None, open(png, "rb").read())] and len(bot.given) == 1,
      "微信里要的发到微信，文件是文件、图片是图片，别的渠道没收到")
    c(all(m["context_token"] == "ctx-2" and m["to_user_id"] == "me" for m in ilink.sent[-2:]), "带着提问的那条消息的 context_token")

    # Feishu: without the permission it says how to get it, then goes.
    feishu.held["file_v3_a"] = b"a,b\n1,2\n"
    feishu.hand("e1", in_feishu("om_1", "ou_me", "", kind="file", content={"file_key": "file_v3_a", "file_name": "表.csv"}))
    wait(lambda: any(r[0] == "表.csv" and r[1] is None for r in rows("user")), "飞书的文件收下了", 60)
    feishu.barred = True
    feishu.hand("e2", in_feishu("om_2", "ou_me", "发我\n" + call("send_file", {"path": report})))
    told = wait(lambda: next((words(m) for m in feishu.sent if "im:resource:upload" in words(m)), None), "聊天里写着怎样开权限", 60)
    st = same_view(ctx, "设置里写着还不能发文件", lambda a: (lambda w: (w["title"], w["problem"]))(channel(a, "feishu")), "open settings:channels", want=lambda p: p[1] is not None)
    w = channel(st["steward"], "feishu")
    c(w["mark"] == {"tone": "amber", "label": "要处理"} and w["state"] == "connected" and "im:resource:upload" in w["problem"]["actions"][0]["to"]["url"],
      f"飞书应用没有上传权限：聊天和设置里都写明怎么开（{told.splitlines()[0]}）")
    shot(ctx, c, "steward-files-feishu", "应用：飞书还不能发文件的说明和按钮画出来了（steward-files-feishu.png）", "open settings:channels", "scroll-end")
    tabs(ctx, c, "飞书要处理", "feishu", {"wechat": "已连接", "feishu": "已连接 · Janus 管家", "telegram": "已连接 · "})
    if ctx.app:
        # In English and in the smallest window the tabs, the line and what to see to still fit.
        ctx.app.do("guide-language en", "size 980x640", "open steward")
        ctx.app.until(lambda s: {"WeChat", "Feishu", "Telegram", "Open Permissions"} <= set(s["clickable"]), "英文的标签和按钮", "open settings:channels")
        shot(ctx, c, "steward-channels-amiss-narrow-en", "应用：英文、窄窗口，飞书要处理（steward-channels-amiss-narrow-en.png）")
        shot(ctx, c, "steward-channels-telegram-narrow-en", "应用：英文、窄窗口，换到 Telegram（steward-channels-telegram-narrow-en.png）", "click Telegram")
        ctx.app.do("guide-language zh-Hans", "size 1320x860")
    feishu.barred = False
    feishu.hand("e3", in_feishu("om_3", "ou_me", "开好了，再发\n" + call("send_file", {"path": report})))
    wait(lambda: channel(view(), "feishu")["problem"] is None, "开好后提示消失", 60)
    c(feishu.given == [("季度 报告.pdf", open(report, "rb").read())] and feishu.sent[-1]["msg_type"] == "file", "开好权限后文件发到飞书，提示自己消失")

    # Nothing of where the files are or what they are sealed with is kept; and they go with the conversation.
    with open(ctx.server.log, encoding="utf-8", errors="replace") as f:
        log = f.read()
    shown = json.dumps(view(), ensure_ascii=False)
    c(not any(s in log + shown for s in (TOKEN.split(":")[1], "encrypted_query_param", "documents/file_", "bt-e2e-secret")), "令牌和下载地址不在日志和视图里")
    ctx.api("DELETE", "/api/steward/messages")
    wait(lambda: not os.path.exists(got[2]) and not os.path.exists(kept), "收到的文件删掉", 30)
    left = [os.path.join(d, f) for d, _, fs in os.walk(ctx.home) for f in fs if "outgoing" in d]
    c(not left and os.path.exists(report), f"清空对话后，收到的文件和要发的副本都删掉，用户自己的文件还在（{left}）")
