"""The steward's page and Settings › 管家, with a scripted steward (`backend/testdata/fake_pi.py`) in place of a real model."""

import json
import os
import sqlite3
import subprocess
import sys
import time
import urllib.request

from app import drawn
from delivering import png
from lib import ROOT, ask_steward, git_repo, home_db, wait
from scenarios import fits, scenario
from stand_in_channels import connect_all
from stand_in_feishu import SECRET as APP_SECRET
from stand_in_feishu import TICKET, Feishu, made
from stand_in_feishu import message as in_feishu
from stand_in_ilink import ILink, message
from stand_in_steward import stand_in_sidecar
from stand_in_telegram import SECRET, STRANGER, TOKEN, Telegram
from system import same_path

HINT = "问它知道的事，或说一件要做的事"
KEY = "sk-e2e-windows-0123456789"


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


def begin(ctx, **env):
    """The service with a scripted steward that writes no brief by itself."""
    stand_in_sidecar(ctx.home, sys.executable)
    ctx.serve(**env)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False})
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
    """管家：没设置时一步步填模型、同意读取，密钥不出现在状态和日志里；设好后聊天、发图片，看到它做了什么，在回答下面和「记录」里撤销；没答上来的话留在对话里、写明没有回答和原因，没发给管家的才回到输入框；清空对话，撤回同意，全部删除"""
    server = begin(ctx)
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: s["steward"], "没打开管家页，侧栏就读到了它")
    c(st["screen"] != "steward" and st["steward"]["name"] in st["clickable"], f"侧栏一开始就写它的名字，不等打开它的页（{st['steward']['name']}）")

    # Setting it up, as the page leads.
    st = app.until(lambda s: s["steward"] and "让管家替你留意" in s["texts"], "管家页说它要什么", "open steward")
    c(st["steward"]["setup"]["step"] == "model" and "去填" in st["clickable"] and "同意，开始" not in st["clickable"] and "发送" not in st["clickable"], "没有模型时不能同意，也不能聊")
    acts = st["steward"]["setup"]["actsNote"]
    c(acts in st["texts"], f"同意之前写明它会替你做什么（{acts}）")
    app.do("appearance light", "shot steward-start")
    c(drawn(app.picture("steward-start")), "起始页（steward-start.png）")
    fits(app, c, "管家的起始页")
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
    fits(app, c, "和管家的对话")

    # Undoing, under the reply.
    k = under(st, "跟进")
    app.do(f"click {k['undo']['do']}：{k['label']} · {k['text']}")
    st = app.until(lambda s: under(s, "跟进")["undone"], "撤销了跟进")
    c(not any(f["text"] == follow for f in server.view()["followUps"]["open"]) and k["undo"]["done"] in st["texts"], "服务端的这条跟进没有了，标记上写着已撤销")
    c(f"{k['undo']['do']}：{k['label']} · {k['text']}" not in st["clickable"], "撤销过的不能再撤销")

    # And in what it did.
    app.do("click 记录")
    st = app.until(lambda s: s["stewardTab"] == "activity" and "管家做的每件事都记在这里，能撤销的在这里撤销。" in s["texts"], "打开「记录」")
    c({"今天", "跟进", "简报", "Wiki", "信息源", "记录"} == set(st["stewardPage"]["tabs"]), f"六个标签都看得到（{st['stewardPage']['tabs']}）")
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
        f.write(png(300, 200))
    app.do(f"paste {picture}")
    st = app.until(lambda s: len(s["stewardImages"]) == 1, "粘贴了一张图片")
    app.do("click 发送")
    st = answered(app, 10, "它看到了图片")
    c(len(server.started()["images"]) == 1 and len(st["steward"]["messages"][-2]["images"]) == 1 and "第 1 张图片" in st["clickable"] and not st["stewardImages"], "图片随消息发给了管家，留在对话里")
    c(st["stewardPage"]["scrolls"] > 0 and st["stewardPage"]["below"] < 24, f"对话长过一屏，停在最新的一条（{st['stewardPage']}）")
    app.do("shot steward-talk", "appearance dark", "shot steward-talk-dark", "appearance light")
    c(drawn(app.picture("steward-talk")) and drawn(app.picture("steward-talk-dark")), "一段对话，浅色和深色（steward-talk.png、steward-talk-dark.png）")

    # Not answered: what was said stays where it was said, and is not there to be sent twice.
    failing, why = "fail 模型那边断开了", "模型那边断开了"
    tell(app, failing)
    last = lambda s: s["steward"]["messages"][-1]  # noqa: E731
    st = app.until(lambda s: last(s)["text"] == failing and last(s)["delivery"] and s["steward"]["failure"] and not s["stewardWorking"], "这句没有回答", show=lambda s: (last(s), s["steward"]["failure"]))
    under_it, failure = last(st)["delivery"], st["steward"]["failure"]
    c("没回答" in under_it["text"] and not under_it["ok"] and {failing, under_it["text"]} <= set(st["texts"]), f"话留在对话里，下面写明没有回答（{under_it['text']}）")
    c("回你的消息没做成" in failure["title"] and failure["title"] in st["texts"], f"对话最后写着什么没做成（{failure['title']}）")
    c(st["stewardDraft"] == "" and not st["problems"] and said(st).count(failing) == 1, "输入框是空的，不会让人再发一遍")
    app.do("shot steward-failed")
    c(drawn(app.picture("steward-failed")), "没有回答（steward-failed.png）")
    st = app.do("click 详细信息", "shot steward-failed-why")
    c(any(why in t for t in st["texts"] if t != failing) and drawn(app.picture("steward-failed-why")), f"「详细信息」里是模型说的原因（{failure['detail']}，steward-failed-why.png）")
    app.do("click 收起详细信息")

    # Not taken in: that alone comes back to the box.
    unsent = "周末前提醒我续订域名"
    ctx.server.stop()
    app.until(lambda s: not s["connected"], "应用知道服务断开了")
    tell(app, unsent)
    st = app.until(lambda s: s["stewardDraft"] == unsent and any(p["context"] == "没发给管家" for p in s["problems"]), "没发给管家的回到输入框，说明没发出去", show=lambda s: (s["stewardDraft"], s["problems"]))
    c("没发给管家" in st["texts"] and unsent not in said(st) and said(st)[-1] == failing, "没发出去的不在对话里")
    app.do("shot steward-unsent")
    c(drawn(app.picture("steward-unsent")), "没发给管家（steward-unsent.png）")
    ctx.serve()
    st = app.until(lambda s: s["connected"] and last(s)["text"] == failing, "重新连上")
    c(st["stewardDraft"] == unsent and server.view()["messages"][-1]["delivery"] == under_it, "写的还在输入框里；没有回答的那句还是那样，服务重启后不再答一遍")

    # Clearing asks first.
    st = app.do("answer no", "click 清空对话")
    c(st["asked"]["title"] == "清空和管家的对话？" and st["steward"]["messages"], "清空之前先问，不同意就不清")
    app.do("answer yes", "click 清空对话")
    st = app.until(lambda s: not s["steward"]["messages"], "清空了对话")
    c(not server.view()["messages"] and rows(st["steward"]) and st["stewardDraft"] == unsent, "服务端的对话空了，操作记录还在，没发出去的也还在")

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


@scenario("steward-long")
def steward_long(ctx, c):
    """一周说了很多：打开停在最新一条，只画最近的一段；往上翻，「显示更早的」一段段补上，正看着的那条留在原处；发一条就回到最新"""
    begin(ctx)
    set_up(ctx)
    now, words = int(time.time() * 1000), "登录页换了新的校验，旧链接还能用；要你决定的是下周停不停旧接口。"
    db = sqlite3.connect(home_db(ctx.home), timeout=30)
    for i in range(100):
        text = f"第 {i} 句" if i % 2 == 0 else f"第 {i} 句\n\n- **先说结论**：{words}\n- 见 `print.ts`\n\n" + words * (2 + i % 9)
        db.execute("INSERT INTO steward_messages (id, kind, text, at) VALUES (?, ?, ?, ?)", (f"long-{i:03}", "reply" if i % 2 else "user", text, now - (100 - i) * 3600_000))
    db.commit()
    db.close()
    app = ctx.open()
    app.ready()
    # The last few first, and the rest of the batch right after.
    st = app.until(lambda s: any("还有 70 条" in b for b in s["clickable"]), "打开了管家页，画好了最近的一段", "open steward", show=lambda s: s["stewardPage"])
    page = st["stewardPage"]
    c(len(st["steward"]["messages"]) == 100 and page["made"] < 45 and page["below"] < 24 and "第 98 句" in st["texts"] and "第 60 句" not in st["texts"], f"100 条里只画最近的一段，停在最新一条（{page}）")

    def older(state):
        return next((b for b in state["clickable"] if b.startswith("显示更早的")), None)

    for left in (70, 40):
        name = older(st)
        c(name and f"还有 {left} 条" in name, f"最上面写着还有多少（{name}）")
        before = app.do(f"bring {name}")["stewardPage"]
        st = app.do(f"mouse {name}")
        page = st["stewardPage"]
        c(before["top"] < before["below"] and page["made"] > before["made"] and abs(page["below"] - before["below"]) < 40 and page["top"] > before["top"] + 300, f"补上了更早的，正看着的留在原处（{before} 到 {page}）")
    app.do("shot steward-long")
    c(drawn(app.picture("steward-long")), "往上翻了两段（steward-long.png）")
    while name := older(st):
        app.do(f"bring {name}")
        st = app.do(f"click {name}")
    c("第 0 句" in st["texts"] and "第 98 句" in st["texts"], "一直翻到了第一句")

    tell(app, "你好")
    st = app.until(lambda s: len(s["steward"]["messages"]) == 102 and s["stewardPage"]["below"] < 24, "它回了，画面到了最新一条", timeout=40, show=lambda s: s["stewardPage"])
    c("收到" in st["texts"] and older(st) and st["stewardPage"]["made"] < 45, f"又只画最近的一段（{st['stewardPage']}）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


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
    st = app.until(lambda s: "去掉小周" in s["clickable"], "加了一个称呼")
    c([m["text"] for m in server.view()["setup"]["privacy"]["me"]] == ["小周"], "服务端存下了")
    app.do("click 去掉小周")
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
    app.do("click 打开今天、跟进、简报和 Wiki", "click 铺满页面，收起对话")
    fits(app, c, "铺满页面的「今天」")
    app.do("key escape", "size 1024x768", "key escape")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
    app.quit()

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    app.do("size 1024x768", "open steward")
    st = app.until(lambda s: "Open today, follow-ups, briefs and the wiki" in s["clickable"], "英文的管家页")
    c(st["stewardTab"] is None, "窄窗口里第一次打开管家页，右边一栏先不盖住对话")
    app.do("click Open today, follow-ups, briefs and the wiki", "shot steward-english")
    every = {"Today", "Follow-ups", "Briefs", "Wiki", "Sources", "Activity"}
    for size, where in (("1024x768", "盖住对话时"), ("1280x800", "在对话旁边时")):
        st = app.until(lambda s: every <= set(s["stewardPage"]["tabs"]), f"{where}，英文的六个标签都看得到", f"size {size}", timeout=10, show=lambda s: s["stewardPage"]["tabs"])
        c(st["stewardPage"]["over"] == (where == "盖住对话时"), f"窗口 {size} 时右边一栏{where}，六个标签都看得到")
    app.do("shot steward-panel-english", "size 1100x720", "click Activity")
    app.until(lambda s: "Activity" in s["stewardPage"]["tabs"], "英文的标签更长，选中的一个滚到看得见的地方")
    app.do("click Today")
    app.until(lambda s: "Today" in s["stewardPage"]["tabs"], "选回第一个，它也滚回来")
    app.do("shot steward-tabs-english", "size 1024x768", "open settings:steward")
    app.until(lambda s: "Activity" not in s["clickable"] and "Test" in s["clickable"], "英文的设置")
    app.do("shot steward-settings-english")
    c(drawn(app.picture("steward-english")) and drawn(app.picture("steward-settings-english")), "英文，1024×768（steward-english.png、steward-settings-english.png）")


@scenario("steward-follow-ups")
def steward_follow_ups(ctx, c):
    """管家的跟进选几条一起忽略或删除：「选择」把圆圈换成方框，点整行选中，Ctrl+A 全选，空格和 Shift+空格用键盘选一段，Esc 和「取消」退出，焦点回到「选择」；按钮写着各会动几条；选着时别处删掉的不再选中，其余留着；做完的提示里能撤销，Ctrl+Z 也能，删掉的和原来忽略的各回到原来的样子；选着时别处忽略了一条，「忽略」只动剩下的"""
    server = begin(ctx)
    set_up(ctx)
    # No wider than a small screen: what the mouse is for lies at the right edge.
    app = ctx.open(size="1000x700")
    app.ready()
    app.until(lambda s: s["screen"] == "steward", "管家页", "appearance light", "open steward")
    report, pay, noise = "周五前把报表发给王总", "月底前交房租", "看一眼天气"
    texts = ["续订域名", "看抽奖活动结果", "回物业的通知"]
    for text in (report, pay, noise, *texts):
        tell(app, call("add_follow_up", {"text": text, "due": "2099-02-01" if text in texts else "2099-01-01"}))
        app.until(lambda s: any(f["text"] == text for f in s["steward"]["followUps"]["open"]) and not s["stewardWorking"], f"记下「{text}」")
    # By the mouse, which takes the keyboard out of the box, where Ctrl+Z is for its text.
    app.do("steward-tab followUps", f"mouse {noise}的更多操作", "click 忽略")
    app.until(lambda s: f"重新打开：{noise}" in s["clickable"] and "忽略了 1 条" in s["toasts"], "有一条忽略了的")
    app.do("key ctrl-z")
    app.until(lambda s: f"做完了：{noise}" in s["clickable"] and "恢复了 1 条" in s["toasts"], "单条忽略也能用 Ctrl+Z 撤销")
    app.do(f"click {noise}的更多操作", "click 忽略")
    app.until(lambda s: f"重新打开：{noise}" in s["clickable"], "又忽略了")

    listed = lambda: [f for k in ("open", "settled") for f in server.view()["followUps"][k]]  # noqa: E731
    stands = lambda: {f["text"]: f["state"] for f in listed()}  # noqa: E731
    ids, order, before = {f["text"]: f["id"] for f in listed()}, [f["id"] for f in listed()], stands()
    app.do("click 选择")
    st = app.until(lambda s: s["stewardPicked"] == [] and texts[0] in s["clickable"], "进入选择，一条都没选")
    c("做完了：" + texts[0] not in st["clickable"] and "点一下选中，按住 Shift 选一段" in st["texts"], "圆圈换成了方框，底下说怎么选")
    c("忽略" not in st["clickable"] and "删除" not in st["clickable"], "一条都没选时不能忽略也不能删除")
    app.do(f"click {texts[0]}")
    app.until(lambda s: s["stewardPicked"] == [ids[texts[0]]], "点一条就选中")
    app.do("key ctrl-a")
    st = app.until(lambda s: s["stewardPicked"] == order, "Ctrl+A 全选")
    n = sum(s == "open" for s in before.values())
    c({f"忽略 {n} 条", f"删除 {len(before)} 条"} <= set(st["clickable"]), f"按钮写着各会动几条（{n}、{len(before)}）")
    app.do("shot steward-picking", "appearance dark", "shot steward-picking-dark", "appearance light", "key escape")
    st = app.until(lambda s: s["stewardPicked"] is None, "Esc 退出选择")
    c(st["stewardTab"] == "followUps" and stands() == before and st["focused"] == "选择", f"跟进还开着，什么也没动，焦点回到「选择」（{st['focused']}）")

    # The keyboard alone: from the first row, Space, two rows down, Shift+Space.
    app.do("click 选择", "key space")
    app.until(lambda s: s["stewardPicked"] == order[:1], "空格选中第一条")
    app.do("key tab", "key tab", "key shift-space")
    app.until(lambda s: s["stewardPicked"] == order[:3], "Shift+空格选一段")
    app.do("click 取消")
    app.until(lambda s: s["stewardPicked"] is None, "「取消」退出选择")

    # Ignored together, and back; one of those picked is gone elsewhere meanwhile.
    app.do("click 选择", *(f"click {t}" for t in texts))
    app.until(lambda s: len(s["stewardPicked"] or []) == 3, "选了三条")
    ctx.api("POST", "/api/steward/follow-ups/settle", {"to": "deleted", "followUps": [{"id": ids[texts[2]], "state": "open"}]})
    app.until(lambda s: sorted(s["stewardPicked"] or []) == sorted(ids[t] for t in texts[:2]), "别处删掉的不再选中，其余还选着")
    app.do("click 忽略 2 条")
    st = app.until(lambda s: s["stewardPicked"] is None and "忽略了 2 条" in s["toasts"] and "撤销" in s["clickable"], "忽略了两条，提示里有「撤销」")
    c([stands()[t] for t in texts[:2]] == ["dismissed"] * 2, "服务端记着忽略")
    app.do("shot steward-ignored", "click 撤销")
    app.until(lambda s: "恢复了 2 条" in s["toasts"], "撤销了")
    c([stands()[t] for t in texts[:2]] == ["open"] * 2, "都回到要跟进的")

    # Deleted with one ignored before, which comes back ignored.
    app.do("click 选择", f"click {texts[0]}", f"click {noise}", "click 删除 2 条")
    st = app.until(lambda s: "删除了 2 条" in s["toasts"] and s["stewardPicked"] is None, "删除了两条")
    c(texts[0] not in stands() and noise not in stands() and st["focused"] == "选择", f"从列表里去掉了，焦点回到「选择」（{st['focused']}）")
    app.do("key ctrl-z")
    app.until(lambda s: s["toasts"].count("恢复了 2 条") == 2, "Ctrl+Z 撤销")
    c((stands()[texts[0]], stands()[noise]) == ("open", "dismissed"), "各回到原来的样子：一条开着，一条忽略")

    # One ignored elsewhere after it was picked stays picked, and only the other is left to ignore.
    app.do("click 选择", f"click {texts[0]}", f"click {texts[1]}")
    ctx.api("POST", "/api/steward/follow-ups/settle", {"to": "dismissed", "followUps": [{"id": ids[texts[0]], "state": "open"}]})
    st = app.until(lambda s: "忽略 1 条" in s["clickable"] and "删除 2 条" in s["clickable"], "别处忽略了一条，「忽略」只动剩下的")
    c(len(st["stewardPicked"]) == 2, "它还选着")
    app.do("click 忽略 1 条")
    app.until(lambda s: "忽略了 1 条" in s["toasts"] and s["stewardPicked"] is None, "忽略了剩下的一条")
    c([stands()[t] for t in texts[:2]] == ["dismissed"] * 2, "两条都忽略了")
    c(all(drawn(app.picture(p)) for p in ("steward-picking", "steward-picking-dark", "steward-ignored")), "选择时和忽略后的样子（steward-picking.png、steward-picking-dark.png、steward-ignored.png）")
    wrong = app.do()["unknown"]
    c(not wrong, f"没有不认的命令，执行中没有出错（{wrong}）")


@scenario("steward-long-tabs")
def steward_long_tabs(ctx, c):
    """管家的「跟进」和「记录」有几十行时，先出来一屏，其余的接着补上：一条不少，次序不变；补着的时候点了「选择」、按了 End，就是最后一条，焦点不丢；Tab 一直走到最后一条，Shift+空格选中全部；「记录」里第一件能撤销"""
    server = begin(ctx)
    set_up(ctx)
    n = 60
    text = "第 {:02d} 条：周五前把第三季度营收报表发给王总，附上和上季度的对比".format
    for at in range(0, n, 20):
        ask_steward(ctx.api, "\n".join(call("add_follow_up", {"text": text(i)}) for i in range(at, at + 20)))
    app = ctx.open(size="1280x860")
    app.ready()
    app.until(lambda s: s["screen"] == "steward", "管家页", "appearance light", "open steward")
    order = [f["text"] for f in server.view()["followUps"]["open"]]
    boxes = lambda s: [t for t in s["clickable"] if t in order]  # noqa: E731
    app.do("steward-tab followUps", "click 选择", "key end")
    st = app.until(lambda s: len(boxes(s)) == n and order[-1] in s["whole"], f"{n} 条都补上了，End 到最后一条", show=lambda s: (len(boxes(s)), s["whole"]))
    c([t for t in st["texts"] if t in order] == order and st["focused"] == order[0], f"次序不变，焦点在第一条（{st['focused']}）")
    app.do("key space", f"key tab {n - 1}")
    app.until(lambda s: s["focused"] == order[-1], "Tab 一直走到最后一条", show=lambda s: s["focused"])
    app.do("key shift-space", "shot steward-long-picked")
    app.until(lambda s: len(s["stewardPicked"] or []) == n, "Shift+空格从第一条选到最后一条", show=lambda s: s["stewardPicked"])
    app.do("key escape", "steward-tab activity")
    every = rows(server.view())
    lines = [r["line"] for r in every]
    st = app.until(lambda s: lines[-1] in s["texts"], "「记录」补到第一件")
    c([t for t in st["texts"] if t in lines] == lines, f"{len(lines)} 件一件不少，次序不变")
    first = f"{every[-1]['undo']['do']}：{lines[-1]}"
    app.do(f"bring {first}", "shot steward-long-activity", f"click {first}")
    app.until(lambda s: next(r for r in rows(s["steward"]) if r["id"] == every[-1]["id"])["undone"], "撤销了它记下的第一条")
    c([f["text"] for f in server.view()["followUps"]["open"]] == order[1:], "服务端只少了这一条")
    c(all(drawn(app.picture(p)) for p in ("steward-long-picked", "steward-long-activity")), "全部选中、「记录」最下面（steward-long-picked.png、steward-long-activity.png）")
    wrong = app.do()["unknown"]
    c(not wrong, f"没有不认的命令，执行中没有出错（{wrong}）")


@scenario("undo-order")
def undo_order(ctx, c):
    """Ctrl+Z 按做的先后撤销，不管是在侧栏移动项目还是删除跟进，也不管焦点在哪边：最近做的先撤，再按一次撤前一件；倒过来做也一样；菜单写着会撤哪一件；换了栏、离开管家页，跟进就不再撤，移动过的项目还能撤；收起侧栏、按状态分组，移动也不再撤；打开设置，两件都不再撤；在输入框里归输入框"""
    server = begin(ctx)
    set_up(ctx)
    ctx.hire()
    for id_, name in (("ledger", "账本"), ("site", "官网"), ("notes", "笔记")):
        ctx.project(id_, id_, name)
    app = ctx.open()
    app.ready()
    app.until(lambda s: s["screen"] == "steward", "管家页", "appearance light", "open steward")
    texts = ["续订域名", "看抽奖活动结果"]

    def note():
        for text in texts:
            tell(app, call("add_follow_up", {"text": text}))
            app.until(lambda s: any(f["text"] == text for f in s["steward"]["followUps"]["open"]) and not s["stewardWorking"], f"记下「{text}」")

    note()
    left = lambda: sorted(f["text"] for f in server.view()["followUps"]["open"])  # noqa: E731
    order = lambda: [p["id"] for p in ctx.api("GET", "/api/sidebar")["projects"]]  # noqa: E731
    start, moved = ["notes", "site", "ledger"], ["ledger", "notes", "site"]

    def comes(ids, ups, undo, what):
        # Not only that it comes to this: a step too many would be taken a moment later.
        now = lambda s: ([p["id"] for p in s["sidebar"]["projects"]], order(), sorted(f["text"] for f in s["steward"]["followUps"]["open"]), left(), s["sidebar"]["undo"])  # noqa: E731
        wanted = (ids, ids, sorted(ups), sorted(ups), undo)
        app.until(lambda s: now(s) == wanted, what, show=lambda s: (now(s), s["focused"], s["unknown"]))
        time.sleep(0.5)
        st = app.do()
        c(now(st) == wanted, f"{what}（焦点在「{st['focused']}」）")
        return st

    def delete():
        app.do("click 选择", *(f"click {t}" for t in texts))
        app.do("mouse 删除 2 条")

    def drag():
        app.do("drag -150 账本", "mouse-up")

    comes(start, texts, None, "开始时没有能撤的")
    app.do("steward-tab followUps")
    delete()
    comes(start, [], "删除跟进", "删除了两条跟进")
    drag()
    comes(moved, [], "移动项目", "再把账本拖到最上面")
    st = app.do("click 窗口菜单", "click 显示", "shot-screen undo-order-menu")
    c("撤销移动项目" in st["clickable"] and drawn(app.picture("undo-order-menu")), "窗口菜单写着会撤哪一件（undo-order-menu.png）")
    app.do("key escape", "key escape")
    c(app.do()["stewardTab"] == "followUps", "菜单关上了，跟进还开着")
    app.do("key ctrl-z")
    comes(start, [], "删除跟进", "Ctrl+Z 先撤移动，跟进还没回来")
    app.do("key ctrl-z")
    comes(start, texts, None, "再按一次，跟进回来")

    drag()
    comes(moved, texts, "移动项目", "倒过来：先移动")
    delete()
    comes(moved, [], "删除跟进", "再删除")
    app.until(lambda s: "撤销" not in s["clickable"], "提示已经消失")
    app.do("key ctrl-z")
    comes(moved, texts, "移动项目", "Ctrl+Z 先把跟进放回来，项目没动")
    app.do("key ctrl-z")
    comes(start, texts, None, "再按一次，项目回到原处")
    app.do("key ctrl-y")
    comes(moved, texts, "移动项目", "Ctrl+Y 重做移动")

    delete()
    comes(moved, [], "删除跟进", "又删除了跟进")
    app.do("steward-tab wiki")
    comes(moved, [], "移动项目", "换到另一栏，跟进不再能撤，移动还能")
    c("abc" in str(app.do("type abc")["fields"]), "在输入框里打了字")
    c("abc" not in str(app.do("key ctrl-z")["fields"]), "Ctrl+Z 撤掉了打的字")
    comes(moved, [], "移动项目", "项目没有动")
    app.do("mouse 收件箱", "key ctrl-z")
    comes(start, [], None, "离开管家页，Ctrl+Z 撤的是看得见的项目顺序")
    app.do("key ctrl-z")
    comes(start, [], None, "没有能撤的时，按了也没有变化")
    drag()
    comes(moved, [], "移动项目", "又移了一次")
    st = app.do("sidebar group state", "key ctrl-z")
    c(st["sidebar"]["undo"] is None and order() == moved, "按状态分组时，Ctrl+Z 不动看不见的顺序")
    app.do("sidebar group project", "key ctrl-z")
    comes(moved, [], None, "分回项目以后也不再撤")
    app.do("drag 150 账本", "mouse-up")
    comes(start, [], "移动项目", "再移一次，又能撤了")
    app.do("sidebar closed", "key ctrl-z")
    comes(start, [], None, "收起侧栏，Ctrl+Z 不动看不见的项目")

    # Others: the steward does not note again what the person deleted.
    texts = ["回物业的通知", "交房租"]
    app.until(lambda s: s["screen"] == "steward", "回到管家页", "sidebar open", "open steward", "steward-tab followUps")
    note()
    drag()
    comes(moved, texts, "移动项目", "打开设置之前，先移动")
    delete()
    comes(moved, [], "删除跟进", "再删除，两件都能撤")
    st = app.do("open settings:general", "key ctrl-z")
    c(st["settings"], "设置打开了")
    comes(moved, [], None, "在设置里按 Ctrl+Z，两件都没有动")
    app.until(lambda s: not s["settings"], "关上设置", "back")
    app.do("key ctrl-z")
    comes(moved, [], None, "关上设置以后也不再撤")
    wrong = app.do()["unknown"]
    c(not wrong, f"没有不认的命令，执行中没有出错（{wrong}）")


@scenario("steward-handoffs", menus=True)
def steward_handoffs(ctx, c):
    """管家转交、今天、跟进：起草的目标列在对话末尾和「今天」，改目标、改在哪里做；换了地方要重新选交给谁，选好才能派出，对话以改过的目标开头；没点名的交给项目主控，不能选人，挪到临时对话再挪回来还是主控；主控接不了活时卡片写着原因，也派不出去；不用了的不开对话，点「还是要做」就回来；跟进能做完、重新打开、忽略，也能交给人；「今天」列出交出去的，点开就是那个对话"""
    server = begin(ctx)
    ctx.hire()
    ctx.checked()
    ctx.project("ledger", "账本")
    set_up(ctx)
    app = ctx.open()
    app.ready()
    members = lambda chat: [m["employee"] for m in ctx.api("GET", f"/api/solos/{chat}")["run"]["snapshot"]["members"]]
    chats = lambda: [r for r in ctx.api("GET", "/api/records?limit=500")["records"] if r["kind"] == "chat" and r.get("origin") == "steward"]
    opening = lambda chat: next(e for e in ctx.api("GET", f"/api/solos/{chat}")["events"] if e["type"] == "user.message")
    drafts = lambda s: s["steward"]["projects"]["drafts"]
    said = lambda s, text: any(text in t for t in s["texts"])
    st = app.until(lambda s: s["stewardTab"] == "today" and said(s, "最近没有。对它说一件要做的事"), "管家页打开时，右边是「今天」", "open steward")
    c("发送" not in st["clickable"] and HINT in [f["name"] for f in st["fields"]] and st["steward"]["followUps"]["line"] in st["texts"], "什么都没有时，「今天」说没有要跟进的、没有交出去的")

    # A goal it drafted, changed on its card, then sent.
    goal = "调研 Safari 白屏的成因"
    tell(app, "调研一下 Safari 白屏", call("dispatch", {"goal": goal}))
    st = app.until(lambda s: drafts(s) and "等你确认" in s["texts"] and "改目标" in s["clickable"], "对话末尾和「今天」列出草稿")
    d = drafts(st)[0]
    c(d["title"] in st["texts"] and said(st, f"草稿 {d['code']}") and said(st, "调研一下 Safari 白屏") and not chats(), "草稿写着目标和你的原话，还没有开始")
    c(st["texts"].count(d["to"]) == 1, f"「今天」那一行是服务端写的去向（{d['to']}）")
    c({"在哪里：临时对话", "谁来做：Claude Code", f"看看：{d['title']}", f"派出：{d['title']}"} <= set(st["clickable"]), "能改在哪里、哪个 Agent 来做")
    st = app.until(lambda s: "Claude Code" in s["clickable"], "打开人的列表", "click 谁来做：Claude Code", "shot steward-draft-agents")
    c("小周" not in st["clickable"] and drawn(app.picture("steward-draft-agents")), "临时对话只列 Agent，没有数字员工（steward-draft-agents.png）")
    # Picked again to close the list: a scenario that runs beside others has no keys.
    app.until(lambda s: "Claude Code" not in s["clickable"] and "谁来做：Claude Code" in s["clickable"], "选好后列表关上", "click Claude Code")
    app.do("appearance light", "shot steward-draft", "appearance dark", "shot steward-draft-dark", "appearance light")
    c(drawn(app.picture("steward-draft")) and drawn(app.picture("steward-draft-dark")), "对话里的草稿和「今天」，浅色和深色（steward-draft.png、steward-draft-dark.png）")
    app.do("click 改目标", "fill 要做的事 ")
    st = app.until(lambda s: "派出" not in s["clickable"], "目标空着时不能派出")
    changed = "只查 Safari 26 的白屏"
    app.do(f"fill 要做的事 {changed}", "click 改好了")
    st = app.until(lambda s: changed in s["texts"] and "派出" in s["clickable"], "改好的目标写在卡片上")
    app.do("click 在哪里：临时对话")
    app.until(lambda s: {"账本", "临时对话"} <= set(s["clickable"]), "列出能放的地方")  # The sidebar has a 账本 too, the list alone 临时对话.
    app.do("click 账本")
    st = app.until(lambda s: "在哪里：账本" in s["clickable"], "改成在账本里做")
    again = "换了地方，重新选一下交给谁。"
    c(again in st["texts"] and "谁来做：选一个" in st["clickable"] and "派出" not in st["clickable"] and drafts(st)[0]["project"] == "", "换了地方，要重新选交给谁，没选不能派出，服务端的草稿没动")
    app.do("shot steward-draft-moved", "click 谁来做：选一个", "click Claude Code")
    app.until(lambda s: "谁来做：Claude Code" in s["clickable"] and "派出" in s["clickable"] and again not in s["texts"], "选好就能派出")
    app.do("click 派出")
    st = app.until(lambda s: not drafts(s) and s["steward"]["projects"]["dispatched"], "派出了")
    chat = chats()[0]["id"]
    words = opening(chat)
    text = words["data"].get("text", words["text"])
    c(text.startswith(changed) and "调研一下 Safari 白屏" in text and chats()[0].get("project") == "ledger" and members(chat) != ["project-hub"], "对话在账本里，直接和选的 Agent，以改过的目标开头，带着你的原话")
    listed = st["steward"]["projects"]["dispatched"][0]
    c(listed["solo"] == chat and listed["title"] in st["clickable"] and "等你确认" not in st["texts"], f"「今天」列出交出去的（{listed['title']}）")
    app.do("shot steward-today", f"click {listed['title']}")
    c(drawn(app.picture("steward-today")), "「今天」（steward-today.png）")
    app.until(lambda s: s["screen"] == f"solo:{chat}", "点开就是那个对话")
    app.do("back")

    # With nobody named it is the project's 项目主控's, whom the person does not pick.
    ctx.project_hub()
    app.until(lambda s: s["steward"]["projects"]["projectHub"]["problem"] is None, "主控能接活")
    tell(app, call("dispatch", {"goal": "把去年的账归档", "project": "账本"}))
    settled = lambda s: "项目主控" in s["texts"] and not any(x.startswith("谁来做：") for x in s["clickable"])  # noqa: E731
    st = app.until(lambda s: drafts(s) and not s["stewardWorking"] and settled(s), "没点名的交给主控，不能选人")
    c(drafts(st)[0]["how"] in st["texts"], f"写着交过去以后怎样（{drafts(st)[0]['how']}）")
    app.do("click 在哪里：账本", "click 临时对话")
    app.until(lambda s: "谁来做：Claude Code" in s["clickable"] and "派出" in s["clickable"], "挪到临时对话，人换成 Agent")
    app.do("click 在哪里：临时对话", "click 账本")
    app.until(lambda s: "在哪里：账本" in s["clickable"] and settled(s), "挪回来，又是主控")
    # Not on an Agent any more, 项目主控 takes nothing: the card says why, and so does the service.
    ctx.project_hub("")
    st = app.until(lambda s: s["steward"]["projects"]["projectHub"]["problem"], "主控没有 Agent 了")
    problem = st["steward"]["projects"]["projectHub"]["problem"]
    st = app.until(lambda s: problem in s["texts"], "卡片写着原因", "shot steward-draft-project-hub")
    code, why = ctx.api_error("POST", f"/api/steward/dispatches/{drafts(st)[0]['id']}/send", {})
    c(code == 400 and problem in why and len(chats()) == 1, f"卡片写着主控现在接不了活的原因，也派不出去（{problem}）")
    ctx.project_hub()
    app.until(lambda s: s["steward"]["projects"]["projectHub"]["problem"] is None and problem not in s["texts"], "给主控选好 Agent，原因没有了")
    app.do("click 派出")
    app.until(lambda s: not drafts(s), "派给主控了")
    wait(lambda: len(chats()) == 2, "开了和主控的对话", 30)
    c(["project-hub"] in [members(x["id"]) for x in chats()], "对话是和主控的")
    c(all(drawn(app.picture(p)) for p in ("steward-draft-moved", "steward-draft-project-hub")), "换了地方的草稿、主控接不了活的草稿（steward-draft-moved.png、steward-draft-project-hub.png）")

    # One not wanted, looked for from 今天 while the panel covers the conversation.
    tell(app, call("dispatch", {"goal": "整理旧账", "project": "账本"}))
    st = app.until(lambda s: drafts(s) and not s["stewardWorking"], "又起草了一份")
    app.do("size 1024x768", "steward-tab today")
    st = app.until(lambda s: s["stewardPage"]["over"] and "看看：整理旧账" in s["clickable"], "窄窗口里「今天」盖在对话上")
    app.do("click 看看：整理旧账")
    st = app.until(lambda s: s["stewardTab"] is None, "点「看看」，右边一栏让开")
    app.do("shot steward-sought", "click 不用了")
    st = app.until(lambda s: not drafts(s) and said(s, "没有派出「整理旧账」"), "不用了，草稿没有了，写着没有派出")
    c(len(chats()) == 2 and "不用了" not in st["clickable"], "没有开新的对话")
    app.do("shot steward-declined", "click 还是要做")
    app.until(lambda s: [d["title"] for d in drafts(s)] == ["整理旧账"] and not said(s, "没有派出「整理旧账」"), "「还是要做」把草稿拿回来")
    app.do("click 不用了")
    app.until(lambda s: not drafts(s), "还是不用了")
    c(len(chats()) == 2 and drawn(app.picture("steward-declined")), "没有派出的那一行（steward-declined.png）")
    app.do("size 1100x720")

    # Follow-ups: settled, opened again, ignored.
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
    app.do(f"click {noise}的更多操作", "click 忽略")
    st = app.until(lambda s: f"重新打开：{noise}" in s["clickable"], "忽略了")
    c(sorted(ups("open")) == sorted([report, pay]) and "忽略了 1 条" in st["toasts"], "服务端的跟进里没有它了，提示说忽略了 1 条")

    # One passed on: the goal is read, and changed, before it goes.
    app.do(f"click 交给…「{report}」")
    st = app.until(lambda s: s["sheet"] == "follow-up" and "派出" in s["clickable"], "先看到要做的事、在哪里做、谁来做")
    app.do("shot steward-pass-on", "fill 要做的事 ")
    c("派出" not in app.do()["clickable"], "要做的事空着时不能派出")
    app.do("fill 要做的事 把报表发给王总，附上说明", "click 在哪个项目")
    app.until(lambda s: {"账本", "临时对话"} <= set(s["clickable"]), "列出能放的地方")  # The sidebar has a 账本 too, the list alone 临时对话.
    app.do("click 账本", "click 派出")
    st = app.until(lambda s: s["sheet"] is None and any(f["sent"] for f in s["steward"]["followUps"]["open"]), "交出去了，表单关上")
    sent = next(f for f in st["steward"]["followUps"]["open"] if f["text"] == report)["sent"]
    words = opening(sent["solo"])
    c(words["data"].get("text", words["text"]) == "把报表发给王总，附上说明" and members(sent["solo"]) == ["project-hub"] and f"{sent['open']}：{sent['to']}" in st["clickable"] and f"交给…「{report}」" not in st["clickable"],
      f"对话以改过的话开头，跟进写着交给了谁（{sent['to']}，{sent['line']}），不能再交一次")
    app.do("shot steward-passed-on")
    c(all(drawn(app.picture(p)) for p in ("steward-sought", "steward-follow-ups", "steward-pass-on", "steward-passed-on")),
      "找到的草稿、跟进、交给谁做、交出之后（steward-sought.png、steward-follow-ups.png、steward-pass-on.png、steward-passed-on.png）")
    wrong = app.do()["unknown"]
    c(not wrong, f"没有不认的命令，执行中没有出错（{wrong}）")


@scenario("steward-asks", beside=True)
def steward_asks(ctx, c):
    """管家替你派的活在它的对话里看得到：点名 Agent 就直接派，是一张卡片，写着交给谁、现在怎样；那边等你批准时，卡片写着编号、是谁问的，在这里点一下就答了，答完写着答了什么；让管家带话和停下，各写成一行，点名字打开那个对话；停下时说到一半的话不当成回复，编号对不上时不写出内部的编号；写回来的话按 Markdown 画；看了几次进展写在回答下面，点开列出看了什么，没派出去的写成一行；浅色、深色和小窗口"""
    server = begin(ctx)
    ctx.hire()
    ctx.checked()
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    folder = git_repo(ctx.path("work", "chats", "账本"), {"README.md": "ledger\n"})
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}, "readCommits": False})["id"]
    set_up(ctx)
    ctx.api("PUT", "/api/steward/settings", {"autoDispatch": {project: True}})
    app = ctx.open()
    app.ready()
    messages = lambda s: s["steward"]["messages"]  # noqa: E731
    app.until(lambda s: s["screen"] == "steward", "管家页", "appearance light", "size 1280x800", "open steward")
    tell(app, "让 Claude Code 升级依赖", call("dispatch", {"goal": "[ask-diff] 把依赖升到最新", "project": "账本", "to": "Claude Code"}))
    given = lambda s: [w for m in messages(s) for w in m.get("dispatched") or []]  # noqa: E731
    st = app.until(lambda s: given(s) and not s["stewardWorking"], "派出去了，回答下面有那件活")
    work = given(st)[0]
    chat = ctx.run(work["id"])
    c(work["title"] in st["texts"] and any(t.startswith(work["to"]) for t in st["texts"]) and "Claude Code" in work["to"] and not server.view()["projects"]["drafts"],
      f"卡片写着交给谁，点了名就直接派，不留草稿（{work['to']}）")

    # What the chat asks for is answered right here.
    asked = lambda s: next((a for m in messages(s) for a in m.get("asked") or []), None)  # noqa: E731
    st = app.until(lambda s: asked(s) and "允许一次" in s["clickable"], "那边等你批准，管家的对话里有卡片", show=lambda s: s["clickable"])
    ask = asked(st)
    c(ask["you"] and any(ask["code"] in t for t in st["texts"]), f"卡片写着编号（{ask['code']}）")
    app.do("shot steward-asked", "appearance dark", "shot steward-asked-dark", "appearance light")
    app.do("click 允许一次")
    key = wait(lambda: chat.has("approval.granted"), "那个对话收到了批准", 30)[0]["data"]["key"]
    st = app.until(lambda s: not asked(s)["you"] and "允许一次" not in s["clickable"], "卡片收成写着答了什么")
    c(key == ask["key"] and asked(st)["answer"] and asked(st)["answer"] in " ".join(st["texts"]), f"写着答了什么（{asked(st)['answer']}）")
    app.do("shot steward-answered")
    c((asked(st).get("face") or {}).get("name") == "Claude Code" and drawn(app.picture("steward-answered")), "答完以后仍是提问的人的头像（steward-answered.png）")
    wait(lambda: chat.has("member.message"), "它接着做完了", 60)

    # What the steward passes on and stops is a line each, whose name opens the chat.
    for words, tool, args in (("让它写明升级了什么", "send", {"to": work["id"], "text": "写明升级了什么"}), ("先别做了", "stop", {"id": work["id"], "reason": "先不做了"})):
        had = len(messages(app.do()))
        tell(app, words, call(tool, args))
        st = app.until(lambda s: "reply" in [m["kind"] for m in messages(s)[had:]] and any(words in m["text"] for m in messages(s)[had:]) and not s["stewardWorking"], f"{words}：管家回答了")
        act = next((a for m in reversed(messages(st)) if m["kind"] == "reply" for a in m.get("acts") or []), None)
        c(act and f"打开「{work['title']}」" in st["clickable"] and act["said"] in st["texts"], f"写成一行：{act and ''.join(x['text'] for x in act['spans'])}（{act and act['said']}）")
    app.do("shot steward-acts", "size 1024x768", "shot steward-acts-small", "size 1280x800")
    c(all(drawn(app.picture(p)) for p in ("steward-asked", "steward-asked-dark", "steward-acts", "steward-acts-small")), "等你批准的卡片，浅色和深色；一行话和小窗口（steward-asked.png、steward-asked-dark.png、steward-acts.png、steward-acts-small.png）")

    # What it says comes back drawn as Markdown.
    replies = lambda s: [m["parts"] for m in messages(s) if m["kind"] == "team" and m["parts"]["src"] == "回复"]  # noqa: E731
    had = len(replies(app.do()))
    # Not from the box: the driver types a line break where the call has `\\n`.
    ask_steward(ctx.api, "写一下结果\n" + call("send", {"to": work["id"], "text": "写好\n\n## 打印预览做好了\n\n- **openpyxl** 读 `a.xlsx`"}))
    st = app.until(lambda s: len(replies(s)) == had + 1 and "打印预览做好了" in s["texts"], "写回来的标题单独是一行，没有记号", show=lambda s: s["texts"])
    app.do("shot steward-markdown", "appearance dark", "shot steward-markdown-dark", "appearance light")
    c(replies(st)[-1]["markdown"] and all(drawn(app.picture(p)) for p in ("steward-markdown", "steward-markdown-dark")), "写回来的话画成标题和列表，浅色和深色（steward-markdown.png、steward-markdown-dark.png）")

    # Stopped in the middle of what it says, that is no reply; an id of nothing is not shown.
    said_before = len(chat.has("member.message"))
    tell(app, "再升级一次", call("send", {"to": work["id"], "text": "升级依赖 [work]"}))
    wait(lambda: len(chat.has("member.message")) > said_before, "它说了半句", 30)
    stops = len(chat.has("session.interrupted"))
    tell(app, "先停", call("stop", {"id": work["id"], "reason": "不需要了"}), call("stop", {"id": "r_no"}))
    wait(lambda: len(chat.has("session.interrupted")) > stops, "停下了", 30)
    app.until(lambda s: any("没有停下那件活" in t for t in s["texts"]) and not s["stewardWorking"], "没停成的写成「那件活」", show=lambda s: s["texts"])
    time.sleep(3)
    st = app.do("shot steward-stopped")
    c(len(replies(st)) == had + 1 and drawn(app.picture("steward-stopped")), "停下时说到一半的话不写成回复（steward-stopped.png）")

    # What it looked at is counted under the answer, to open; what it did not get done is said there.
    had = len(messages(app.do()))
    tell(app, "看看进展，再加个进度条", call("status", {}), call("status", {"id": work["id"]}), call("dispatch", {"project": "没有的项目", "goal": "给导出加进度条"}))
    st = app.until(lambda s: "看进展 2 次" in s["clickable"] and len(messages(s)) >= had + 2 and not s["stewardWorking"], "回答下面写着看了几次进展", show=lambda s: s["clickable"])
    c(any("没有派出「给导出加进度条」" in t for t in st["texts"]), "没派出去的写成一行")
    st = app.do("shot steward-calls", "click 看进展 2 次", "appearance dark", "shot steward-calls-dark", "appearance light")
    c("看进展" in st["texts"] and all(drawn(app.picture(p)) for p in ("steward-calls", "steward-calls-dark")), "点开列出看了什么，浅色和深色（steward-calls.png、steward-calls-dark.png）")
    app.until(lambda s: s["screen"] == f"solo:{work['id']}", "点名字打开那个对话", f"click 打开「{work['title']}」")
    st = app.until(lambda s: any(t.startswith("管家派给") for t in s["texts"]) and any(t.startswith("管家告诉") for t in s["texts"]), "派出和补充的话写着是管家说的", show=lambda s: s["texts"])
    # Its own bubbles only: the stand-in repeats all it was sent.
    seen = ctx.api("GET", f"/api/solos/{work['id']}/view?lang=zh")
    drawn_lines = [seen["lines"][str(r["seq"])] for r in seen["sessions"]["member:lead"]["rows"] if str(r.get("seq")) in seen["lines"]]
    told = [b["text"] for e in drawn_lines if e["kind"] == "bubbles" for b in e["items"] if b["by"]]
    c("你的原话" in st["texts"] and told[:2] == ["[ask-diff] 把依赖升到最新", "写明升级了什么"], f"你的原话另起一段，不露出写给 Agent 的说明（{told}）")
    app.do("shot steward-said", "appearance dark", "shot steward-said-dark", "appearance light")
    c(drawn(app.picture("steward-said")) and drawn(app.picture("steward-said-dark")), "管家派出的那段话，浅色和深色（steward-said.png、steward-said-dark.png）")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，执行中没有出错（{st['unknown']} {st['problems']}）")


@scenario("steward-briefs")
def steward_briefs(ctx, c):
    """管家的简报：没有信息源时不能写；收过一个文件夹后现在写一份，正文、收进了多少、记了几条跟进和服务端一致；对话里的那一行和「记录」都能点开它；每天几点写能改，关掉再打开还是原来的时间；Wiki 的变化收成一行；就这份问它只放进输入框；删除前先问，删掉后「记录」里还记着"""
    server = begin(ctx)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    app.until(lambda s: "简报" in s["clickable"], "管家页", "open steward")
    st = app.do("click 简报")
    c(st["stewardTab"] == "briefs" and st["steward"]["noBrief"] in st["texts"] and "现在写一份" not in st["clickable"], f"没有信息源时说还没有简报，不能写（{st['steward']['noBrief']}）")
    app.do("appearance light", "shot steward-no-brief")
    folder = ctx.path("笔记")
    with open(os.path.join(folder, "周会.md"), "w", encoding="utf-8") as f:
        f.write("我答应王总周五前把报表发给他。\n")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    ctx.api("POST", "/api/steward/collect", timeout=120)
    app.until(lambda s: "现在写一份" in s["clickable"], "有了信息源，能写了")
    app.do("click 现在写一份")
    st = app.until(lambda s: s["steward"]["brief"] and "就这份问它" in s["clickable"] and "现在写一份" in s["clickable"], "写好了一份")
    b = st["steward"]["brief"]
    c(b == server.view()["brief"] and b["text"].startswith("今日简报：") and {b["meta"], b["result"], *b["after"]} <= set(st["texts"]) and b["title"] not in st["texts"], f"简报和服务端一致，不另写一遍标题，写着收进了什么、记了什么（{b['meta']}；{b['result']}）")
    app.do("shot steward-brief", "appearance dark", "shot steward-brief-dark", "appearance light")
    c(drawn(app.picture("steward-brief")) and drawn(app.picture("steward-brief-dark")), "一份简报，浅色和深色（steward-brief.png、steward-brief-dark.png）")

    # From the conversation's line and from what it did.
    app.do("steward-tab today")
    app.until(lambda s: "查看：写了今天的简报" in s["clickable"], "对话里有一行「写了今天的简报」")
    st = app.do("click 查看：写了今天的简报")
    c(st["stewardTab"] == "briefs", "点开就是这份简报")
    app.do("steward-tab activity")
    app.until(lambda s: "看：写了今天的简报" in s["clickable"], "「记录」里有写简报这一行")
    st = app.do("click 看：写了今天的简报")
    c(st["stewardTab"] == "briefs" and b["meta"] in st["texts"], "从「记录」也能点开")

    if b["changesLine"]:
        line = b["changes"][0]["line"]
        c(line not in st["texts"], "Wiki 的变化收着")
        st = app.do(f"click {b['changesLine']}")
        c(line in st["texts"], f"「{b['changesLine']}」点开才列出来")

    # When it is written each day. Today's is there, so turning it on writes no other.
    daily = lambda s: s["steward"]["briefRows"][0]
    c(not daily(st)["on"], "一开始关着")
    was = st["steward"]["setup"]["briefAt"]
    st = app.until(lambda s: daily(s)["on"], "打开每天写", "click 按时写「每日简报」")
    c(daily(st)["when"] in st["texts"] and was in daily(st)["when"], f"写着每天几点（{daily(st)['when']}）")
    app.do("click 什么时候写，还发到哪里")
    st = app.until(lambda s: "每天几点写" in s["texts"] and any("按 Janus 的时区" in t for t in s["texts"]), "打开时间和去向")
    to = st["steward"]["setup"]["briefTo"][0]
    c("也发到聊天渠道" in st["texts"] and "也发到聊天渠道" not in st["clickable"] and not to["enabled"] and to["note"] in st["texts"], f"一个聊天渠道都没连时不能选发过去，写明去哪里连（{to['note']}）")
    st = app.do("shot-screen steward-brief-time")
    c(st["focused"] == "时", f"打开后键盘就在几点上（{st['focused']}）")
    app.do("key down", "click 保存")
    at = f"{int(was[:2]) + 1:02}{was[2:]}"
    st = app.until(lambda s: s["steward"]["setup"]["briefAt"] == at, f"改成 {at}")
    c(server.view()["setup"]["briefAt"] == at and at in daily(st)["when"] and "每天几点写" not in st["texts"], "服务端存下了，页面跟着改，面板收起")
    st = app.until(lambda s: not daily(s)["on"], "关掉了每天写", "click 按时写「每日简报」")
    c(st["steward"]["setup"]["briefAt"] == at and "已暂停" in daily(st)["line"], f"关着时还记着时间（{daily(st)['line']}）")

    st = app.do("click 就这份问它")
    c(st["stewardDraft"] == f"关于{b['title']}：" and len(st["steward"]["messages"]) == 1, "「就这份问它」只放进输入框")
    st = app.do("steward-draft ", "answer no", "click 删除")
    c(st["asked"]["title"] == f"删除「{b['title']}」？" and st["steward"]["briefs"], "删除之前先问，不同意就不删")
    app.do("answer yes", "click 删除", "answer no")
    st = app.until(lambda s: not s["steward"]["briefs"], "删掉了")
    wrote = next(r for r in rows(server.view()) if r["kind"] == "简报")
    c(server.view()["brief"] is None and wrote["action"] is None and st["steward"]["noBrief"] in st["texts"], f"服务端没有了，「记录」里还记着（{wrote['line']}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-health", beside=True)
def steward_health(ctx, c):
    """管家知道 Janus 自身的状况：都正常时什么也不说；额度用到 92% 时对话里说一次快用完了，写明还剩多少、何时重置；Agent 在对话里被拒绝登录后，「设置 › Agent」写着「登录失效」和处理办法，管家用同样的话说一次；问起来，概况里逐项写着；重新答上之后设置恢复"""
    # Its look at how Janus is, each minute, is every 2 seconds here.
    server = begin(ctx, JANUS_STEWARD_TICK_MS="2000")
    set_up(ctx)
    ctx.hire()

    def quota(percent):
        resets = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 3 * 3600))
        meter = {"meterId": "five_hour", "label": "5-hour limit", "usedPercent": percent, "window": "PT5H", "resetsAt": resets,
                 "status": "warning" if percent >= 90 else "ok"}  # Claude Code's own word goes before the percent.
        ctx.fake.touch("quota-status.json", json.dumps({"fake": {"report": {"pools": [{"poolId": "plan", "label": "Plan usage", "state": "available", "meters": [meter]}]}}}))

    quota(40)
    ctx.checked()
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "第一句"})["id"]
    events = lambda: ctx.api("GET", ctx.at(talk))["events"]  # noqa: E731
    answered = lambda text: wait(lambda: any(e["type"] == "member.message" and f"回复：{text}" in e["text"] for e in events()), f"对话回复「{text}」", 60)  # noqa: E731
    say = lambda text: ctx.api("POST", f"{ctx.at(talk)}/actions", {"type": "message", "member": "lead", "text": text})  # noqa: E731
    trouble = lambda view: [m["text"] for m in view["messages"] if m["kind"] == "trouble"]  # noqa: E731
    card = lambda: ctx.api("GET", "/api/setup?lang=zh")["agents"][0]  # noqa: E731
    answered("第一句")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "open steward")

    def told(n, what):
        """The page has `n` lines on Janus itself, as the service gives them; two more looks add none."""
        app.until(lambda s: len(trouble(s["steward"])) == n and all(any(line in t for t in s["texts"]) for line in trouble(s["steward"])), what)
        time.sleep(5)
        lines = trouble(server.view())
        c(len(lines) == n, f"{what}，只说一次（{lines[-1] if lines else '什么也没说'}）")
        return lines

    told(0, "都正常时什么也不说")
    quota(92)
    say("第二句")
    answered("第二句")
    low = told(1, "用到 92% 时说快用完了")[0]
    c(low.startswith("Claude Code 的额度快用完了：5 小时还剩 8%，") and "重置" in low, f"写明是谁的、还剩多少、何时重置（{low}）")

    expired = os.path.join(ctx.fake.dir, "signed-out-fake")
    ctx.fake.touch("signed-out-fake")
    say("第三句")
    wait(lambda: card()["pill"]["text"] == "登录失效", "服务端记下登录失效", 60)
    problem = card()["problem"]
    line = told(2, "登录失效时说")[1]
    c(problem["title"] in line and problem["fix"] in line, f"和设置页说的一样（{line}）")
    app.do("shot steward-health", "appearance dark", "shot steward-health-dark", "appearance light")
    c(drawn(app.picture("steward-health")) and drawn(app.picture("steward-health-dark")), "对话里的两条提醒，浅色和深色（steward-health.png、steward-health-dark.png）")
    tell(app, "Janus 现在正常吗", call("status", {}))
    st = app.until(lambda s: s["steward"]["messages"][-1]["kind"] == "reply" and "Janus 自身" in s["steward"]["messages"][-1]["text"] and not s["stewardWorking"], "问起来能答")
    seen = said(st)[-1]
    c("- Agent Claude Code · 登录失效" in seen and "- 微信 · 没有连接" in seen and "e2e-token" not in seen, f"概况里逐项写着，没有密钥（{seen[-200:]}）")
    app.until(lambda s: "登录失效" in s["texts"], "设置里那一行写着登录失效", "open settings:agents")
    app.do("click Claude Code")
    app.until(lambda s: any(problem["title"] in t for t in s["texts"]), "点开那一行是原因")
    app.do("shot agent-signed-out")
    c(drawn(app.picture("agent-signed-out")), "设置里的「登录失效」（agent-signed-out.png）")
    os.remove(expired)
    say("第四句")
    answered("第四句")
    app.until(lambda s: "登录失效" not in s["texts"], "重新答上后设置里不再写登录失效")
    c(not card().get("problem") and len(trouble(server.view())) == 2, "好了不另外说")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-wechat", menus=True)
def steward_wechat(ctx, c):
    """管家接微信：管家页的「连接聊天渠道」带到「设置 › 管家」的那一节，先写明经过微信的服务器才连；画出二维码，手机要数字时在这里输入，输错一次重输，数字不进驱动的状态；连上后手机上发来的话进对话、标着「微信」，回答写「已发回微信」；写好的简报也发过去；失效时顶栏和设置都写着；断开前先问，断开后凭据删掉"""
    ilink = ILink()
    try:
        connected(ctx, c, ilink)
    finally:
        ilink.server.shutdown()


def connected(ctx, c, ilink):
    begin(ctx, JANUS_WECHAT_URL=ilink.url)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    phone = lambda s: next(r for r in s["steward"]["channels"]["rows"] if r["id"] == "wechat")
    app.until(lambda s: "连接聊天渠道" in s["clickable"], "管家页的顶栏能连聊天渠道", "open steward")
    app.do("appearance light", "click 连接聊天渠道")
    app.until(lambda s: s["settingsTab"] == "steward" and "连接微信" in s["clickable"], "带到「设置 › 管家」的聊天渠道一节")
    app.do("click 连接微信")
    st = app.until(lambda s: "我知道了，连接微信" in s["clickable"], "点了「连接」，写着连接之前要知道的")
    c(set(phone(st)["intro"]) <= set(st["texts"]) and any("微信的服务器" in line for line in phone(st)["intro"]), "连接之前写明会经过微信的服务器")
    app.do("shot steward-wechat-off", "click 我知道了，连接微信")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["qr"] and "取消" in s["clickable"], "取到二维码")
    c(set(phone(st)["binding"]["steps"]) <= set(st["texts"]), "写着扫码之后的几步")
    app.do("shot steward-wechat-scan", "appearance dark", "shot steward-wechat-scan-dark", "appearance light")
    c(drawn(app.picture("steward-wechat-scan")) and drawn(app.picture("steward-wechat-scan-dark")), "二维码，浅色和深色（steward-wechat-scan.png、steward-wechat-scan-dark.png）")

    ilink.then(statuses=[{"status": "scaned"}, {"status": "need_verifycode"}])
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["step"] == "code" and phone(s)["binding"]["codeHint"] in s["texts"], "手机要数字，换成输入框")
    c("提交" not in st["clickable"], "没填数字时不能提交")
    ilink.then(statuses=[{"status": "need_verifycode"}])
    st = app.do("fill 数字 135790")
    c("提交" in st["clickable"] and "135790" not in json.dumps(st), "数字在密码框里，不进驱动的状态")
    app.do("click 提交")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["wrong"] and "数字不对，重新输入。" in s["texts"] and "提交" not in s["clickable"], "数字不对，框空了，重新输入")
    app.do("shot steward-wechat-number")
    ilink.then(statuses=[{"status": "scaned"}, {"status": "confirmed", "bot_token": "bt-e2e-secret", "ilink_bot_id": "bot-e2e", "baseurl": ilink.url, "ilink_user_id": "me@im.wechat"}])
    app.do("fill 数字 246810", "click 提交")
    st = app.until(lambda s: phone(s)["state"] == "connected" and "断开" in s["clickable"], "连上了")
    c(any("verify_code=246810" in p for p in ilink.polls) and {phone(st)["title"], phone(st)["line"]} <= set(st["texts"]), f"数字交给了微信，一行写着已连接和回复期限（{phone(st)['line']}）")
    app.do("shot steward-wechat-connected")

    # What is said on the phone, and the brief.
    ilink.then(updates=[{"ret": 0, "get_updates_buf": "c1", "msgs": [message(1001, "stranger@im.wechat", "我是陌生人", "ctx-x"), message(1002, "me@im.wechat", "今天有什么要做的", "ctx-me")]}])
    app.do("back", "open steward")
    st = app.until(lambda s: len(s["steward"]["messages"]) == 2 and s["steward"]["messages"][1]["delivery"] and "已发回微信" in s["texts"], "手机上说的话和回答都在对话里", timeout=120)
    c(said(st) == ["今天有什么要做的", "收到"] and "来自微信" in st["texts"] and "微信 · 已连接" in st["clickable"], "只有自己说的进了对话，标着来自微信；顶栏写着已连接")
    app.do("shot steward-wechat-chat")
    folder = ctx.path("笔记")
    with open(os.path.join(folder, "周会.md"), "w", encoding="utf-8") as f:
        f.write("周五下午评审。\n")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    # So late that none is written by itself meanwhile.
    ctx.api("PUT", "/api/steward/settings", {"briefOn": True, "briefAt": "23:59"})
    app.do("click 简报")
    app.until(lambda s: "什么时候写，还发到哪里" in s["clickable"], "每天写")
    app.do("click 什么时候写，还发到哪里", "click 也发到微信", "click 保存")
    app.until(lambda s: s["steward"]["setup"]["briefTo"][0]["on"], "选了也发到微信")
    app.until(lambda s: "现在写一份" in s["clickable"], "能写了")
    app.do("click 现在写一份")
    st = app.until(lambda s: s["steward"]["brief"] and "发到微信" in s["steward"]["brief"]["meta"] and s["steward"]["brief"]["meta"] in s["texts"], "简报发到了微信", timeout=120)
    c("没" not in st["steward"]["brief"]["meta"], f"简报上面写着（{st['steward']['brief']['meta']}）")

    # No longer good, then let go.
    ilink.then(updates=[{"ret": -14, "errcode": -14, "errmsg": "session timeout"}])
    app.until(lambda s: phone(s)["state"] == "lapsed" and "微信 · 连接失效" in s["clickable"], "失效了，顶栏写着", timeout=60)
    app.do("click 微信 · 连接失效")
    st = app.until(lambda s: {"重新连接", "断开"} <= set(s["clickable"]), "设置里能重新连接，也能断开")
    c({phone(st)["problem"]["title"], phone(st)["problem"]["fix"], phone(st)["line"]} <= set(st["texts"]), "写着为什么失效、接下来怎样")
    st = app.do("shot steward-wechat-lapsed", "answer no", "click 断开")
    c(st["asked"]["title"] == phone(st)["confirm"]["title"] and phone(st)["state"] == "lapsed", "断开之前先问，不同意就不断")
    app.do("answer yes", "click 断开", "answer no")
    st = app.until(lambda s: phone(s)["state"] == "off" and "连接微信" in s["clickable"], "断开了")
    c(not os.path.exists(os.path.join(ctx.home, "data", "secrets", "steward", "wechat.json")) and wait(lambda: "notifystop" in ilink.notices, "告诉微信停下", 30), "凭据删掉了，也告诉了微信")
    leaks = [name for name, text in everything_written(ctx) if b"bt-e2e-secret" in text or b"246810" in text or b"135790" in text]
    c(not leaks, f"凭据和数字没有出现在日志和驱动写的状态里（{leaks}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-telegram", menus=True)
def steward_telegram(ctx, c):
    """管家接 Telegram：「设置 › 管家」的聊天渠道里先写明经过 Telegram 的服务器、不是端到端加密，写着怎样拿令牌，没填令牌不能连；令牌不对就说不对，填过的还在；画出二维码，手机上点了「开始」后写出是哪个账号，确认才连上；自己说的话进对话、标着 Telegram，别人的不进；发来的文件和要来的文件都写在消息下面，写着发到了哪里，点名字在文件资源管理器里显示；令牌被撤销时写着怎样重新连；断开后凭据删掉，令牌不在日志和驱动写的状态里"""
    bot = Telegram()
    try:
        telegram_connected(ctx, c, bot)
    finally:
        bot.server.shutdown()


def telegram_connected(ctx, c, bot):
    begin(ctx, JANUS_TELEGRAM_URL=bot.url)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    phone = lambda s: next(r for r in s["steward"]["channels"]["rows"] if r["id"] == "telegram")
    app.until(lambda s: "连接聊天渠道" in s["clickable"], "管家页的顶栏能连聊天渠道", "open steward")
    app.do("appearance light", "click 连接聊天渠道")
    app.until(lambda s: s["settingsTab"] == "steward" and "Telegram" in s["clickable"], "带到「设置 › 管家」的聊天渠道一节")
    app.until(lambda s: "连接 Telegram" in s["clickable"] and "连接微信" not in s["clickable"], "点标签换到 Telegram", "click Telegram")
    app.do("click 连接 Telegram")
    st = app.until(lambda s: phone(s)["ways"][0]["guide"][0] in s["texts"], "点了「连接 Telegram」，写着连接之前要知道的和怎样拿令牌")
    way = phone(st)["ways"][0]
    c(set(phone(st)["intro"]) <= set(st["texts"]) and "不是端到端加密" in phone(st)["intro"][0] and set(way["guide"]) <= set(st["texts"]), "写明会经过 Telegram 的服务器、不是端到端加密，写着拿令牌的步骤")
    c(way["button"] not in st["clickable"], "没填令牌时不能连")
    app.do("shot steward-telegram-off", "appearance dark", "shot steward-telegram-off-dark", "appearance light")
    c(drawn(app.picture("steward-telegram-off")) and drawn(app.picture("steward-telegram-off-dark")), "要知道的几句、步骤和令牌框，浅色和深色（steward-telegram-off.png、steward-telegram-off-dark.png）")

    label = way["inputs"][0]["label"]
    st = app.do(f"fill {label} 123:half-way", "click 微信")
    c("连接微信" in st["clickable"] and way["button"] not in st["clickable"] and way["guide"][0] not in st["texts"], "换到微信，只看得到微信的")
    st = app.do("click Telegram")
    c(way["button"] in st["clickable"] and way["guide"][0] in st["texts"], "换回来，步骤还展开着，填了的还在，能接着连")
    app.do(f"fill {label} 123:not-a-token", f"click {way['button']}")
    st = app.until(lambda s: phone(s)["problem"] and way["button"] in s["clickable"], "令牌不对，还能改了再连")
    c("令牌不对" in json.dumps(phone(st)["problem"], ensure_ascii=False) and not bot.calls, "写着令牌不对，不像令牌的没有发出去")
    app.do(f"fill {label} {TOKEN}", f"click {way['button']}")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["qr"] and "取消" in s["clickable"], "取到二维码")
    c(phone(st)["binding"]["link"]["label"] in st["clickable"] and set(phone(st)["binding"]["steps"]) <= set(st["texts"]), "画出二维码和链接，写着接下来的几步")
    app.do("shot steward-telegram-scan")
    bot.says("/start " + phone(st)["binding"]["qr"].split("start=")[1])
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["who"] and phone(s)["binding"]["who"]["confirm"] in s["clickable"], "写出点了「开始」的账号，等用户确认")
    c("连到小明（@ming）？" in st["texts"], "写着是哪个账号")
    app.do("shot steward-telegram-confirm", f"click {phone(st)['binding']['who']['confirm']}")
    st = app.until(lambda s: phone(s)["state"] == "connected" and "断开" in s["clickable"], "连上了")
    c({phone(st)["title"], phone(st)["line"]} <= set(st["texts"]) and "只认你的账号小明（@ming）" in phone(st)["line"], f"一行写着机器人和只认哪个账号（{phone(st)['line']}）")
    app.do("shot steward-telegram-connected", "appearance dark", "shot steward-telegram-connected-dark", "appearance light")

    bot.says("我是陌生人", STRANGER)
    bot.says("今天有什么要做的")
    app.do("back", "open steward")
    st = app.until(lambda s: len(s["steward"]["messages"]) == 2 and "已发回 Telegram" in s["texts"], "手机上说的话和回答都在对话里", timeout=120)
    c(said(st) == ["今天有什么要做的", "收到"] and "Telegram · 已连接" in st["clickable"], "只有自己说的进了对话；顶栏写着已连接")
    app.do("shot steward-telegram-chat")

    report = os.path.join(ctx.path("host"), "季度 报告.pdf")
    with open(report, "wb") as f:
        f.write(b"%PDF-1.7\r\n" + bytes(range(256)) * 400)
    bot.says("看看合同，把报告发我\n" + "call send_file " + json.dumps({"path": report}, ensure_ascii=False), file=("合同.txt", "甲方：上海".encode()))
    st = app.until(lambda s: {"合同.txt", "季度 报告.pdf"} <= set(s["clickable"]) and "已发到 Telegram" in s["texts"], "发来的和要来的文件都在消息下面", timeout=120)
    with open(report, "rb") as f:
        c([g[1:] for g in bot.given] == [("季度 报告.pdf", f.read())], "文件原样发到了 Telegram")
    st = app.do("shot steward-telegram-files", "click 季度 报告.pdf")
    # Where the temporary folder is given by its short name (`RUNNER~1`), the service has the file by its long one.
    c(len(st["revealed"]) == 1 and same_path(st["revealed"][0], report), f"点名字在文件资源管理器里显示（{st['revealed']}）")

    bot.revoked = True
    app.until(lambda s: phone(s)["state"] == "lapsed" and "Telegram · 连接失效" in s["clickable"], "失效了，顶栏写着", timeout=60)
    app.do("click Telegram · 连接失效")
    st = app.until(lambda s: {"重新连接", "断开"} <= set(s["clickable"]), "设置里能重新连接，也能断开")
    c(phone(st)["problem"]["fix"] in st["texts"] and "@BotFather" in phone(st)["problem"]["fix"], "写着到哪里拿新的令牌")
    app.do("shot steward-telegram-lapsed", "answer yes", "click 断开", "answer no")
    app.until(lambda s: phone(s)["state"] == "off" and "连接 Telegram" in s["clickable"], "断开了")
    c(not os.path.exists(os.path.join(ctx.home, "data", "secrets", "steward", "telegram.json")), "凭据删掉了")
    leaks = [name for name, text in everything_written(ctx) if SECRET.encode() in text]
    c(not leaks, f"令牌没有出现在日志和驱动写的状态里（{leaks}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-feishu", menus=True)
def steward_feishu(ctx, c):
    """管家接飞书：「设置 › 管家」的聊天渠道里先写明经过飞书的服务器、公司管理员可能看得到；画出二维码，扫码后连上，写着机器人的名字；自己单独说的话进对话、标着「飞书」，群里的和别人的不进；应用停用时写着去哪里看，恢复后自己接着连；断开后凭据删掉；也能手填 App ID 和 App Secret，没填全不能连，把写着的数字发给机器人的人才是本人；App Secret 和票据不在日志和驱动写的状态里"""
    f = Feishu()
    try:
        feishu_connected(ctx, c, f)
    finally:
        f.server.shutdown()


def feishu_connected(ctx, c, f):
    begin(ctx, JANUS_FEISHU_URL=f.url)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    phone = lambda s: next(r for r in s["steward"]["channels"]["rows"] if r["id"] == "feishu")  # noqa: E731

    def both(name, what):
        app.do("appearance light", f"shot {name}", "appearance dark", f"shot {name}-dark", "appearance light")
        c(drawn(app.picture(name)) and drawn(app.picture(f"{name}-dark")), f"{what}，浅色和深色（{name}.png、{name}-dark.png）")

    app.until(lambda s: "连接聊天渠道" in s["clickable"], "管家页的顶栏能连聊天渠道", "open steward")
    app.do("click 连接聊天渠道")
    app.until(lambda s: s["settingsTab"] == "steward" and "飞书" in s["clickable"], "带到「设置 › 管家」的聊天渠道一节")
    app.until(lambda s: "连接飞书" in s["clickable"] and "连接微信" not in s["clickable"], "点标签换到飞书", "click 飞书")
    app.do("click 连接飞书")
    st = app.until(lambda s: phone(s)["ways"][0]["button"] in s["clickable"], "点了「连接飞书」，写着连接之前要知道的")
    scan, by_hand = phone(st)["ways"]
    c(set(phone(st)["intro"]) <= set(st["texts"]) and any("飞书的服务器" in line and "管理员也可能看得到" in line for line in phone(st)["intro"]), "写明会经过飞书的服务器，公司管理员可能看得到")
    c(by_hand["name"] in st["clickable"], "能换成手填的连法")
    both("steward-feishu-off", "连接之前要知道的几句和两种连法")

    app.do(f"click {scan['button']}")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["qr"] and "取消" in s["clickable"], "取到二维码")
    c(phone(st)["binding"]["qr"].startswith(f"{f.url}/page/launcher?user_code=JANUS-E2E") and set(phone(st)["binding"]["steps"]) <= set(st["texts"]), "画出服务给的二维码，写着接下来的几步")
    both("steward-feishu-scan", "二维码和接下来的几步")
    f.registers.append(made())
    st = app.until(lambda s: phone(s)["state"] == "connected" and "断开" in s["clickable"], "扫码后连上了", timeout=60)
    wait(lambda: f.conn and f.sent, "连上飞书，机器人先打招呼", 30)
    c(phone(st)["title"] == "已连接 · Janus 管家" and phone(st)["title"] in st["texts"], "写着机器人的名字")
    both("steward-feishu-connected", "已连接的一节")

    f.hand("e1", in_feishu("om_1", "ou_x", "我是陌生人"))
    f.hand("e2", in_feishu("om_2", "ou_me", "群里的话", chat="group"))
    f.hand("e3", in_feishu("om_3", "ou_me", "今天有什么要做的"))
    app.do("back", "open steward")
    st = app.until(lambda s: len(s["steward"]["messages"]) == 2 and "已发回飞书" in s["texts"], "手机上说的话和回答都在对话里", timeout=120)
    c(said(st) == ["今天有什么要做的", "收到"] and "飞书 · 已连接" in st["clickable"], "只有自己单独说的进了对话；顶栏写着已连接")
    both("steward-feishu-chat", "对话里从飞书来的话和回答")

    # Turned off on the open platform: it says where to look, and comes back by itself.
    f.off = 10014
    f.cut()
    app.do("click 飞书 · 已连接")
    st = app.until(lambda s: phone(s)["problem"], "应用停用了，写着", timeout=60)
    c("是不是停用了" in json.dumps(phone(st)["problem"], ensure_ascii=False) and "重新连接" not in st["clickable"], "写着去开放平台看什么；它自己会再连，没有要点的")
    both("steward-feishu-off-there", "应用停用时要做的")
    f.off = None
    app.until(lambda s: phone(s)["state"] == "connected" and not phone(s)["problem"], "恢复后自己连上", timeout=60)
    app.do("answer yes", "click 断开", "answer no")
    app.until(lambda s: phone(s)["state"] == "off" and "连接飞书" in s["clickable"], "断开了")
    secret = os.path.join(ctx.home, "data", "secrets", "steward", "feishu.json")
    c(not os.path.exists(secret), "凭据删掉了")
    wait(lambda: f.conn is None, "长连接关了", 20)

    # An app of theirs, filled in: whoever sends the number is the person.
    app.do("click 连接飞书", f"click {by_hand['name']}")
    st = app.until(lambda s: set(by_hand["guide"]) <= set(s["texts"]), "换成手填，写着要做的几步")
    c(by_hand["button"] not in st["clickable"], "没填时不能连")
    _, app_id, app_secret = [i["label"] for i in by_hand["inputs"]]
    c(by_hand["button"] not in app.do(f"fill {app_id} cli_e2e")["clickable"], "只填了 App ID 也不能连")
    app.do(f"bring {scan['name']}")
    both("steward-feishu-by-hand", "手填的几步和输入框")
    app.do(f"fill {app_secret} {APP_SECRET}", f"click {by_hand['button']}")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["say"] and phone(s)["binding"]["say"]["text"] in s["texts"], "写着要发给机器人的数字", timeout=60)
    both("steward-feishu-number", "要发给机器人的数字")
    wait(lambda: f.conn, "等数字的长连接", 20)
    number, greeted = phone(st)["binding"]["say"]["text"], len(f.sent)
    f.hand("n1", in_feishu("om_n1", "ou_x", "你好"))
    f.hand("n2", in_feishu("om_n2", "ou_me", number))
    app.until(lambda s: phone(s)["state"] == "connected", "认出本人，连上了", timeout=60)
    wait(lambda: len(f.sent) > greeted, "打招呼", 20)
    c(f.sent[-1]["receive_id"] == "ou_me" and os.path.exists(secret), "发来数字的人就是本人")

    # No longer known there: connected again by either way, with no need to disconnect first.
    f.off = 20002
    f.cut()
    app.until(lambda s: phone(s)["state"] == "lapsed" and "重新连接" in s["clickable"], "失效了，能重新连接", timeout=60)
    app.do("click 重新连接")
    st = app.until(lambda s: {scan["button"], by_hand["name"]} <= set(s["clickable"]), "点「重新连接」先列出两种连法")
    c(phone(st)["state"] == "lapsed" and "断开" in st["clickable"], "还没开始扫码，也不用先断开")
    both("steward-feishu-again", "失效后点了「重新连接」，列着两种连法")
    f.off = None
    app.do(f"click {by_hand['name']}", f"fill {app_id} cli_e2e", f"fill {app_secret} {APP_SECRET}", f"click {by_hand['button']}")
    st = app.until(lambda s: phone(s)["binding"] and phone(s)["binding"]["say"], "写着要发给机器人的数字", timeout=60)
    wait(lambda: f.conn, "等数字的长连接", 20)
    f.hand("n3", in_feishu("om_n3", "ou_me", phone(st)["binding"]["say"]["text"]))
    app.until(lambda s: phone(s)["state"] == "connected" and not phone(s)["problem"], "手填的应用重新连上了", timeout=60)
    leaks = [name for name, text in everything_written(ctx) if APP_SECRET.encode() in text or TICKET.encode() in text]
    c(not leaks, f"App Secret 和票据没有出现在日志和驱动写的状态里（{leaks}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-channels")
def steward_channels(ctx, c):
    """「设置 › 管家」的聊天渠道一个渠道一个标签：三个都连着时按微信、飞书、Telegram 的顺序，先停在第一个，点标签换着看，每个只有自己的一行；飞书要处理时先停在飞书，标签带着说明；人选过之后，别的渠道出了事也不自己跳走；断开一个后能展开连接的步骤，深色也画得出来"""
    bot, ilink, f = Telegram(), ILink(), Feishu()
    try:
        begin(ctx, JANUS_TELEGRAM_URL=bot.url, JANUS_WECHAT_URL=ilink.url, JANUS_FEISHU_URL=f.url)
        set_up(ctx)
        connect_all(ctx.api, bot, ilink, f)
        in_tabs(ctx, c, f)
    finally:
        for s in (bot, ilink, f):
            s.server.shutdown()


def in_tabs(ctx, c, f):
    app = ctx.open()
    app.ready()
    row = lambda s, kind: next(r for r in s["steward"]["channels"]["rows"] if r["id"] == kind)  # noqa: E731
    kinds = {"wechat": "微信", "feishu": "飞书", "telegram": "Telegram"}

    def both(name, what):
        app.do("appearance light", f"shot {name}", "appearance dark", f"shot {name}-dark", "appearance light")
        c(drawn(app.picture(name)) and drawn(app.picture(f"{name}-dark")), f"{what}，浅色和深色（{name}.png、{name}-dark.png）")

    def alone(s, kind):
        """The line of `kind` is there, and no other's."""
        return all((row(s, k)["line"] in s["texts"]) == (k == kind) for k in kinds)

    app.until(lambda s: "3 个聊天渠道已连接" in s["clickable"], "顶栏写着三个都连着", "open steward", timeout=60)
    app.do("click 3 个聊天渠道已连接")
    st = app.until(lambda s: s["settingsTab"] == "steward" and alone(s, "wechat"), "三个都连着，先停在微信", timeout=60)
    shown = st["steward"]["channels"]
    c([t for t in st["texts"] if t in kinds.values()][:3] == list(kinds.values()) and set(kinds.values()) <= set(st["clickable"]) and shown["line"] in st["texts"],
      "三个标签都在，按微信、飞书、Telegram 的顺序，标题下写一遍和这里是同一段对话")
    both("steward-channels-all", "三个都连着")
    for kind, name in list(kinds.items())[1:]:
        app.until(lambda s: alone(s, kind), f"换到{name}，只有它的一行", f"click {name}")

    # Trouble elsewhere takes nobody away from the one they picked; come to again, it is the one in sight.
    f.off = 10014
    f.cut()
    st = app.until(lambda s: row(s, "feishu")["problem"], "飞书应用停用了", timeout=60)
    c(alone(st, "telegram"), "选着 Telegram 时飞书出了事，还停在 Telegram")
    app.until(lambda s: "飞书 · 暂时收不到消息" in s["clickable"], "顶栏写着飞书收不到消息", "back", "open steward", timeout=60)
    app.do("click 飞书 · 暂时收不到消息")
    st = app.until(lambda s: row(s, "feishu")["problem"] and row(s, "feishu")["problem"]["title"] in s["texts"] and alone(s, "feishu"), "再来时先停在飞书", timeout=60)
    c(row(st, "feishu")["mark"] == {"tone": "amber", "label": "要处理"}, "飞书的标签写着要处理")
    both("steward-channels-amiss", "飞书要处理")
    f.off = None
    app.until(lambda s: not row(s, "feishu")["problem"], "恢复了", timeout=60)

    app.until(lambda s: alone(s, "telegram"), "换到 Telegram", "click Telegram")
    app.do("answer yes", "click 断开", "answer no")
    app.until(lambda s: row(s, "telegram")["state"] == "off" and "连接 Telegram" in s["clickable"], "断开了 Telegram")
    st = app.do("click 连接 Telegram")
    c(set(row(st, "telegram")["intro"]) <= set(st["texts"]) and row(st, "telegram")["mark"] is None, "步骤在标签下面展开，先写明连接前要知道的")
    both("steward-channels-connecting", "正在连接 Telegram，另外两个连着")
    fits(app, c, "展开着连接步骤的聊天渠道")

    app.quit()
    app = ctx.open(**{"janus.language": "en"})
    app.ready()
    app.until(lambda s: "2 chat apps connected" in s["clickable"], "英文的顶栏", "open steward", timeout=60)
    app.do("click 2 chat apps connected")
    app.until(lambda s: {"WeChat", "Feishu", "Telegram", "Disconnect"} <= set(s["clickable"]), "英文的标签和按钮", timeout=60)
    app.do("size 1024x768", "shot steward-channels-english")
    c(drawn(app.picture("steward-channels-english")), "英文界面、窄窗口（steward-channels-english.png）")
    fits(app, c, "英文的聊天渠道")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-sources", menus=True)
def steward_sources(ctx, c):
    """管家的信息源和收拾文件夹：还没有信息源时对话里指路；加文件夹、加 Agent 会话，关掉、换目录、移除，每一步服务端一致；不出现只有 macOS 才有的来源；文件夹默认只读，选了每周收拾后提方案，去掉一项再执行，移到回收站的能从「记录」里整份撤销；不用了的方案什么都不动"""
    trash = ctx.path("回收站")
    server = begin(ctx, JANUS_TRASH_DIR=trash)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "还没有信息源" in s["texts"] and "去打开" in s["clickable"], "还没有信息源，对话里说去哪里打开", "open steward")
    app.do("appearance light", "shot steward-no-sources", "click 去打开")
    app.until(lambda s: s["stewardTab"] == "sources" and "加一个信息源" in s["clickable"], "打开「信息源」")
    app.do("click 加一个信息源")
    st = app.until(lambda s: "文件夹…" in s["clickable"], "列出能加的")
    c({"Agent 会话", "GitHub", "Gmail", "Notion", "远程 MCP 服务器…"} <= set(st["clickable"]) and not {"系统通知", "日历", "提醒事项", "备忘录"} & set(st["clickable"] + st["texts"]),
      "能加文件夹、Agent 会话、账号和自己的服务器，没有只有 macOS 才有的")
    app.do("shot steward-add-source")

    # A downloads folder: two installers from weeks ago, one from today, two screenshots and a contract.
    folder = ctx.path("下载")
    old = time.time() - 30 * 24 * 3600
    for name, at in (("旧版.dmg", old), ("工具.dmg", old), ("新装的.dmg", None), ("截屏 1.png", old), ("截屏 2.png", old), ("合同.pdf", old)):
        with open(os.path.join(folder, name), "wb") as f:
            f.write(name.encode())
        if at:
            os.utime(f.name, (at, at))
    listing = lambda: sorted(os.listdir(folder))
    before = listing()
    source = lambda s, kind: next(x for x in s["steward"]["sources"] if x["kind"] == kind)
    app.do(f"pick-folder {folder}", "click 文件夹…")
    st = app.until(lambda s: source(s, "folder"), "加上了文件夹")
    f = source(st, "folder")
    name = f["name"]
    st = app.until(lambda s: f"让管家收拾「{name}」" in s["clickable"], "文件夹的一行画出来了")
    c(f["enabled"] and f["tidy"]["every"] == "off" and f"现在收拾「{name}」" not in st["clickable"] and "还没有信息源" not in st["texts"], f"默认只读，不收拾（{f['tidy']['line']}）")

    # A plan: proposed, looked at, run but for one change, undone as a whole.
    app.do(f"click 让管家收拾「{name}」", f"click {next(x['label'] for x in f['tidy']['choices'] if x['every'] == 'weekly')}")
    st = app.until(lambda s: source(s, "folder")["tidy"]["every"] == "weekly" and (s["steward"]["today"]["tidyPlans"] or f"现在收拾「{name}」" in s["clickable"]), "选了每周收拾")
    if not st["steward"]["today"]["tidyPlans"]:
        app.do(f"click 现在收拾「{name}」")
    st = app.until(lambda s: s["steward"]["today"]["tidyPlans"] and f"看收拾方案「{name}」" in s["clickable"], "提了一份方案，文件夹的一行带过去")
    c(listing() == before, "提方案时文件夹里什么都没变")
    app.do("shot steward-sources", f"click 看收拾方案「{name}」")
    plan = st["steward"]["today"]["tidyPlans"][0]
    st = app.until(lambda s: s["stewardTab"] == "today" and "全部执行" in s["clickable"], "方案在「今天」里打开")
    c(all(k in st["texts"] for k in plan["keeps"]) and all(g["name"] in st["texts"] for g in plan["groups"]), f"按类列出，写明不会做的事（{[g['name'] for g in plan['groups']]}）")
    left = next(x["line"] for g in plan["groups"] for x in g["changes"] if x["line"].startswith("截屏 2.png"))
    app.do("click 看每一项「截图」", f"click {left}")
    total = plan["count"]
    st = app.until(lambda s: f"执行选中的 {total - 1} 项" in s["clickable"], "去掉一项，按钮写着剩几项")
    app.do("shot steward-plan", "appearance dark", "shot steward-plan-dark", "appearance light", f"click 执行选中的 {total - 1} 项")
    st = app.until(lambda s: not s["steward"]["today"]["tidyPlans"], "执行完了")
    c(listing() == sorted(["合同.pdf", "截图", "截屏 2.png", "新装的.dmg"]) and os.listdir(os.path.join(folder, "截图")) == ["截屏 1.png"] and sorted(os.listdir(trash)) == sorted(["工具.dmg", "旧版.dmg"]),
      f"旧安装包进了回收站，截图归好了，去掉的那一项没做（{listing()}）")
    app.do("click 记录")
    row = next(r for r in rows(server.view()) if r["action"] == "undo" and "收拾" in r["line"])
    app.until(lambda s: f"{row['undo']['do']}：{row['line']}" in s["clickable"], "「记录」里有这次收拾")
    app.do(f"click {row['undo']['do']}：{row['line']}")
    app.until(lambda s: next(r for r in rows(s["steward"]) if r["id"] == row["id"])["undone"], "整份撤销")
    c(listing() == before and os.listdir(trash) == [], "文件夹回到原样，回收站里的放回了原处")
    app.do("steward-tab sources")
    app.until(lambda s: f"现在收拾「{name}」" in s["clickable"], "回到「信息源」")
    app.do(f"click 现在收拾「{name}」")
    app.until(lambda s: s["steward"]["today"]["tidyPlans"], "又提了一份")
    app.do("steward-tab today", f"click 看方案「{name}」", "click 不用了")
    app.until(lambda s: not s["steward"]["today"]["tidyPlans"], "不用了")
    c(listing() == before, "不用了的方案什么都不动")

    # What was said to Agents: Janus's own and another account's folder.
    app.do("steward-tab sources", "click 加一个信息源")
    app.until(lambda s: "Agent 会话" in s["clickable"], "又列出能加的")
    app.do("click Agent 会话")
    st = app.until(lambda s: source(s, "sessions"), "加上了 Agent 会话")
    said = source(st, "sessions")
    app.do(f"click 读哪些目录，存了什么「{said['name']}」")
    st = app.until(lambda s: "加一个目录…" in s["clickable"], "展开读哪些目录")
    own = next(o for o in said["janus"] if o["on"])
    app.do(f"click 不再读「{own['label']} {own['reads']}」")
    st = app.until(lambda s: f"加回「{own['label']}」" in s["clickable"], "不读 Janus 自己的一种")
    c(not next(o for o in source({"steward": server.view()}, "sessions")["janus"] if o["of"] == own["of"])["on"], "服务端不读它了")
    app.do(f"click 加回「{own['label']}」")
    app.until(lambda s: f"加回「{own['label']}」" not in s["clickable"], "又加回来")
    other = ctx.path(".claude-work")
    os.makedirs(os.path.join(other, "projects"))
    app.do(f"pick-folder {other}", "click 加一个目录…")
    st = app.until(lambda s: len(source(s, "sessions")["records"]) == len(said["records"]) + 1, "加了另一个账号的目录")
    added = source(st, "sessions")["records"][-1]
    c(added["agent"] == "Claude Code", f"服务端认出是谁的（{added['agent']}）")
    app.do("shot steward-records", f"click 读「{name}」")
    st = app.until(lambda s: not source(s, "folder")["enabled"] and f"让管家收拾「{name}」" not in s["clickable"], "关掉一个来源")
    c(not source({"steward": server.view()}, "folder")["enabled"], "服务端也关了")
    st = app.do("answer no", f"click {name}的更多操作", "click 移除…")
    c(st["asked"]["title"] == f"移除「{name}」？" and len(server.view()["sources"]) == 2, "移除之前先问")
    app.do("answer yes", f"click {name}的更多操作", "click 移除…")
    app.until(lambda s: [x["kind"] for x in s["steward"]["sources"]] == ["sessions"], "移除了")
    c(listing() == before, "原来的文件不受影响")
    app.do("size 1024x768", "shot steward-sources-narrow")
    c(all(drawn(app.picture(p)) for p in ("steward-no-sources", "steward-add-source", "steward-sources", "steward-plan", "steward-plan-dark", "steward-records", "steward-sources-narrow")),
      "没有信息源、能加的、信息源、方案（浅色和深色）、读哪些目录、窄窗口（steward-no-sources.png、steward-add-source.png、steward-sources.png、steward-plan.png、steward-plan-dark.png、steward-records.png、steward-sources-narrow.png）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("steward-accounts", menus=True)
def steward_accounts(ctx, c):
    """管家连账号，对着本机的替身：GitHub 在浏览器里授权后回来，想收什么、预览、开始收，中途关上什么都不留；卡片能改多久收一次、想收什么，看跳过的、以后收这类；Gmail 填邮箱和应用专用密码，填错说明原因；自己的服务器只勾得上只读工具，能切到也收；退出登录后卡片说要登录；应用专用密码不出现在状态、日志里，写东西的工具一个都没调"""
    log = os.path.join(ctx.path("connectors"), "servers.log")
    stand_in = subprocess.Popen([sys.executable, os.path.join(ROOT, "backend", "testdata", "fake_connector.py"), log], stdout=subprocess.PIPE, text=True)
    try:
        http, imap = stand_in.stdout.readline().split()
        base = f"http://127.0.0.1:{http}"
        server = begin(ctx, JANUS_CONNECTORS_URL=base, JANUS_MAIL_URL=f"imap://127.0.0.1:{imap}")
        set_up(ctx)
        connecting(ctx, c, server, base)
        with open(log, encoding="utf-8") as f:
            calls = f.read()
        c("create_issue" not in calls and "call github list_notifications" in calls and "imap examine" in calls and "imap refused" not in calls, "只调了只读的工具，邮件服务器只被读")
    finally:
        stand_in.kill()


PASSWORD = "abcd efgh ijkl mnop"


def connecting(ctx, c, server, base):
    app = ctx.open()
    app.ready()
    sheet = lambda pred: lambda s: s["stewardConnect"] is not None and pred(s["stewardConnect"])
    tall = lambda s: next(f["height"] for f in s["fields"] if f["name"] == "想收什么")
    account = lambda s, preset: next(x for x in s["steward"]["sources"] if (x["connector"] or {}).get("preset") == preset)

    def add(entry):
        app.do("click 加一个信息源")
        app.until(lambda s: entry in s["clickable"], "列出能加的")
        app.do(f"click {entry}")

    def sign_in():
        """As the browser does: the stand-in's page approves at once and comes back to Janus."""
        was = len(app.do()["opened"])
        app.do("click 在浏览器里登录 GitHub")
        st = app.until(lambda s: len(s["opened"]) > was, "在浏览器里打开登录页")
        with urllib.request.urlopen(st["opened"][-1], timeout=30) as page:
            page.read()
        return app.until(sheet(lambda s: s["flow"]["signed"] == "done" and s["ready"]), "授权后回来")

    app.do("appearance light", "open steward", "steward-tab sources")
    app.until(lambda s: "加一个信息源" in s["clickable"], "「信息源」")
    add("GitHub")
    st = app.until(sheet(lambda s: s["step"] == "about"), "先说明会读什么")
    c("连接 GitHub" in st["texts"] and "上一步" not in st["clickable"] and any("api.githubcopilot.com" in t for t in st["texts"]), "写明读什么、经过哪里、发给谁")
    app.do("shot steward-connect-about", "click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "login" and not s["busy"]), "到了登录")
    c("下一步" not in st["clickable"], "没登录不能往下走")
    st = app.until(lambda s: s["focused"] == "在浏览器里登录 GitHub", "换了一步，键盘在这一步的按钮上，不在「取消」，也不在后面的页面")
    app.do("shot steward-connect-login")
    st = sign_in()
    flow = st["stewardConnect"]["flow"]["flow"]
    c(st["stewardConnect"]["flow"]["signedLine"] in st["texts"], f"写着登录的账号（{st['stewardConnect']['flow']['signedLine']}）")
    app.do("click 取消")
    app.until(lambda s: s["stewardConnect"] is None, "关上")
    wait(lambda: ctx.api_error("GET", f"/api/steward/connect/{flow}")[0] == 400, "服务端也丢掉了这次连接", 10)
    c(not server.view()["sources"], "中途关上，没有留下信息源")

    add("GitHub")
    app.until(sheet(lambda s: s["step"] == "about"), "再来一次")
    app.do("click 下一步")
    app.until(sheet(lambda s: s["step"] == "login" and not s["busy"]), "到了登录")
    sign_in()
    app.do("click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "want"), "想收什么")
    c(st["stewardConnect"]["want"] == st["stewardConnect"]["flow"]["want"]["default"] != "", "先填着默认的一段话")
    c(90 <= tall(st) <= 140, f"表单里的「想收什么」和里面的几行字一样高（{tall(st)}）")
    app.do("shot steward-connect-want", "click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "preview" and s["preview"]), "预览", timeout=120)
    c("收进 2，跳过 3" in st["stewardConnect"]["preview"]["line"] and st["stewardConnect"]["preview"]["line"] in st["texts"], f"预览写明收进几条、跳过几条（{st['stewardConnect']['preview']['line']}）")
    app.do("shot steward-connect-preview", "click 开始收")
    app.until(lambda s: s["sheet"] is None and account(s, "github"), "连上了，表单关上")
    st = app.until(lambda s: account(s, "github")["connector"]["status"]["kind"] == "ok" and account(s, "github")["connector"]["today"]["skipped"], "收完第一遍", timeout=120)
    hub = account(st, "github")
    name = hub["name"]

    # Its card.
    app.do(f"click 想收什么，收了什么「{name}」")
    app.until(lambda s: f"看跳过的「{name}」" in s["clickable"] and hub["connector"]["today"]["line"] in s["texts"], "展开卡片")
    item = hub["connector"]["recent"][0]
    st = app.do(f"click 原文「{item['title']}」")
    c(st["opened"][-1] == item["link"], f"「原文」打开网页（{item['link']}）")
    app.do(f"click 多久收一次「{name}」", f"click {next(x['label'] for x in hub['connector']['every']['choices'] if x['every'] == '1h')}")
    app.until(lambda s: account(s, "github")["connector"]["every"]["every"] == "1h", "改成每小时收一次")
    c(account({"steward": server.view()}, "github")["connector"]["every"]["every"] == "1h", "服务端存下了")
    app.do("open inbox")
    app.until(lambda s: "想收什么" not in [f["name"] for f in s["fields"]], "离开管家页")
    app.do("open steward", "steward-tab sources")
    st = app.until(lambda s: "想收什么" in [f["name"] for f in s["fields"]], "回来时卡片还展开着")
    c(90 <= tall(st) <= 140, f"回到这一页，「想收什么」还是和里面的几行字一样高（{tall(st)}）")
    app.do(f"click 看跳过的「{name}」")
    skipped = hub["connector"]["today"]["skipped"][0]
    app.until(lambda s: skipped["title"] in s["texts"], "列出跳过的和原因")
    st = app.do()
    c(90 <= tall(st) <= 140, f"「想收什么」和里面的几行字一样高（{tall(st)}）")
    app.do("shot steward-account", f"click {skipped['collectKind']}「{skipped['title']}」")
    st = app.until(lambda s: skipped["title"] in account(s, "github")["connector"]["want"]["text"], "以后收这类，想收什么后面加了一句")
    beside = tall(app.do())
    app.do("steward-full")
    st = app.do("steward-full")
    c(beside > 100 and abs(tall(st) - beside) < 2, f"铺满再还原，「想收什么」回到原来的高度（{beside}、{tall(st)}）")
    app.do("fill 想收什么 只收提到我的")
    app.until(lambda s: "还原" in s["clickable"], "改了才有保存和还原")
    app.do("click 保存")
    st = app.until(lambda s: account(s, "github")["connector"]["want"]["text"] == "只收提到我的" and "还原" not in s["clickable"], "存下了")
    app.do(f"click 想收什么，收了什么「{name}」")

    # Gmail: the password goes into the system's own field.
    add("Gmail")
    app.until(sheet(lambda s: s["step"] == "about"), "连接 Gmail")
    app.do("click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "password" and not s["busy"]), "填邮箱和应用专用密码")
    c("下一步" not in st["clickable"], "没填不能往下走")
    app.do("fill 邮箱 me@example.com", "fill 应用专用密码 wrong", "click 下一步")
    st = app.until(sheet(lambda s: s["flow"].get("problem") and not s["busy"]), "密码不对")
    c("应用专用密码" in st["stewardConnect"]["flow"]["problem"]["fix"] and st["stewardConnect"]["step"] == "password" and st["stewardConnect"]["flow"]["problem"]["title"] in st["texts"], "说明要用应用专用密码，停在这一步")
    st = app.do("shot steward-connect-password", f"fill 应用专用密码 {PASSWORD}", "click 下一步")
    c("应用专用密码" not in [f["name"] for f in st["fields"]] and PASSWORD not in json.dumps(st), "密码不进驱动的状态")
    app.until(sheet(lambda s: s["step"] == "want"), "密码对了，往下走")
    app.do("click 下一步")
    app.until(sheet(lambda s: s["step"] == "preview" and s["preview"]), "Gmail 的预览", timeout=120)
    app.do("click 开始收")
    app.until(lambda s: s["sheet"] is None and account(s, "gmail"), "Gmail 连上了")

    # A server of the person's own.
    add("远程 MCP 服务器…")
    st = app.until(sheet(lambda s: s["step"] == "address"), "自己的服务器")
    c("下一步" not in st["clickable"], "没填地址不能往下走")
    app.do(f"fill 服务器地址 {base}/custom", "click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "check" and s["ready"]), "检测过")
    c(all(x["line"] in st["texts"] for x in st["stewardConnect"]["flow"]["checks"]), "列出检测到的")
    app.do("click 下一步")
    st = app.until(sheet(lambda s: s["step"] == "tools"), "选工具")
    tools = st["stewardConnect"]["flow"]["tools"]
    locked = [t["name"] for t in tools if not t["readOnly"]]
    c(locked and not set(locked) & set(st["stewardConnect"]["tools"]), f"没标只读的工具勾不上（{locked}）")
    app.do("shot steward-connect-tools", "click 下一步")
    app.until(sheet(lambda s: s["step"] == "use"), "怎么用")
    app.do("shot steward-connect-use", "click 添加")
    app.until(lambda s: s["sheet"] is None and account(s, "custom"), "添加了")
    own = account(app.do(), "custom")
    app.do(f"click 想收什么，收了什么「{own['name']}」")
    app.until(lambda s: f"也收「{own['name']}」" in s["clickable"], "展开卡片")
    app.do(f"click 也收「{own['name']}」")
    app.until(lambda s: account(s, "custom")["connector"]["use"]["collect"] and account(s, "custom")["connector"]["want"], "切到也收，能写想收什么")

    # Signed out.
    app.do(f"click 想收什么，收了什么「{own['name']}」", f"click 想收什么，收了什么「{name}」")
    app.until(lambda s: f"退出登录「{name}」" in s["clickable"], "GitHub 的卡片")
    app.do("answer yes", f"click 退出登录「{name}」")
    st = app.until(lambda s: account(s, "github")["connector"]["status"]["kind"] == "login" and f"重新登录「{name}」" in s["clickable"], "退出后卡片说需要登录")
    c(st["asked"]["title"] == f"退出「{name}」的登录？", "退出之前先问")
    says = account(st, "github")["connector"]["status"]["problem"]
    c("点「重新登录」" in says["fix"] and says["fix"] in st["texts"], f"卡片说点哪个按钮，按钮就叫这个（{says['fix']}）")
    app.do("shot steward-accounts", "appearance dark", "shot steward-accounts-dark", "appearance light")
    pictures = ("steward-connect-about", "steward-connect-login", "steward-connect-want", "steward-connect-preview", "steward-account", "steward-connect-password", "steward-connect-tools", "steward-connect-use",
                "steward-accounts", "steward-accounts-dark")
    c(all(drawn(app.picture(p)) for p in pictures), f"连接的每一步和卡片（{'、'.join(p + '.png' for p in pictures)}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
    leaks = [name for name, text in everything_written(ctx) if PASSWORD.encode() in text or PASSWORD.replace(" ", "").encode() in text]
    c(not leaks, f"应用专用密码没有出现在应用和服务的日志、驱动写的状态里（{leaks}）")
