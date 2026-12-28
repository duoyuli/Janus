"""The steward's page and Settings › 管家, with a scripted steward (`backend/testdata/fake_pi.py`) in place of a real model."""

import json
import os
import sys

from app import drawn
from scenarios import scenario
from stand_in_steward import stand_in_sidecar

HINT = "问它知道的事，或说一件要做的事"
KEY = "sk-e2e-windows-0123456789"
# A 1×1 PNG: what a pasted screenshot looks like to Janus.
PNG = bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cf00000301010018dd8db40000000049454e44ae426082")


def call(tool, args):
    """A line of a message the scripted steward answers by calling `tool`."""
    return f"call {tool} {json.dumps(args, ensure_ascii=False)}"


def said(state):
    return [m["text"] for m in state["steward"]["messages"]]


def rows(view):
    return [r for d in view["activity"] for r in d["rows"]]


def under(state, label):
    """What the last reply says it did, of the kind `label`."""
    return next(k for k in state["steward"]["messages"][-1]["kept"] if k["label"] == label)


class Steward:
    """The service's side of it."""

    def __init__(self, ctx):
        self.ctx = ctx

    def view(self):
        return self.ctx.api("GET", "/api/steward?lang=zh")

    def pages(self):
        """Everything written in the wiki."""
        text = ""
        for at, _, files in os.walk(os.path.join(self.ctx.home, "data", "steward", "wiki")):
            for name in (n for n in files if n.endswith(".md")):
                with open(os.path.join(at, name), encoding="utf-8") as f:
                    text += f.read()
        return text

    def started(self):
        """What the scripted steward was last started with."""
        with open(os.path.join(self.ctx.home, "tmp", "steward", "start.json"), encoding="utf-8") as f:
            return json.load(f)


def begin(ctx):
    """The service with a scripted steward that writes no brief by itself."""
    stand_in_sidecar(ctx.home, sys.executable)
    ctx.serve()
    ctx.api("PUT", "/api/steward/settings", {"briefAt": ""})
    return Steward(ctx)


def set_up(ctx):
    ctx.api("PUT", "/api/steward/settings", {"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": KEY})
    ctx.api("POST", "/api/steward/consent", {"agree": True})


def tell(app, *lines):
    """Say `lines` in the box, and send them with the button."""
    app.do(f"fill {HINT} " + "\\n".join(lines), "click 发送")


def answered(app, n, what):
    return app.until(lambda s: len(s["steward"]["messages"]) >= n and s["steward"]["messages"][-1]["kind"] == "reply" and not s["stewardWorking"], what)


def everything_written(ctx):
    """All the app and the service wrote where a person or a report would find it: the logs, and what the driver said."""
    for folder in [ctx.logs, os.path.join(ctx.home, "logs")] + [a.dir for a in ctx.apps]:
        for at, _, files in os.walk(folder):
            for name in files:
                with open(os.path.join(at, name), "rb") as f:
                    yield name, f.read()


@scenario("steward")
def steward(ctx, c):
    """管家：没设置时一步步填模型、同意读取，密钥不出现在状态和日志里；设好后聊天、发图片，看到它做了什么，在回答下面和「记录」里撤销；没回上时写的还在；清空对话，撤回同意，全部删除"""
    server = begin(ctx)
    app = ctx.open()
    app.ready()

    # Setting it up, as the page leads.
    st = app.until(lambda s: s["steward"] and "让管家替你留意" in s["texts"], "管家页说它要什么", "open steward")
    c(st["steward"]["setup"]["step"] == "model" and "去填" in st["clickable"] and "同意，开始" not in st["clickable"] and "发送" not in st["clickable"], "没有模型时不能同意，也不能聊")
    acts = st["steward"]["setup"]["actsNote"]
    c(acts in st["texts"], f"同意之前写明它会替你做什么（{acts}）")
    app.do("appearance light", "shot steward-start")
    c(drawn(app.picture("steward-start")), "起始页（steward-start.png）")
    app.do("click 去填")
    st = app.until(lambda s: s["settingsTab"] == "steward" and "接口类型" in s["texts"], "「去填」打开「设置 › 管家」")
    c("保存" not in st["clickable"] and "试连" not in st["clickable"], "什么都没填时不能保存，也不能试连")
    st = app.do("fill 地址 http://127.0.0.1:9/v1", "fill 模型名 stand-in")
    c("保存" not in st["clickable"] and "改过，还没保存。" in st["texts"], "没填密钥时不能保存")
    st = app.do(f"fill 密钥 {KEY}", "shot steward-model")
    c("保存" in st["clickable"] and "密钥" not in [f["name"] for f in st["fields"]] and KEY not in json.dumps(st), "密钥在系统的密码框里，不进驱动的状态")
    app.do("click 保存")
    st = app.until(lambda s: s["steward"]["setup"]["keySet"], "存下了模型和密钥")
    c(server.view()["setup"]["model"] == "stand-in" and "保存" not in st["clickable"] and "试连" not in st["clickable"], "服务端存下了；还没同意，所以不能试连")
    app.do("back")
    st = app.until(lambda s: "同意，开始" in s["clickable"], "回到管家页，到了同意这一步")
    c(any("127.0.0.1:9" in t for t in st["texts"]), "写明读到的会发给哪个接口")
    app.do("shot steward-consent")
    c(drawn(app.picture("steward-consent")), "同意这一步（steward-consent.png）")
    app.do("click 同意，开始")
    st = app.until(lambda s: s["steward"]["setup"]["consented"] and "记录" in s["clickable"], "同意之后就是对话")
    c(server.view()["setup"]["consented"] and "这周我答应过谁什么？" in st["clickable"] and "发送" not in st["clickable"], "空的对话给出可以问的例子，没写字时不能发送")

    # Talking.
    st = app.do("click 有什么在等我处理？")
    c(st["stewardDraft"] == "有什么在等我处理？" and not st["steward"]["messages"], "点例子只放进输入框，不直接发出去")
    app.do("steward-draft ", "type 你好", "press return")
    st = answered(app, 2, "管家回了")
    c(said(st) == ["你好", "收到"] and st["stewardDraft"] == "" and "收到" in st["texts"], "用键盘写下、Enter 发出，看到回答")
    follow, page = "周五前把报表发给王总", "周四要给客户演示网站首页"
    tell(app, call("add_follow_up", {"text": follow, "due": "2099-01-01"}), call("edit_page", {"page": "我", "kind": "me", "summary": "在做网站改版", "add": [{"section": "身份与工作", "text": page}]}))
    st = answered(app, 4, "它记了跟进，改了 Wiki")
    c(page in server.pages(), "它真的写进了 Wiki")
    kept = st["steward"]["messages"][-1]["kept"]
    c(kept == server.view()["messages"][-1]["kept"] and all(f"{k['label']} · {k['text']}" in st["texts"] for k in kept) and len(kept) == 2, f"回答下面列出它做了什么，和服务端一致（{[(k['label'], k['text']) for k in kept]}）")
    app.do("shot steward-kept")
    c(drawn(app.picture("steward-kept")), "带着标记的回答（steward-kept.png）")

    # Undoing, under the reply.
    k = under(st, "跟进")
    app.do(f"click {k['undo']['do']}：{k['label']} · {k['text']}")
    st = app.until(lambda s: under(s, "跟进")["undone"], "撤销了跟进")
    c(not any(f["text"] == follow for f in server.view()["followUps"]["open"]) and k["undo"]["done"] in st["texts"], "服务端的这条跟进没有了，标记上写着已撤销")
    c(f"{k['undo']['do']}：{k['label']} · {k['text']}" not in st["clickable"], "撤销过的不能再撤销")

    # And in what it did.
    app.do("click 记录")
    st = app.until(lambda s: s["stewardTab"] == "activity" and "管家做的每件事都记在这里，能撤销的在这里撤销。" in s["texts"], "打开「记录」")
    c(not st["stewardPage"]["over"] and HINT in [f["name"] for f in st["fields"]], "「记录」在对话旁边，不盖住它")
    c(all(r["line"] in st["texts"] for r in rows(st["steward"])[:4]), f"列出它做的每件事（{[r['line'] for r in rows(st['steward'])[:4]]}）")
    app.do("shot steward-log")
    c(drawn(app.picture("steward-log")), "对话旁边的「记录」（steward-log.png）")
    wrote = next(r for r in rows(st["steward"]) if r["action"] == "undo" and not r["undone"])
    app.do(f"click {wrote['undo']['do']}：{wrote['line']}")
    app.until(lambda s: next(r for r in rows(s["steward"]) if r["id"] == wrote["id"])["undone"], "在「记录」里撤销")
    c(page not in server.pages(), "Wiki 里写下的那句没有了")

    # A command, which cannot be undone.
    tell(app, call("shell", {"command": "echo janus-shell-probe"}))
    st = answered(app, 6, "它运行了命令")
    ran = under(st, "Shell")
    c("janus-shell-probe" in said(st)[-1] and "退出码 0" in said(st)[-1] and not ran["canUndo"] and f"{ran['label']} · {ran['text']}" in st["texts"], f"运行的命令在回答下面写着，不能撤销（{ran['text']}）")

    # While it works, and what is said meanwhile.
    hold = os.path.join(ctx.path("held"), "go on")
    tell(app, f"wait {hold}")
    st = app.until(lambda s: s["stewardWorking"], "它在做事")
    c(any(st["steward"]["working"] in t for t in st["texts"]) and "清空对话" not in st["clickable"], f"对话里写着它在做什么、多久了；做完才能清空（{st['stewardWorking']}）")
    app.do("shot steward-working", f"fill {HINT} 顺便说一句")
    st = app.do()
    c("发送" in st["clickable"], "它做事时还能接着说")
    app.do("steward-draft ")
    with open(hold, "w", encoding="utf-8"):
        pass
    answered(app, 8, "做完了")

    # A picture goes along.
    picture = os.path.join(ctx.path("pictures"), "截图.png")
    with open(picture, "wb") as f:
        f.write(PNG)
    app.do(f"paste {picture}")
    st = app.until(lambda s: len(s["stewardImages"]) == 1, "粘贴了一张图片")
    app.do("click 发送")
    st = answered(app, 10, "它看到了图片")
    c(len(server.started()["images"]) == 1 and len(st["steward"]["messages"][-2]["images"]) == 1 and "第 1 张图片" in st["clickable"] and not st["stewardImages"], "图片随消息发给了管家，留在对话里")
    c(st["stewardPage"]["scrolls"] > 0 and st["stewardPage"]["below"] < 24, f"对话长过一屏，停在最新的一条（{st['stewardPage']}）")
    app.do("shot steward-talk", "appearance dark", "shot steward-talk-dark", "appearance light")
    c(drawn(app.picture("steward-talk")) and drawn(app.picture("steward-talk-dark")), "一段对话，浅色和深色（steward-talk.png、steward-talk-dark.png）")

    # Not answered.
    tell(app, "fail 模型那边断开了")
    st = app.until(lambda s: s["stewardDraft"] == "fail 模型那边断开了" and not s["stewardWorking"], "没回上，写的回到输入框")
    c(st["problems"] or st["steward"]["failure"], f"说明没回上的原因（{[p['title'] for p in st['problems']]}）")
    app.do("shot steward-failed")
    c(drawn(app.picture("steward-failed")), "没回上（steward-failed.png）")

    # Clearing asks first.
    st = app.do("answer no", "click 清空对话")
    c(st["asked"]["title"] == "清空和管家的对话？" and st["steward"]["messages"], "清空之前先问，不同意就不清")
    app.do("answer yes", "click 清空对话")
    st = app.until(lambda s: not s["steward"]["messages"], "清空了对话")
    c(not server.view()["messages"] and rows(st["steward"]) and st["stewardDraft"] == "fail 模型那边断开了", "服务端的对话空了，操作记录还在，没发出去的也还在")

    # Taken back, then deleted.
    app.do("open settings:steward")
    st = app.until(lambda s: "撤回" in s["clickable"] and "试连" in s["clickable"], "设置里能试连，也能撤回")
    c(st["steward"]["setup"]["actsNote"] in "\n".join(st["texts"]), "撤回旁边写明它会替你做什么")
    app.do("shot steward-settings", "click 撤回")
    st = app.until(lambda s: not s["steward"]["setup"]["consented"] and "同意" in s["clickable"], "撤回了同意")
    c(st["asked"]["title"] == "撤回同意？" and server.view()["setup"]["step"] == "consent", "撤回之前先问；服务端停在同意这一步")
    app.do("back")
    st = app.until(lambda s: "同意，开始" in s["clickable"], "管家页回到起始页")
    app.do("open settings:steward", "click 全部删除…")
    st = app.until(lambda s: not s["steward"]["setup"]["keySet"], "全部删除")
    c(server.view()["setup"]["step"] == "model" and not rows(server.view()), "服务端的模型、密钥和记录都没有了")

    leaks = [name for name, text in everything_written(ctx) if KEY.encode() in text]
    c(not leaks, f"密钥没有出现在应用和服务的日志、驱动写的状态里（{leaks}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-settings")
def steward_settings(ctx, c):
    """设置里的管家和窄窗口：名字用在侧栏和页面上，「这些都是我」、开关和归纳间隔各自保存，试连说明结果；窄窗口里「记录」盖在对话上，Esc 逐级退回；英文"""
    server = begin(ctx)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    app.do("open settings:steward", "click 管家")
    app.until(lambda s: "这些都是我" in s["texts"], "「设置 › 管家」读出来了")

    for _ in range(12):
        if app.do("key tab")["focused"] == "名字":
            break
    app.do("letters 小管", "key enter")
    app.until(lambda s: s["steward"]["setup"]["name"] == "小管", "存下了名字")
    st = app.do("back", "open steward")
    c("小管" in st["clickable"] and server.view()["name"] == "小管", "侧栏和管家页都叫它「小管」")

    app.do("open settings:steward")
    app.until(lambda s: "添加" in s["clickable"], "回到设置")
    app.do("fill 加一个邮箱或名字 小周", "click 添加")
    st = app.until(lambda s: "去掉 小周" in s["clickable"], "加了一个称呼")
    c([m["text"] for m in server.view()["setup"]["privacy"]["me"]] == ["小周"], "服务端存下了")
    app.do("click 去掉 小周")
    app.until(lambda s: not s["steward"]["setup"]["privacy"]["me"], "去掉了")
    about = st["steward"]["setup"]["aboutYou"]
    app.do(f"click {about['label']}")
    app.until(lambda s: s["steward"]["setup"]["aboutYou"]["on"] is not about["on"], "拨动开关就存下了")
    c(server.view()["setup"]["aboutYou"]["on"] is not about["on"], f"「{about['label']}」改了，服务端一致")
    setup = st["steward"]["setup"]
    other = next(o for o in setup["organizeChoices"] if o["minutes"] != setup["organizeMinutes"])
    app.do("click 多久归纳一次", f"click {other['label']}")
    app.until(lambda s: s["steward"]["setup"]["organizeMinutes"] == other["minutes"], "选了就存下了")
    c(server.view()["setup"]["organizeMinutes"] == other["minutes"], f"归纳间隔改成「{other['label']}」，服务端一致")
    app.do("click 试连")
    st = app.until(lambda s: s["stewardTest"], "试连有了结果", timeout=120)
    c(st["stewardTest"]["text"] in st["texts"], f"试连的结果写在按钮旁边（{st['stewardTest']['text']}）")
    app.do("appearance light", "shot steward-tried")
    c(drawn(app.picture("steward-tried")), "试连的结果（steward-tried.png）")

    app.do("back", "size 1024x768", "open steward")
    app.until(lambda s: "记录" in s["clickable"] and "发送" not in s["clickable"], "管家页")
    tell(app, call("add_follow_up", {"text": "周五前把报表发给王总", "due": "2099-01-01"}))
    answered(app, 2, "它记了跟进")
    app.do("click 记录")
    st = app.until(lambda s: s["stewardTab"] == "activity", "打开「记录」")
    c(st["stewardPage"]["over"], "窄窗口里「记录」盖在对话上")
    st = app.do("shot steward-narrow", "click 铺满页面，收起对话", "shot steward-full")
    c(st["stewardPanelFull"] and HINT not in [f["name"] for f in st["fields"]], "铺满页面时对话收起来，键盘到不了它")
    c(drawn(app.picture("steward-narrow")) and drawn(app.picture("steward-full")), "窄窗口的「记录」和铺满（steward-narrow.png、steward-full.png）")
    st = app.do("key escape")
    c(st["stewardTab"] == "activity" and not st["stewardPanelFull"] and HINT in [f["name"] for f in st["fields"]], "Esc 先从铺满回到对话上面")
    st = app.do("key escape")
    c(st["stewardTab"] is None and st["screen"] == "steward", "再按 Esc 关上「记录」，还在管家页")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
    app.quit()

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    app.do("size 1024x768", "open steward")
    st = app.until(lambda s: "Open today, follow-ups, briefs and the wiki" in s["clickable"], "英文的管家页")
    c(st["stewardTab"] is None, "窄窗口里第一次打开管家页，右边一栏先不盖住对话")
    app.do("click Open today, follow-ups, briefs and the wiki", "shot steward-english", "open settings:steward")
    app.until(lambda s: "Activity" not in s["clickable"] and "Test" in s["clickable"], "英文的设置")
    app.do("shot steward-settings-english")
    c(drawn(app.picture("steward-english")) and drawn(app.picture("steward-settings-english")), "英文，1024×768（steward-english.png、steward-settings-english.png）")


@scenario("steward-handoffs")
def steward_handoffs(ctx, c):
    """管家转交、今天、跟进：起草的目标列在对话末尾和「今天」，改目标、改在哪里做、改谁来做后派出，对话以改过的目标开头；不用了的不开对话；跟进能做完、重新打开、不算跟进，也能交给人；「今天」列出交出去的，点开就是那个对话"""
    server = begin(ctx)
    ctx.hire()
    ctx.checked()
    ctx.project("ledger", "账本")
    set_up(ctx)
    app = ctx.open()
    app.ready()
    chats = lambda: [r for r in ctx.api("GET", "/api/records?limit=500")["records"] if r["kind"] == "chat" and r.get("origin") == "steward"]
    opening = lambda chat: next(e for e in ctx.api("GET", f"/api/solos/{chat}")["events"] if e["type"] == "user.message")
    drafts = lambda s: s["steward"]["projects"]["drafts"]
    said = lambda s, text: any(text in t for t in s["texts"])
    st = app.until(lambda s: s["stewardTab"] == "today" and said(s, "最近没有。对它说一件要做的事"), "管家页打开时，右边是「今天」", "open steward")
    c("发送" not in st["clickable"] and HINT in [f["name"] for f in st["fields"]] and st["steward"]["followUps"]["line"] in st["texts"], "什么都没有时，「今天」说没有要跟进的、没有交出去的")

    # A goal it drafted, changed on its card, then sent.
    goal = "调研 Safari 白屏的成因"
    tell(app, "调研一下 Safari 白屏", call("dispatch", {"goal": goal, "who": ctx.employee}))
    st = app.until(lambda s: drafts(s) and "等你确认" in s["texts"] and "改目标" in s["clickable"], "对话末尾和「今天」列出草稿")
    d = drafts(st)[0]
    c(d["title"] in st["texts"] and said(st, f"草稿 #{d['code']}") and said(st, "调研一下 Safari 白屏") and not chats(), "草稿写着目标和你的原话，还没有开始")
    c({"在哪里：临时对话", "谁来做：小周", f"看看：{d['title']}", f"派出：{d['title']}"} <= set(st["clickable"]), "能改在哪里、谁来做")
    app.do("appearance light", "shot steward-draft", "appearance dark", "shot steward-draft-dark", "appearance light")
    c(drawn(app.picture("steward-draft")) and drawn(app.picture("steward-draft-dark")), "对话里的草稿和「今天」，浅色和深色（steward-draft.png、steward-draft-dark.png）")
    app.do("click 改目标", "fill 要做的事 ")
    st = app.until(lambda s: "派出" not in s["clickable"], "目标空着时不能派出")
    changed = "只查 Safari 26 的白屏"
    app.do(f"fill 要做的事 {changed}", "click 改好了")
    st = app.until(lambda s: changed in s["texts"] and "派出" in s["clickable"], "改好的目标写在卡片上")
    app.do("click 在哪里：临时对话")
    app.until(lambda s: "账本" in s["clickable"], "列出能放的地方")
    app.do("click 账本")
    st = app.until(lambda s: "在哪里：账本" in s["clickable"], "改成在账本里做")
    c(said(st, "账本，小周") and drafts(st)[0]["project"] == "", "「今天」跟着写新的地方，服务端的草稿没动")
    app.do("click 派出")
    st = app.until(lambda s: not drafts(s) and s["steward"]["projects"]["dispatched"], "派出了")
    chat = chats()[0]["id"]
    words = opening(chat)
    text = words["data"].get("text", words["text"])
    c(text.startswith(changed) and "调研一下 Safari 白屏" in text and chats()[0].get("project") == "ledger", "对话在账本里，以改过的目标开头，带着你的原话")
    listed = st["steward"]["projects"]["dispatched"][0]
    c(listed["solo"] == chat and listed["title"] in st["clickable"] and "等你确认" not in st["texts"], f"「今天」列出交出去的（{listed['title']}）")
    app.do("shot steward-today", f"click {listed['title']}")
    c(drawn(app.picture("steward-today")), "「今天」（steward-today.png）")
    app.until(lambda s: s["screen"] == f"solo:{chat}", "点开就是那个对话")
    app.do("back")

    # One not wanted, looked for from 今天 while the panel covers the conversation.
    tell(app, call("dispatch", {"goal": "整理旧账", "project": "账本"}))
    st = app.until(lambda s: drafts(s) and not s["stewardWorking"], "又起草了一份")
    app.do("size 1024x768", "steward-tab today")
    st = app.until(lambda s: s["stewardPage"]["over"] and "看看：整理旧账" in s["clickable"], "窄窗口里「今天」盖在对话上")
    app.do("click 看看：整理旧账")
    st = app.until(lambda s: s["stewardTab"] is None, "点「看看」，右边一栏让开")
    app.do("shot steward-sought", "click 不用了")
    app.until(lambda s: not drafts(s), "不用了，草稿没有了")
    c(len(chats()) == 1 and "不用了" not in app.do()["clickable"], "没有开新的对话")
    app.do("size 1100x720")

    # Follow-ups: settled, opened again, said to be none.
    report, noise, pay = "周五前把报表发给王总", "看一眼天气", "月底前交房租"
    for text in (report, noise, pay):
        tell(app, call("add_follow_up", {"text": text, "due": "2099-01-01"}))
        app.until(lambda s: any(f["text"] == text for f in s["steward"]["followUps"]["open"]) and not s["stewardWorking"], f"记下「{text}」")
    ups = lambda which: [f["text"] for f in server.view()["followUps"][which]]
    app.do("steward-tab today", "click 跟进")
    app.until(lambda s: s["stewardTab"] == "followUps" and f"做完了：{pay}" in s["clickable"], "「跟进」列出它记的事")
    app.do("shot steward-follow-ups", f"click 做完了：{pay}")
    st = app.until(lambda s: f"重新打开：{pay}" in s["clickable"], "勾上就做完了，列在处理过的里")
    c("处理过的" in st["texts"] and pay in ups("settled") and pay not in ups("open"), "服务端也记着做完了")
    app.do(f"click 重新打开：{pay}")
    app.until(lambda s: f"做完了：{pay}" in s["clickable"], "又打开了")
    app.do(f"click {noise} 的更多操作", "click 不算跟进，以后不再记")
    st = app.until(lambda s: f"重新打开：{noise}" in s["clickable"], "不算跟进")
    c(sorted(ups("open")) == sorted([report, pay]), "服务端的跟进里没有它了")

    # One passed on: the goal is read, and changed, before it goes.
    app.do(f"click 交给… {report}")
    st = app.until(lambda s: s["sheet"] == "follow-up" and "派出" in s["clickable"], "先看到要做的事、在哪里做、谁来做")
    app.do("shot steward-pass-on", "fill 要做的事 ")
    c("派出" not in app.do()["clickable"], "要做的事空着时不能派出")
    app.do("fill 要做的事 把报表发给王总，附上说明", "click 在哪个项目")
    app.until(lambda s: "账本" in s["clickable"], "列出能放的地方")
    app.do("click 账本", "click 派出")
    st = app.until(lambda s: s["sheet"] is None and any(f["sent"] for f in s["steward"]["followUps"]["open"]), "交出去了，表单关上")
    sent = next(f for f in st["steward"]["followUps"]["open"] if f["text"] == report)["sent"]
    words = opening(sent["solo"])
    c(words["data"].get("text", words["text"]) == "把报表发给王总，附上说明" and f"{sent['open']}：{sent['to']}" in st["clickable"] and f"交给… {report}" not in st["clickable"],
      f"对话以改过的话开头，跟进写着交给了谁（{sent['to']}，{sent['line']}），不能再交一次")
    app.do("shot steward-passed-on")
    c(all(drawn(app.picture(p)) for p in ("steward-sought", "steward-follow-ups", "steward-pass-on", "steward-passed-on")),
      "找到的草稿、跟进、交给谁做、交出之后（steward-sought.png、steward-follow-ups.png、steward-pass-on.png、steward-passed-on.png）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
