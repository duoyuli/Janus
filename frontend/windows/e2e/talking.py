"""Starting work, and the conversation about it."""

import json
import os
import shutil
import subprocess
import sys
import time
import uuid

from app import drawn, speak_while_it_works
from lib import FIXED_RUNTIMES, ROOT, git_repo, read_file, wait
from scenarios import fits, leave, library_items, names, scenario, stand_in_runtime


def lead(state):
    """The conversation the window shows."""
    return ((state.get("run") or {}).get("conversations") or {}).get("member:lead") or {"rows": []}


def replies(state):
    return [r["text"] for r in lead(state)["rows"] if r["kind"] == "reply"]


@scenario("first-path")
def first_path(ctx, c):
    """第一条路：新建项目，在里面写下第一句话，打开对话，看到流式回复、表格、代码块和画成图的 Mermaid；往上翻时不跟着跑，指针停在代码块上也能翻；深色"""
    ctx.serve()
    ctx.hire()
    app = ctx.open()
    app.ready()
    # The scripted agent talks as in a chat where its folder lies in one called `chats`.
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))

    app.do(f"pick-folder {folder}", "click 新建项目")
    st = app.until(lambda s: s["sheet"] == "new-project" and "选择…" in s["clickable"], "「新建项目」打开了")
    c("创建" not in st["clickable"], "还没选文件夹时不能创建")
    into = lambda s: next(f["text"] for f in s["fields"] if f["name"] == "放在哪个文件夹下")  # noqa: E731
    st = app.until(into, "新建空文件夹", "click 新建空文件夹")
    c(os.path.isdir(into(st)) and "~" not in into(st), f"默认的位置写的是完整路径（{into(st)}）")
    app.do("click 已有的文件夹", "click 选择…")
    app.until(lambda s: "创建" in s["clickable"], "选了文件夹，可以创建")
    app.do("click 创建")
    st = app.until(lambda s: any("选一下默认交给哪个 Agent" in t for t in s["texts"]), "面板里写着为什么没建成")
    c(st["sheet"] == "new-project" and not st["sidebar"]["projects"], "没选交给谁就不能建，原因写在面板里，填好的还在")
    app.do("click 默认交给谁")
    st = app.until(lambda s: "Claude Code" in s["texts"], "列出 Agent", show=lambda s: s["texts"])
    c("Claude Code" not in st["clickable"], "还没检查过的 Agent 不能选")
    ctx.checked()
    st = app.until(lambda s: "Claude Code" in s["clickable"], "列表开着时检查通过，当场就能选", show=lambda s: s["texts"])
    c(not {"小周", "老友", "招聘顾问"} & set(st["texts"]) and not {"团队", "Agent", "数字员工"} & set(st["texts"]) and not {"管理团队预设", "没有合适的人？找招聘顾问"} & set(st["clickable"]) and "找人" not in [f["name"] for f in st["fields"]], "只有 Agent，没有团队、数字员工、招聘顾问和分组标题")
    app.do("shot-frame who")
    c(drawn(app.picture("who")), "选 Agent（who.png）")
    app.do("appearance dark", "shot-frame who-dark", "appearance light")
    c(drawn(app.picture("who-dark")), "选 Agent，深色（who-dark.png）")
    # Nobody is picked: the default came by itself, and the project goes to it.
    app.do("key escape")
    st = app.until(lambda s: "Claude Code" not in s["clickable"] and not any("选一下默认交给哪个 Agent" in t for t in s["texts"]), "列表关上，没建成的原因不再留着", show=lambda s: s["texts"])
    c(st["sheet"] == "new-project" and "Claude Code" in st["texts"], "没有自己选过，检查通过后默认的 Agent 自己补上")
    app.do("shot-frame new-project")
    app.do("click 创建")
    st = app.until(lambda s: names(s) == ["账本"] and s["sheet"] is None, "项目建好了，出现在侧栏")
    made = st["projects"][0]
    c(os.path.realpath(made["path"]) == folder and st["screen"] == f"start:{made['id']}" and st["start"]["project"] == made["id"],
      f"从界面建了项目，接着就在它里面开始（{made['name']}，{st['screen']}）")
    c(made["who"] == {"agent": "claude-e2e"} and st["start"]["who"] == made["who"], f"没换人时交给项目的 Agent（{st['start']['who']}）")

    st = app.until(lambda s: any(b.startswith("谁来做：") for b in s["clickable"]), "可以选谁来做")
    app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}", "fill 找人 小周", "click 小周")
    st = app.until(lambda s: s["start"]["who"] == {"employee": ctx.employee} and s["start"]["place"], "交给小周")
    c(st["start"]["hindrance"] == "先写下想做的事" and "开始" not in st["clickable"], f"没写字时不能开始（{st['start']['hindrance']}）")
    st = app.do("type 记一笔午饭")
    c(st["start"]["text"] == "记一笔午饭" and st["start"]["hindrance"] is None, "用键盘写下要做的事，可以开始了")
    app.do("shot start")
    c(drawn(app.picture("start")), "开始页（start.png）")
    fits(app, c, "开始页")
    app.do("click 开始")
    st = app.until(lambda s: replies(s) == ["回复：记一笔午饭"], "对话打开了，看到回复")
    talk = st["run"]["id"]
    kinds = [r["kind"] for r in lead(st)["rows"]]
    c(st["screen"] == f"solo:{talk}" and st["run"]["title"] == "记一笔午饭" and "head" in kinds, f"第一句话成了对话的标题，下面是小周的回复（{kinds}）")
    c([r["title"] for r in st["sidebar"]["projects"][0]["records"]] == ["记一笔午饭"], "对话列在项目下面")

    app.do("type 第一行", "press shift-return", "type 第二行")
    c(lead(app.do())["draft"] == "第一行\n第二行", "Shift+Enter 换行，不发送")
    app.do("press return")
    st = app.until(lambda s: replies(s)[-1:] == ["回复：第一行\n第二行"], "Enter 发送，看到第二条回复")
    c(lead(st)["draft"] == "", "发出去以后输入框空了")

    app.do("draft member:lead 写了一半", "open inbox")
    app.until(lambda s: s["run"] is None, "去了收件箱")
    app.do(f"open solo:{talk}")
    st = app.until(lambda s: lead(s).get("draft") == "写了一半" and replies(s), "从收件箱回来，对话还在")
    c("写了一半" in [f.get("text") for f in st["fields"]], "写了一半的话还在输入框里")

    app.do("draft member:lead [stream] 慢慢写", "press return")
    grew = []
    while time.sleep(0.3) or not (st := app.do())["run"]["lastReply"] or "慢慢写" not in replies(st)[-1]:
        if said := lead(st)["preview"]:
            if not grew:
                app.do("shot streaming")
            grew.append((len(said), st["run"]["conversation"]["following"], st["run"]["conversation"]["below"]))
        if len(grew) > 200:
            break
    c(len(grew) > 5 and [g[0] for g in grew] == sorted(g[0] for g in grew) and grew[-1][0] > grew[0][0], f"回复一边写一边出现（看了 {len(grew)} 次，{grew[0][0]} 字到 {grew[-1][0]} 字）")
    c(all(g[1] and g[2] < 24 for g in grew), f"写的时候一直停在最新处（离底部最多 {max(g[2] for g in grew):.0f}）")
    c(drawn(app.picture("streaming")), "正在写的回复（streaming.png）")
    speak_while_it_works(ctx, c, app, ctx.fake, talk)

    def say(text):
        ctx.api("POST", f"{ctx.at(talk)}/actions", {"type": "message", "member": "lead", "text": text, "commandId": str(uuid.uuid4())})
        wait(lambda: any(e["type"] == "member.message" and f"回复：{text}" in e["data"].get("text", "") for e in ctx.api("GET", ctx.at(talk))["events"]), f"回复「{text[:20]}」", 60)

    table = "表格\n\n| 项目 | 金额 |\n|---|---|\n| 午饭 | `32` |\n\n```python\nprint('一行很长的代码，' * 40)\n```"
    say(table)
    want = ["para", "table:项目,金额", "code:python"]
    app.until(lambda s: s["run"]["lastReply"] == want, "表格和代码块按块显示", show=lambda s: s["run"]["lastReply"])
    app.do("appearance light", "shot conversation")
    c(drawn(app.picture("conversation")), f"对话（conversation.png，{want}）")
    fits(app, c, "对话")

    say("画图\n\n```mermaid\ngraph TD\n  A[没写完 -->\n```\n\n```mermaid\ngraph LR\n  A[收到消息] --> B{要改代码？}\n  B -->|要| C[开副本]\n```")
    st = app.until(lambda s: s["run"]["lastReply"] == ["para", "diagram", "diagram"] and "Mermaid 图" in s["clickable"], "Mermaid 画成图", show=lambda s: (s["run"]["lastReply"], s["clickable"]))
    c("显示源码" in st["clickable"] and any("A[没写完 -->" in t for t in st["texts"]), "画得出的显示成图，语法不对的显示源码")
    app.do("shot diagram", "appearance dark", "shot diagram-dark", "appearance light")
    c(drawn(app.picture("diagram")) and drawn(app.picture("diagram-dark")), "图和源码（diagram.png，深色 diagram-dark.png）")
    st = app.until(lambda s: "显示图" in s["clickable"] and "Mermaid 图" not in s["clickable"], "切到源码", "click 显示源码")
    c(any("B{要改代码？}" in t for t in st["texts"]), "切到源码后写着 Mermaid 的原文")
    app.until(lambda s: "Mermaid 图" in s["clickable"], "切回图", "click 显示图")

    # Long enough that not every row is made, with code all the way up.
    for i in range(30):
        say(f"第 {i + 1} 笔\n\n```\n" + "\n".join(f"明细 {n}" for n in range(6)) + "\n```")
    app.until(lambda s: replies(s)[-1:] and "第 30 笔" in replies(s)[-1], "30 条都收到了")
    # WinUI moves the view on the frame after the row was made.
    st = app.until(lambda s: s["run"]["conversation"]["below"] < 2, "画面到了最新处", timeout=5, show=lambda s: s["run"]["conversation"])
    view, rows = st["run"]["conversation"], len(lead(st)["rows"])
    c(rows > 60 and view["made"] <= 62 and view["following"] and view["below"] < 2, f"只建最新一段：{rows} 行里建了 {view['made']} 个，停在最新处")
    before = view["top"]
    view = app.do("wheel 15 code")["run"]["conversation"]
    c(view["top"] < before - 300 and not view["following"], f"指针停在代码块上，滚轮照样往上翻（{before:.0f} 到 {view['top']:.0f}）")
    say("翻上去以后来的")
    st = app.until(lambda s: "有新消息" in s["clickable"], "新消息来了，只提示")
    after = st["run"]["conversation"]
    c(abs(after["top"] - view["top"]) < 2 and not after["following"], f"往上翻着的时候，新消息不拽走画面（{view['top']:.0f} 到 {after['top']:.0f}）")
    # A message the person sent stands at the right: where the conversation is not in the middle, it is out of sight and leaves its room empty.
    c(not st["beyond"], f"翻看时，自己发的消息和代码块都在窗口里，中间没有空白（{st['beyond'][:4]}）")
    app.do("shot reading")
    # All the way up, then one batch more of what is older.
    app.do("wheel 200")
    st = app.until(lambda s: any(b.startswith("显示更早的") for b in s["clickable"]), "最上面有「显示更早的」")
    held = st["run"]["conversation"]
    earlier = next(b for b in st["clickable"] if b.startswith("显示更早的"))
    st = app.do(f"click {earlier}")
    more = st["run"]["conversation"]
    c(more["made"] > held["made"] and more["top"] > held["top"] + 300, f"点「{earlier}」补上旧的，看着的那一行留在原处（{held['made']} 行到 {more['made']} 行，{held['top']:.0f} 到 {more['top']:.0f}）")
    app.do("shot earlier")
    app.do("click 有新消息")
    view = app.do()["run"]["conversation"]
    c(view["following"] and view["below"] < 2 and view["made"] <= 62, f"回到最新处，只留最新一段（{view['made']} 个）")

    app.do("appearance dark", "shot conversation-dark")
    c(drawn(app.picture("conversation-dark")), "深色（conversation-dark.png）")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("writing")
def writing(ctx, c):
    """输入框：/ 命令和 @ 文件用键盘挑，不是命令的发不出去；图片可以粘贴、选取、移除，随消息发出；Esc 撤回上一条，正文和图片回来；/janus:skills 列出会话的 Skill"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    open(os.path.join(ctx.fake.dir, "commands"), "w").close()
    # @ lists what git knows of, so the chat is in a project; in a folder called `chats`, where the scripted agent answers as in a chat.
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "你好", "project": project})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    app.until(lambda s: replies(s) == ["回复：你好"], "对话打开了")

    app.do("type /")
    st = app.until(lambda s: len(lead(s).get("suggestions", [])) > 2, "输入 / 列出命令", show=lead)
    labels = [r["label"] for r in lead(st)["suggestions"]]
    c("/janus:skills" in labels and not labels[0].startswith("/janus"), f"先是 Agent 的命令，再是 Janus 自己的（{labels}）")
    app.do("shot suggestions")
    c(drawn(app.picture("suggestions")), "/ 命令（suggestions.png）")
    st = app.do("key down", "key tab")
    c(lead(st)["draft"].startswith(labels[1]) and st["focused"] == lead(st)["placeholder"], f"按 ↓ 和 Tab 选中第二个，焦点还在输入框（{lead(st)['draft']}）")
    app.do("draft member:lead ", "type /nosuch")
    st = app.until(lambda s: lead(s).get("blocked"), "服务端说没有这个命令", show=lead)
    c(lead(st)["blocked"] in st["texts"] and "发送" not in st["clickable"], f"写明为什么发不出去，不能点发送（{lead(st)['blocked']}）")
    st = app.do("press return")
    c(lead(st)["draft"] == "/nosuch" and len(replies(st)) == 1, "按 Enter 也不发")

    with open(os.path.join(folder, "账目说明.md"), "w", encoding="utf-8") as f:
        f.write("账目")
    app.do("draft member:lead ", "type 看看@账目")
    app.until(lambda s: [r["label"] for r in lead(s).get("suggestions", [])] == ["@账目说明.md"], "@ 找到工作目录里的文件", show=lead)
    st = app.do("key enter")
    c("账目说明.md" in lead(st)["draft"] and len(replies(st)) == 1, f"按 Enter 是选中文件，不是发送（{lead(st)['draft']}）")

    picture = app.picture("suggestions")
    app.do("draft member:lead 看图", f"paste {picture}", f"pick-file {picture}", "click 添加图片")
    st = app.until(lambda s: lead(s)["images"] == ["suggestions.png"] * 2, "粘贴一张，再选一张", show=lead)
    app.do("shot attached")
    c(drawn(app.picture("attached")), "图片排在字上面（attached.png）")
    st = app.do("click 移除 suggestions.png")
    c(lead(st)["images"] == ["suggestions.png"] and lead(st)["draft"] == "看图", "移除一张，另一张和写的字还在")
    app.do("press return")
    # The scripted agent repeats what reached it: the words, then where the picture is.
    st = app.until(lambda s: replies(s)[-1].startswith("回复：看图") and "[Image 1]" in replies(s)[-1], "带图片的消息有了回复，图片也到了 Agent 那里")
    c(lead(st)["bubbles"][-1] == {"text": "看图", "via": "作为新一轮发送", "by": None, "images": 1} and lead(st)["images"] == [], f"图片随消息发出，输入框空了（{lead(st)['bubbles'][-1]}）")
    app.do("shot pictured")
    c(drawn(app.picture("pictured")), "消息里的图片（pictured.png）")

    # Before a message is taken back: the next one tells the agent which it was, and the scripted one would do as that says.
    app.do("draft member:lead [hold] 对账", "press return")
    app.until(lambda s: "停止这一轮" in lead(s)["buttons"], "Agent 忙着", show=lead)
    app.until(lambda s: any(t.startswith("正在工作 · ") for t in s["texts"]), "写着正在工作多久了", show=lambda s: s["texts"][-12:])
    app.do("shot-screen turn-going")
    c(drawn(app.picture("turn-going")), "正在工作的那一行，有光扫过（turn-going.png）")
    app.do("draft member:lead " + "顺便看看上个月的账，差的那一分是不是也从那里来的。" * 6, "press return")
    waiting = lambda: ctx.api("GET", f"{ctx.at(talk)}/view?session=member:lead&lang=zh")["sessions"]["member:lead"]["pending"]  # noqa: E731
    wait(lambda: waiting(), "消息在等这一轮", 20)
    st = app.until(lambda s: {waiting()[0]["label"], waiting()[0]["text"]} <= set(s["texts"]), "输入框上方写着在等的消息")
    app.do("shot on-its-way")
    c(drawn(app.picture("on-its-way")), f"等着的消息最多两行（{waiting()[0]['label']}，on-its-way.png）")
    acts = [a["label"] for a in waiting()[0]["acts"]]
    c(lead(st)["pending"][0]["acts"] == acts == ["立即发送", "编辑", "删除"], f"旁边的按钮和服务端一致（{acts}）")
    for words in ("这条不发了", "这条要改"):
        app.do(f"draft member:lead {words}", "press return")
        wait(lambda: words in [m["text"] for m in waiting()], f"「{words}」排上队", 20)  # noqa: B023
    app.until(lambda s: len(lead(s)["pending"]) == 3, "三条都列着", show=lead)
    app.do("click 删除 这条不发了", "draft member:lead 写了一点", "click 编辑 这条要改")
    app.until(lambda s: lead(s)["draft"] == "这条要改\n写了一点" and len(lead(s)["pending"]) == 1, "删掉一条；要改的那条回到输入框，接在已经写的前面", show=lead)
    c(len(waiting()) == 1, "服务端也只剩一条在等")
    app.do("draft member:lead ")
    st = app.do("size 720x640", "shot narrow")
    c("停止这一轮" in st["clickable"] and "排队" in st["texts"] and not st["beyond"], f"最窄的窗口里，设置让出地方，按钮都看得到；Agent 不支持插话，写的是「排队」（narrow.png，{st['beyond']}）")
    app.do("size 1100x720")
    open(os.path.join(ctx.fake.dir, "chat-go"), "w").close()
    app.until(lambda s: len(replies(s)) == 4, "这一轮结束，那条消息也有了回复", show=replies)
    said = lambda s: [r["said"] for r in lead(s)["rows"] if r["kind"] == "reply"]  # noqa: E731
    st = app.until(lambda s: all(said(s)), "每条回复写着时间", show=said)
    served = ctx.api("GET", f"{ctx.at(talk)}/view?session=member:lead&lang=zh")["sessions"]["member:lead"]["saidAt"]
    c(said(st)[-1] in served.values(), f"回复的时间和服务端一致（{said(st)}）")
    st = app.do("click 复制")
    c(st["copied"] in replies(st), f"「复制」拿到的是一条回复的原文（{st['copied']}）")

    app.do("draft member:lead [slow] 写错了", f"paste {picture}", "press return")
    app.until(lambda s: lead(s)["bubbles"][-1]["text"] == "[slow] 写错了" and lead(s)["retract"] and lead(s)["draft"] == "" and "Esc 撤回上一条" in lead(s)["placeholder"] + " ".join(f["name"] for f in s["fields"]), "输入框写着可以撤回", show=lead)
    app.do("press escape")
    st = app.until(lambda s: lead(s)["draft"] == "[slow] 写错了" and lead(s)["images"], "按 Esc，正文和图片回到输入框", show=lead)
    app.until(lambda s: lead(s)["bubbles"][-1]["via"] == "已撤回", "那条消息标着「已撤回」", show=lead)
    app.do("shot taken-back")
    c(drawn(app.picture("taken-back")), "撤回以后（taken-back.png）")
    c(lead(st)["images"] == ["1.png"], f"回来的图片按位置起名，不写服务端存的名字（{lead(st)['images']}）")
    app.do("click 移除 1.png")

    app.do("draft member:lead /janus:skills")

    app.do("press return")
    st = app.until(lambda s: lead(s)["janus"] == "skills" and lead(s)["resources"], "/janus:skills 打开会话的资源", show=lead)
    c(lead(st)["resources"]["title"] in st["texts"] and lead(st)["draft"] == "", f"面板写着「{lead(st)['resources']['title']}」，什么也没发出去")
    app.do("appearance dark", "shot-frame session-skills")
    c(drawn(app.picture("session-skills")), "会话的资源，深色（session-skills.png）")
    st = app.do("key escape")
    c(lead(st)["janus"] is None, "按 Esc 关上")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("taking-back")
def taking_back(ctx, c):
    """撤回后 Agent 真的忘掉：同一个会话里去掉那一条，之前的还在，下一条消息原样发出；它改过的文件不还原，消息下面写明"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    ctx.fake.touch("rewind")
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "记住：甲"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    app.until(lambda s: replies(s) == ["回复：记住：甲"], "对话打开了")
    app.do("draft member:lead [change 乙.txt] 记住：乙", "press return")
    app.until(lambda s: len(replies(s)) == 2 and lead(s)["retract"], "Agent 改了一个文件，这条可以撤回", show=lead)
    changed = os.path.join(ctx.api("GET", f"{ctx.at(talk)}")["run"]["workdir"], "乙.txt")
    before = read_file(changed)
    app.do("draft member:lead ", "press escape")
    stays = "已撤回，Agent 改过的文件没有还原"
    app.until(lambda s: lead(s)["bubbles"][-1]["via"] == stays, f"那条消息下面写着「{stays}」", show=lead)
    app.do("shot forgot")
    c(drawn(app.picture("forgot")), "撤回以后（forgot.png）")
    c(read_file(changed) == before, "Agent 写的文件原样留着")
    app.do("draft member:lead 还记得什么", "press return")
    app.until(lambda s: replies(s)[-1] == "回复：还记得什么", "新消息有了回复", show=replies)
    last = [line for line in ctx.fake.calls().splitlines() if "remembers " in line][-1]
    c("甲" in last and "乙" not in last, f"Agent 记得甲，不记得乙（{last}）")


@scenario("session-resources")
def session_resources(ctx, c):
    """会话的资源：/janus:mcp 写着服务器启动失败，在那里重新准备，好了自己变过来，工具点开就看到；/janus:skills 里查看 SKILL.md，只读；底下的链接去资源库对应的一页"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    ctx.api("POST", "/api/library/skills", {"name": "minutes", "description": "把会议记录整理成决定和待办", "content": "分三段写。\n"})
    # The server's program comes later than the server: it fails first.
    late = os.path.join(ctx.path("mcp"), "late.py")
    ctx.api("POST", "/api/library/mcp", {"name": "probe", "description": "测试用", "transport": "stdio", "command": f'"{sys.executable}" "{late}"'})
    wait(lambda: (library_items(ctx)["probe"].get("warm") or {}).get("state") == "failed", "服务器启动失败", 60)
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "你好"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    app.until(lambda s: replies(s) == ["回复：你好"], "对话打开了")

    failed = library_items(ctx)["probe"]["warmStatus"]
    app.do("draft member:lead /janus:mcp", "press return")
    st = app.until(lambda s: "重新准备" in s["clickable"], "面板里有这个服务器，可以重新准备", show=lead)
    c({"probe", failed["badge"]["text"], failed["text"]} <= set(st["texts"]), f"名字旁写着「{failed['badge']['text']}」，下面是原因（{failed['text']}）")
    app.do("shot-frame session-mcp-failed")
    shutil.copy(os.path.join(ROOT, "backend", "testdata", "fake_mcp.py"), late)
    app.do("click 重新准备")
    st = app.until(lambda s: "8 个工具" in s["clickable"], "准备好以后面板自己变过来", show=lambda s: s["texts"][-12:])
    ready = library_items(ctx)["probe"]["warmStatus"]["text"]
    c(ready in st["texts"] and failed["badge"]["text"] not in st["texts"], f"写着「{ready}」，失败的标记没有了")
    st = app.do("click 8 个工具")
    c("echo" in st["texts"], "点开看到它的工具")
    app.do("appearance dark", "shot-frame session-mcp", "appearance light")
    c(drawn(app.picture("session-mcp-failed")) and drawn(app.picture("session-mcp")), "启动失败和准备好以后（session-mcp-failed.png、session-mcp.png）")
    app.do("key escape", "draft member:lead /janus:skills", "press return")

    st = app.until(lambda s: "查看" in s["clickable"], "列出会话拿到的 Skill", show=lead)
    c({"minutes", "在 Janus 中新建 · 本会话还没用过"} <= set(st["texts"]), "写着从哪来、用过几次")
    app.do("shot-frame session-skill", "click 查看")
    st = app.until(lambda s: s["sheet"] == "skill-text", "打开 SKILL.md")
    c("分三段写。" in " ".join(st["texts"]) and "保存" not in st["clickable"] and lead(st)["janus"] is None, "只能看，面板关上了")
    app.do("shot session-skill-text", "click 关闭")
    c(drawn(app.picture("session-skill")) and drawn(app.picture("session-skill-text")), "Skill 和它的 SKILL.md（session-skill.png、session-skill-text.png）")

    app.do("draft member:lead /janus:mcp", "press return")
    app.until(lambda s: "在设置 › 资源库里管理" in s["clickable"], "再打开 MCP 服务器")
    st = app.do("click 在设置 › 资源库里管理")
    st = app.until(lambda s: s["settings"] and s["settingsTab"] == "library" and "添加服务器" in s["clickable"], "到资源库的 MCP 一页")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("session-bar")
def session_bar(ctx, c):
    """对话的标题栏：改名，看全部过程，导出审计日志，在文件资源管理器中显示，放进项目，从那里回到项目，删除；对话忙着时不能放进项目"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    out = ctx.path("导出")
    project = ctx.project("books", "账本")["id"]
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "你好"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    st = app.until(lambda s: replies(s) == ["回复：你好"] and "放进项目" in s["clickable"], "对话打开了，标题栏有「放进项目」")
    c(st["run"]["project"] is None, "临时对话不写项目")

    # Clicked on the title; then from the menu, which takes the focus back as it closes.
    app.do("click-bar 你好", "fill 新标题 问好", "key enter")
    app.until(lambda s: s["run"]["title"] == "问好" and "问好" in s["clickable"], "点标题改名")
    app.do("click-bar 更多", "shot-screen session-menu")
    c(drawn(app.picture("session-menu")), "「…」菜单（session-menu.png）")
    st = app.do("click 重命名")
    c("新标题" in [f["name"] for f in st["fields"]], "从菜单也能改名，输入框留着")
    app.do("shot session-rename", "fill 新标题 改了又不要", "key escape")
    st = app.do()
    c(st["run"]["title"] == "问好" and "问好" in st["clickable"], "按 Esc 不改")

    app.do("click-bar 更多", "click 在文件资源管理器中显示", f"pick-folder {out}", "click-bar 更多", "click 导出审计日志…")
    st = app.until(lambda s: any("已导出" in t for t in s["texts"]), "审计日志导出了")
    with open(os.path.join(out, f"janus-{talk}.jsonl"), encoding="utf-8") as f:
        log = f.read()
    c('"run.created"' in log and "回复：你好" in log, "导出的文件里是这个对话的事件")
    folder = ctx.api("GET", ctx.at(talk))["run"]["workdir"]
    c([os.path.normcase(p) for p in st["revealed"]] == [os.path.normcase(folder)], f"显示的是它的工作目录（{st['revealed']}）")

    # A turn that is over folds its work; asked for, every conversation shows it.
    app.do("type [work] 看看文件", "press return")
    st = app.until(lambda s: len(replies(s)) == 2 and "回复：[work]" in replies(s)[-1] and "放进项目" in s["clickable"] and any(r.get("open") is False for r in lead(s)["rows"]), "第二轮结束，过程收起来了", show=lead)
    folded = [r["kind"] for r in lead(st)["rows"]]
    app.do("click-bar 更多", "click 显示全部过程")
    st = app.until(lambda s: any(r.get("open") for r in lead(s)["rows"]) and not any(r.get("open") is False for r in lead(s)["rows"] if r["kind"] == "head"), "过程都展开了", show=lead)
    c(len(lead(st)["rows"]) > len(folded), f"展开以后行数多了（{len(folded)} 到 {len(lead(st)['rows'])}）")
    app.do("shot whole-process", "click-bar 更多", "click 显示全部过程")

    app.do("draft member:lead [hold] 忙一会儿", "press return")
    app.until(lambda s: lead(s)["bubbles"][-1]["text"] == "[hold] 忙一会儿" and "放进项目" not in s["clickable"], "忙着的时候不能放进项目", show=lead)
    open(os.path.join(ctx.fake.dir, "chat-go"), "w").close()
    app.until(lambda s: "放进项目" in s["clickable"], "这一轮结束，又能放了", show=lead)
    # Open while a turn begins and ends, which says that it may not be moved and then that it may.
    for opens, what, still in (("click 放进项目", "「放进项目」", lambda s: "放进哪个项目" in s["texts"]), ("click-bar 更多", "「…」菜单", lambda s: "导出审计日志…" in s["clickable"])):
        ctx.fake.remove("chat-go")
        app.do(opens)
        app.until(still, f"{what}打开了")
        said = f"[hold] {what}开着"
        ctx.api("POST", f"{ctx.at(talk)}/actions", {"type": "message", "member": "lead", "text": said, "commandId": str(uuid.uuid4())})
        st = app.until(lambda s, said=said: lead(s)["bubbles"][-1]["text"] == said and "停止这一轮" in lead(s)["buttons"], "Agent 开始忙", show=lead)
        c(still(st), f"{what}开着的时候 Agent 开始忙，它还开着")
        done = len(replies(st))
        ctx.fake.touch("chat-go")
        st = app.until(lambda s, done=done: len(replies(s)) > done and "停止这一轮" not in lead(s)["buttons"], "这一轮结束", show=lead)
        c(still(st), f"{what}开着的时候这一轮结束，它还开着")
        app.do("key escape")
        app.until(lambda s, still=still: not still(s) and "放进项目" in s["clickable"], f"{what}关上了，又能放进项目")
    st = app.do("click 放进项目", "shot-screen session-move")
    c("账本" in st["clickable"], "列出项目（session-move.png）")
    # From the keyboard: the sidebar has a button with that name too.
    app.do("key enter")
    st = app.until(lambda s: s["run"]["project"] == "账本" and "放进项目" not in s["clickable"], "放进了项目，标题前写着项目的名字")
    # The sidebar follows a stream of its own, and reads what changed a moment later.
    listed = lambda s: [r["title"] for r in s["sidebar"]["projects"][0]["records"]]  # noqa: E731
    st = app.until(listed, "侧栏在项目下面列出对话", show=listed)
    c(listed(st) == ["问好"] and st["run"]["title"] == "问好", "侧栏把它列在项目下面")
    app.do("shot session-in-project", "appearance dark", "shot session-bar-dark")
    c(drawn(app.picture("session-in-project")) and drawn(app.picture("session-bar-dark")), "放进项目以后，浅色和深色（session-in-project.png、session-bar-dark.png）")
    st = app.do("click-bar 更多", "click 在这个项目里新建")
    c(st["screen"] == f"start:{project}", "从菜单在同一个项目里新建")

    app.do(f"open solo:{talk}")
    app.until(lambda s: s["run"]["loaded"] and s["run"]["title"] == "问好", "回到对话")
    app.do("answer no", "click-bar 更多", "click 删除…")
    c(ctx.api_error("GET", ctx.at(talk))[0] == 200, "先问一句，说不就还在")
    app.do("answer yes", "click-bar 更多", "click 删除…")
    st = app.until(lambda s: not s["sidebar"]["projects"][0]["records"], "删除以后侧栏里没有了")
    c(ctx.api_error("GET", ctx.at(talk))[0] == 404 and st["screen"] != f"solo:{talk}", f"服务端也没有了，页面离开了它（{st['screen']}）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("bring-in")
def bring_in(ctx, c):
    """拉人：临时对话不能拉人；项目里的对话从标题栏拉一个人进来，变成同一个编号的任务，聊过的和没发的字都在；原来那位当负责人；加人的列表按分组，没有「对话」那组，能整组加进来和去掉；任务里再加人时负责人不能换"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    # Both can lead: without anyone who can, there is no team to start.
    ctx.api("POST", "/api/setup/employees", {"id": ctx.employee, "name": "小周", "duty": "记账", "group": "对账", "agent": "claude-e2e", "lead": True})
    ctx.api("POST", "/api/setup/employees", {"id": "li", "name": "小李", "duty": "核对", "group": "对账", "agent": "claude-e2e", "lead": True})
    ctx.api("POST", "/api/setup/employees", {"id": "wang", "name": "小王", "duty": "归档", "group": "对账", "agent": "claude-e2e"})
    # In a folder called `chats`, where the scripted agent answers as in a chat.
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": git_repo(os.path.join(ctx.path("chats"), "账本")), "who": {"agent": "claude-e2e"}})["id"]
    loose = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "随便聊聊"})["id"]
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "税额差一分", "project": project})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{loose}")
    st = app.until(lambda s: "放进项目" in s["clickable"], "临时对话打开了")
    c("拉人一起做" not in st["clickable"], "临时对话只写着谁在，没有拉人")
    app.do(f"open solo:{talk}")
    app.until(lambda s: replies(s) == ["回复：税额差一分"] and "拉人一起做" in s["clickable"], "项目里的对话可以拉人")
    app.do("draft member:lead 还没发的", "click 拉人一起做")
    st = app.until(lambda s: "加人" in s["clickable"], "拉人的弹层打开了")
    c("开始一起做" not in st["clickable"] and any("小周已经了解情况，默认由它当负责人" in t for t in st["texts"]), "只有一个人时不能开始，写着默认谁当负责人")
    setup = ctx.api("GET", "/api/setup?lang=zh")
    fixed = {e["name"] for g in setup["employeeGroups"] if g["fixed"] for e in setup["employees"] if e["id"] in g["employees"]}
    st = app.do("click 加人", "shot-frame crew-people", "appearance dark", "shot-frame crew-people-dark", "appearance light")
    c("全选对账" in st["clickable"] and fixed and not fixed & set(st["texts"] + st["clickable"]), f"加人的列表按分组，没有「对话」分组的人（{sorted(fixed)}）")
    c(drawn(app.picture("crew-people")) and drawn(app.picture("crew-people-dark")), "加人的列表，浅色和深色（crew-people.png、crew-people-dark.png）")
    st = app.do(f"fill 找人 {sorted(fixed)[0]}")
    c("没有这样的人。" in st["texts"], "搜也搜不到")
    st = app.do("fill 找人 对账", "click 全选对账")
    c({"移除小李", "移除小王", "取消全选对账"} <= set(st["clickable"]), "「全选」把小李和小王加进来")
    st = app.do("click 取消全选对账")
    c("全选对账" in st["clickable"] and not {"移除小李", "移除小王"} & set(st["clickable"]) and any("小周" in t for t in st["texts"]), "「取消全选」留下当负责人的小周")
    app.do("fill 找人 小李", "click 小李", "key escape")
    st = app.until(lambda s: "开始一起做" in s["clickable"] and "移除小李" in s["clickable"], "加了小李，可以开始")
    c("设为负责人" in st["clickable"] and "负责人" in st["texts"], "小周是负责人，也可以改由小李当")
    app.do("shot-screen crew", "appearance dark", "shot-screen crew-dark", "appearance light")
    c(drawn(app.picture("crew")) and drawn(app.picture("crew-dark")), "拉人的弹层，浅色和深色（crew.png、crew-dark.png）")
    app.do("click 开始一起做")
    st = app.until(lambda s: s["screen"] == f"run:{talk}" and s["run"]["loaded"], "对话变成任务，页面跟着换过去")
    c(ctx.api_error("GET", f"/api/solos/{talk}")[0] == 404 and lead(st)["draft"] == "还没发的" and "回复：税额差一分" in replies(st), "同一个编号；聊过的都在，没发的字也在")
    # The members are there once the task has started.
    members = wait(lambda: ctx.api("GET", f"/api/runs/{talk}")["run"]["snapshot"].get("members"), "任务的成员准备好", 30)
    c([(m.get("employee"), bool(m.get("lead"))) for m in members] == [(ctx.employee, True), ("li", False)], "服务端也是小周带着小李")
    app.until(lambda s: "加人或换人" in s["clickable"], "任务里能加人或换人")
    st = app.do("shot bring-in-task", "click 加人或换人")
    st = app.until(lambda s: "移除小李" in s["clickable"], "弹层里是现在的队伍")
    c("设为负责人" not in st["clickable"] and "移除小周" not in st["clickable"], "负责人不能换，也不能移除")
    # What stands beside the button changes meanwhile, and then who is on it.
    act = lambda **body: ctx.api("POST", f"/api/runs/{talk}/actions", {**body, "commandId": str(uuid.uuid4())})  # noqa: E731
    act(type="pause")
    st = app.until(lambda s: s["run"]["paused"] and "已暂停" in s["texts"], "任务在别处暂停了", show=lambda s: s["texts"])
    c("移除小李" in st["clickable"], "任务的状态变了，弹层还开着")
    act(type="crew", team={"lead": {"employee": ctx.employee}, "seats": [{"employee": x} for x in (ctx.employee, "li", "wang")]})
    st = app.until(lambda s: len(s["run"]["members"]) == 3, "小王在别处加进来了", show=lambda s: s["run"]["members"])
    c("移除小李" in st["clickable"], "有人加入了，弹层还开着")
    app.do("key escape")
    app.until(lambda s: "移除小李" not in s["clickable"], "弹层关上")
    app.do("click 加人或换人")
    st = app.until(lambda s: "移除小王" in s["clickable"], "再打开，里面有小王", show=lambda s: s["clickable"])
    act(type="resume")
    st = app.do("click 加人", "click 取消全选对账", "shot-screen bring-in-group")
    c("全选对账" in st["clickable"] and not {"移除小李", "移除小王"} & set(st["clickable"]) and "小周" in st["texts"] and "设为负责人" not in st["clickable"], "任务里取消全选，负责人小周还在（bring-in-group.png）")
    app.do("key escape")
    c(drawn(app.picture("bring-in-task")), "变成任务以后（bring-in-task.png）")
    app.do("key escape")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("session-plan", beside=True)
def session_plan(ctx, c):
    """输入框上方和里面：Agent 的计划收成一行，点开看每一步；上下文用了多少"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "对账 [plan]"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    line = "计划 1/3 · 补上缺的几笔"
    st = app.until(lambda s: line in s["clickable"] and replies(s), "计划收成一行，写着正在做哪一步")
    use = ctx.api("GET", f"{ctx.at(talk)}/view?session=member:lead&lang=zh")["sessions"]["member:lead"]["usage"]
    c(use["percent"] == 26 and use["meter"] in st["texts"] and "再算一遍" not in st["texts"], f"上下文用量照服务端写的（{use['meter']}），其余步骤收着")
    st = app.do(f"click {line}", "shot plan-open")
    c({"核对账本", "补上缺的几笔", "再算一遍"} <= set(st["texts"]) and "计划 1/3" in st["clickable"], "点开列出三步")
    app.do("appearance dark", "shot plan-dark", "click 计划 1/3")
    c(drawn(app.picture("plan-open")) and drawn(app.picture("plan-dark")), "计划，浅色和深色（plan-open.png、plan-dark.png）")
    st = app.do()
    c(line in st["clickable"] and "再算一遍" not in st["texts"], "再点收起来")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("background", beside=True)
def background(ctx, c):
    """对话里的后台命令：输入框上方一行说有几个在运行，点开看得到输出；单独停一个，另一个照常；跑完后那一行消失，结果留在会话里"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    said = "[bg:web] [bg:jobs] 都开起来"
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": said})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    both, one = "2 个命令在后台运行", "1 个命令在后台运行"
    shows = lambda s: lead(s)["background"]  # noqa: E731
    app.until(lambda s: replies(s) and both in s["clickable"] and all(x["output"] for x in shows(s)["commands"]), "这一轮结束后，输入框上方写着 2 个命令在后台运行", show=lead)
    st = app.do(f"click {both}", "shot background-open")
    c({"停止「run web」", "停止「run jobs」"} <= set(st["clickable"]), "点开后每个命令有自己的停止")
    app.do("appearance dark", "shot background-dark", "appearance light")
    c(drawn(app.picture("background-open")) and drawn(app.picture("background-dark")), "展开的后台命令，浅色和深色（background-open.png、background-dark.png）")
    app.do("click 停止「run web」")
    app.until(lambda s: shows(s) and [x["command"] for x in shows(s)["commands"]] == ["run jobs"] and one in s["clickable"], "只停了 web，jobs 照常运行", show=lead)
    how = lambda: {e["data"]["input"]: e["data"]["how"] for e in ctx.api("GET", ctx.at(talk))["events"] if e["type"] == "background.ended"}  # noqa: E731
    c(how() == {"run web": "stopped"}, f"记录里写着它被停止（{how()}）")
    ctx.fake.touch("bg-jobs", "0")
    app.until(lambda s: shows(s) is None and one not in s["clickable"], "跑完后那一行消失", show=lead)
    c(how().get("run jobs") == "completed", f"结果留在会话里（{how()}）")
    st = app.do("shot background-done")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("session-compaction", beside=True)
def session_compaction(ctx, c):
    """Agent 压缩上下文：活动行写正在压缩，会话里一条分隔线写着进行中，完成后写前后各占多少；失败的写明原因"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "对账 [play:claude-compact]"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    now = lambda s: lead(s)["quiet"]
    app.until(lambda s: now(s) == "正在压缩上下文" and "正在压缩上下文" in s["texts"], "活动行和分隔线都写着正在压缩", show=now)
    app.do("shot compacting")
    for gate in ("play-go", "play-end"):
        ctx.fake.touch(gate)
    done = "已压缩上下文 · 13.2K → 3.4K tokens"
    st = app.until(lambda s: done in s["texts"] and replies(s), "压缩完写着前后各占多少", show=lambda s: s["texts"])
    c("正在压缩上下文" not in st["texts"], "还是那一条分隔线，不再写正在压缩")
    ctx.api("POST", f"{ctx.at(talk)}/actions", {"type": "message", "member": "lead", "text": "再来 [play:opencode-compact-failed]"})
    st = app.until(lambda s: {"上下文没有压缩成功", "Model request failed: overloaded"} <= set(s["texts"]), "失败的写明原因", show=lambda s: s["texts"])
    app.do("appearance dark", "shot compacted")
    c(drawn(app.picture("compacting")) and drawn(app.picture("compacted")), "压缩中和压缩后（compacting.png、compacted.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("hiring")
def hiring(ctx, c):
    """缺人时找招聘顾问：开始页写的事带进对话；提议在对话里是一张卡片，查看后创建，新的人加进刚才要开始的队伍；不要的一批点「不用了」"""
    ctx.serve()
    ctx.hire()
    ctx.api("POST", "/api/setup/employees", {"id": ctx.employee, "name": "小周", "duty": "记账", "agent": "claude-e2e", "lead": True})
    ctx.checked()
    recruiter = next(e for e in ctx.api("GET", "/api/setup?lang=zh")["employees"] if e["id"] == "recruiter")
    ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in recruiter.items() if k != "seedUpdates"}, "agent": "claude-e2e"})
    project = ctx.project("shop", "网店")["id"]

    def team(*people):
        with open(os.path.join(ctx.fake.dir, "team.json"), "w", encoding="ascii") as f:
            json.dump(people, f)

    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open start:{project}", 'start-who {"employee": "%s"}' % ctx.employee, "start-text 开一家网店")
    st = app.until(lambda s: any(b.startswith("谁来做：") for b in s["clickable"]), "可以选谁来做")
    app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}", "click 没有合适的人？找招聘顾问")
    st = app.until(lambda s: (s.get("run") or {}).get("chat") and "开一家网店" in lead(s).get("draft", ""), "和招聘顾问的对话打开，开始页写的事在输入框里", show=lead)
    talk = st["run"]["id"]
    team({"name": "文案", "duty": "写商品详情", "group": "电商", "instructions": "你写文案。"}, {"name": "客服", "duty": "回答买家", "group": "电商", "instructions": "你做客服。"})
    app.do("draft member:lead 我想开一家网店 [team]", "press return")
    st = app.until(lambda s: "查看并创建…" in s["clickable"], "提议的卡片出现在对话里")
    c({"文案", "写商品详情", "客服", "回答买家"} <= set(st["texts"]) and {"点开修改文案", "不用了"} <= set(st["clickable"]), "卡片列出两位，可以查看、修改或不要")
    app.do("shot proposal-card", "appearance dark", "shot proposal-card-dark", "appearance light")
    c(drawn(app.picture("proposal-card")) and drawn(app.picture("proposal-card-dark")), "提议的卡片，浅色和深色（proposal-card.png、proposal-card-dark.png）")
    app.do("click 点开修改文案")
    app.until(lambda s: (s["sheet"] or "").startswith("proposal"), "确认的面板打开在文案上")
    app.do("click 创建 2 位")
    st = app.until(lambda s: s["sheet"] is None and "加进刚才的队伍，接着开始" in s["clickable"], "创建以后，卡片上能接着开始")
    made = {e["name"]: e["id"] for e in ctx.api("GET", "/api/setup")["employees"]}
    c({"文案", "客服"} <= set(made) and "查看并创建…" not in st["clickable"] and {"文案", "客服"} <= set(st["clickable"]), "服务端有了这两位，名字能点到设置里")
    app.do("shot proposal-created", "click 加进刚才的队伍，接着开始")
    c(drawn(app.picture("proposal-created")), "创建以后的卡片（proposal-created.png）")
    st = app.until(lambda s: s["screen"] == f"start:{project}" and (s["start"]["who"] or {}).get("team") and not s["start"]["hindrance"], "回到开始页，队伍拼好了", show=lambda s: s["start"])
    team_now = st["start"]["who"]["team"]
    seats = [x["employee"] for x in team_now["seats"]]
    c(team_now["lead"] == {"employee": ctx.employee}, "能当负责人的小周当负责人")
    c(sorted(seats) == sorted([ctx.employee, made["文案"], made["客服"]]) and st["start"]["text"] == "开一家网店", f"原来的小周加上新的两位，写好的事还在（{seats}）")

    team({"name": "主播", "duty": "直播带货", "instructions": "你做直播。"})
    app.do(f"open solo:{talk}")
    app.until(lambda s: s["run"]["loaded"], "回到对话")
    app.do("draft member:lead 再加个主播 [team]", "press return")
    app.until(lambda s: "不用了" in s["clickable"], "第二批来了")
    app.do("click 不用了")
    st = app.until(lambda s: "不用了" not in s["clickable"] and "没有创建这一批" in s["texts"], "说不用以后，卡片写着没有创建")
    c("主播" not in [e["name"] for e in ctx.api("GET", "/api/setup")["employees"]], "服务端也没有创建")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("quota")
def quota(ctx, c):
    """额度用完：对话里是一张卡片，处理好了接着用原来的，或换成别的 Agent，以后都这样换；服务重启打断的对话能从中断处继续"""
    ctx.serve()
    ctx.hire()
    for id_, name in (("spare", "备用"), ("third", "第三个")):
        ctx.api("POST", "/api/setup/agents", {"id": id_, "name": name, "kind": "claude", "auth": "apikey",
                                              "envText": f"FAKE_DIR={ctx.fake.dir}\nFAKE_ACCOUNT={id_}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"})
        ctx.api("POST", f"/api/agents/{id_}/check")
    ctx.checked()
    wait(lambda: all(a["phase"] == "ok" for a in ctx.api("GET", "/api/setup")["agents"]), "三个 Agent 检查通过", 90)
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "text": "你好"})["id"]
    instead = lambda: next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == "claude-e2e").get("standIn")  # noqa: E731
    asked = lambda: [p["quota"] for p in ctx.api("GET", f"{ctx.at(talk)}/view?lang=zh")["board"]["pending"] if p["kind"] == "quota"]  # noqa: E731
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    app.until(lambda s: replies(s) == ["回复：你好"], "对话打开了")

    ctx.fake.touch("quota-fake")
    app.do("draft member:lead 记一笔", "press return")
    swap, stay, always = "换成备用接着做", "还用 Claude Code 接着做", "以后 Claude Code 额度用完都这样换，不再问我"
    st = app.until(lambda s: swap in s["clickable"], "卡片出现在输入框上方", show=lambda s: s["run"])
    card = asked()[0]
    # Starting something else meanwhile: the page says who stands in, and the person can stay.
    app.do("open start:loose", 'start-who {"employee": "%s"}' % ctx.employee)
    st = app.until(lambda s: "还是用 Claude Code" in s["clickable"], "开始页说明会换成谁")
    c(any("这次先用备用" in t for t in st["texts"]), "写明这次先用备用")
    app.do("shot start-quota", "click 还是用 Claude Code")
    st = app.until(lambda s: "改用备用" in s["clickable"], "选了还是用原来的")
    c(any("照旧用它" in t for t in st["texts"]) and drawn(app.picture("start-quota")), "写明照旧用原来的（start-quota.png）")
    app.do("click 改用备用")
    app.until(lambda s: "还是用 Claude Code" in s["clickable"], "又改成备用")
    app.do(f"open solo:{talk}")
    st = app.until(lambda s: swap in s["clickable"], "回到对话，卡片还在")
    c(card["choices"][0]["goOn"] == swap and {"Claude Code 的额度用完了", card["choices"][0]["line"], card["note"]} <= set(st["texts"]),
      f"卡片写着谁的额度用完、换成谁、两种走法各是什么（{card['choices'][0]['line']}；{card['note']}）")
    c("从中断处继续" not in st["clickable"] and always in st["clickable"], "怎么接着做只问这一处，不另外给「从中断处继续」")
    app.do("shot quota", "appearance dark", "shot quota-dark", "appearance light")
    c(drawn(app.picture("quota")) and drawn(app.picture("quota-dark")), "卡片，浅色和深色（quota.png、quota-dark.png）")
    fits(app, c, "额度用完的卡片")

    # Picked again and again, the menu marks the one that is picked.
    other = "换成哪个 Agent"
    for name in ("第三个", "备用"):
        app.do(f"click {other}")
        app.until(lambda s: name in s["clickable"], "菜单打开了", show=lambda s: s["clickable"])
        app.do(f"click {name}")
        app.until(lambda s: f"换成{name}接着做" in s["clickable"], f"换成{name}，按钮跟着变")
        st = app.do(f"click {other}")
        c([n for n in ("备用", "第三个") if n in st["on"]] == [name], f"再打开菜单，勾在「{name}」上（{st['on']}）")
        app.do("key escape")
    app.do("click 我处理好了，还用 Claude Code")
    st = app.until(lambda s: stay in s["clickable"], "改成还用原来的，按钮跟着变")
    c(always not in st["clickable"] and swap not in st["clickable"], "不换时没有「以后都这样换」")
    app.do("shot quota-stay")
    os.remove(os.path.join(ctx.fake.dir, "quota-fake"))
    app.do(f"click {stay}")
    st = app.until(lambda s: not s["run"]["quota"] and len(replies(s)) == 2, "原来的 Agent 接着做，回复来了")
    c(not asked() and not instead() and not st["problems"], "服务端没有换人，也没有记下以后换谁")

    ctx.fake.touch("quota-fake")
    ctx.fake.touch("quota-spare")
    app.do("draft member:lead 再记一笔", "press return")
    app.until(lambda s: swap in s["clickable"], "又用完了")
    app.do(f"click {swap}")
    st = app.until(lambda s: "换成第三个接着做" in s["clickable"] and "备用的额度用完了" in s["texts"], "换成的备用也用完了，再问一次，不再提它", show=lambda s: s["run"])
    c([x["name"] for x in asked()[0]["choices"]] == ["第三个"], "服务端也只列还有额度的")
    os.remove(os.path.join(ctx.fake.dir, "quota-spare"))
    app.do("click 以后备用额度用完都这样换，不再问我")
    c(app.do()["run"]["quota"][0]["always"], "勾上了以后都这样换")
    app.do("click 换成第三个接着做")
    app.until(lambda s: not s["run"]["quota"] and len(replies(s)) == 3, "第三个接着做，回复来了")
    kept = {a["id"]: a.get("standIn") for a in ctx.api("GET", "/api/setup")["agents"]}
    c(kept["spare"] == "third" and not kept["claude-e2e"], f"只记下备用以后换成第三个（{kept}）")

    app.do("draft member:lead [hold] 对账", "press return")
    wait(lambda: any("[hold] 对账" in json.dumps(e["data"], ensure_ascii=False) for e in ctx.api("GET", ctx.at(talk))["events"]), "这一轮开始了")
    ctx.server.stop()
    ctx.serve()
    st = app.until(lambda s: "从中断处继续" in s["clickable"], "服务重启，对话写着中断了", show=lambda s: s["run"])
    note = ctx.api("GET", f"{ctx.at(talk)}/view?lang=zh")["resumeNote"]
    c(note in st["texts"], f"原因照服务端写的（{note}）")
    app.do("shot interrupted", "click 从中断处继续")
    c(drawn(app.picture("interrupted")), "中断的对话（interrupted.png）")
    app.until(lambda s: "从中断处继续" not in s["clickable"] and s["run"]["live"], "点了继续，对话又开着")
    app.do("draft member:lead 接着对账", "press return")
    st = app.until(lambda s: replies(s)[-1:] == ["回复：接着对账"], "接着聊，有回复")


@scenario("chat-copy", beside=True)
def chat_copy(ctx, c):
    """文件夹里有没提交的内容时，对话在副本里做：开始页写明在哪改、为什么、那些内容也带上；输入框上方和侧栏写着还有几个文件没进分支，点开的改动分成「它改的」和「你原来没提交、带进来的」；在终端里合并后提示消失；深浅色、英文、小窗口"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"), {"README.md": "ledger\n", "pay.ts": "const tax = 1\n"})
    with open(os.path.join(folder, "pay.ts"), "w", encoding="utf-8", newline="\n") as f:
        f.write("const tax = 2\n")
    who = {"employee": ctx.employee}
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    app = ctx.open()
    app.ready()
    place = ctx.api("POST", "/api/start/draft?lang=zh", {"project": project, "who": who})
    said = (place["place"]["line"], place["uncommitted"]["line"])
    st = app.until(lambda s: set(said) <= set(s["texts"]), "开始页写着在副本里改，没提交的也带上", "appearance light", "size 1100x720", f"open start:{project}", 'start-who {"employee": "%s"}' % ctx.employee, show=lambda s: s["start"])
    c(said == ("在副本里改，因为有 1 个文件没提交", "这 1 个文件也带上"), f"为什么、带上什么（{said}）")
    app.do("shot chat-copy-start")

    text = "[write total.ts] 加一个合计"
    chat = ctx.run(ctx.api("POST", "/api/start", {"who": who, "project": project, "text": text})["id"])
    wait(lambda: any(text in e["data"].get("text", "") for e in chat.has("member.message")), "Agent 回复并改了文件", 60)

    def git(*args, at=folder):
        return subprocess.run(["git", "-C", at, *args], capture_output=True, text=True, encoding="utf-8", check=True).stdout.strip()

    branch = git("branch", "--show-current")
    words = f"2 个文件还在副本里，没进 {branch}"
    app.until(lambda s: words in s["texts"] and "看改动" in s["clickable"], "输入框上方写着还有几个文件没进分支", f"open solo:{chat.id}", show=lambda s: s["texts"])
    # The sidebar's number is read on its own and can come after the words above the box.
    app.until(lambda s: {"2", "在副本里改"} <= set(s["texts"]), "侧栏那一行有数字，输入框里写着在副本里改", show=lambda s: s["texts"])
    app.do("shot chat-copy")
    groups = {"它改的 1 个", "你原来没提交、带进来的 1 个"}
    st = app.until(lambda s: groups <= set(s["texts"]), "点开看改动，分成两组", "click 看改动", show=lambda s: s["texts"])
    c("整个任务" not in st["texts"], "对话的改动不写「整个任务」")
    app.do("shot chat-copy-changes", "appearance dark", "shot chat-copy-changes-dark", "appearance light", "size 1024x768", "shot chat-copy-small", "size 1100x720")
    c(all(drawn(app.picture(p)) for p in ("chat-copy-start", "chat-copy", "chat-copy-changes", "chat-copy-changes-dark", "chat-copy-small")), "浅色、深色、小窗口（chat-copy-changes.png、chat-copy-changes-dark.png）")
    fits(app, c, "副本里的改动")

    copy = chat.workdir()
    git("add", "-A", at=copy)
    git("-c", "user.name=e2e", "-c", "user.email=e2e@example.com", "commit", "-qm", "total", at=copy)
    git("checkout", "-q", "HEAD", "--", "pay.ts")
    git("merge", "-q", "--ff-only", git("rev-parse", "HEAD", at=copy))
    st = app.until(lambda s: not any("还在副本里" in x for x in s["texts"]), "在终端里合并以后，提示消失", "reload", show=lambda s: s["texts"])
    c(os.path.exists(os.path.join(folder, "total.ts")) and git("status", "--porcelain") == "", "改动和原来没提交的都在用户的分支上")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，也没出错（{st['unknown']}，{st['problems']}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    chat.act("message", member="lead", text="[write more.ts] 再改")
    wait(lambda: any("[write more.ts] 再改" in e["data"].get("text", "") for e in chat.has("member.message")), "合并以后接着改", 60)
    english = wait(lambda: ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=en")["page"]["copy"]["left"], "又有没进分支的", 30)["text"]
    app.until(lambda s: english in s["texts"], "英文的提示", f"open solo:{chat.id}", show=lambda s: s["texts"])
    app.do("click Changes", "shot chat-copy-english")
    c(drawn(app.picture("chat-copy-english")), f"英文（{english}，chat-copy-english.png）")


@scenario("pi-failed", beside=True)
def pi_failed(ctx, c):
    """Pi 的模型接口报错：对话写明原因和怎么处理，不只写「没有回复」，也不露出密钥；离开再回来原因还在，下一轮成功后只留在那一轮的位置"""
    stand_in_runtime(ctx.home, "pi", *FIXED_RUNTIMES["pi"])
    ctx.serve()
    ctx.hire()
    agent = ctx.api("POST", "/api/setup/agents", {"id": "pi-e2e", "name": "Pi", "kind": "pi", "auth": "apikey", "api": "openai-completions",
                                                  "baseUrl": "http://127.0.0.1:9/v1", "apiKey": "e2e-key", "model": "stand-in", "envText": f"FAKE_DIR={ctx.fake.dir}"})
    pi = ctx.api("POST", "/api/setup/employees", {"id": "pi", "name": "小派", "duty": "写笔记", "agent": agent["id"]})["id"]
    chat = ctx.open_chat(pi)
    app = ctx.open()
    app.ready()
    # Read before the turn fails: the app opens the session of a chat it has just read, and one opened so after the failure is not opened again below.
    app.until(lambda s: s["run"]["loaded"], "对话读完了", f"open solo:{chat.id}")
    chat.act("message", text="[pi-fail:badkey]", member="lead")
    st = app.until(lambda s: any("Pi 没有登录，或凭据失效了" in t for t in s["texts"]), "对话写明 Pi 的凭据失效", show=lambda s: s["texts"])
    app.do("shot pi-failed")
    c(drawn(app.picture("pi-failed")) and not any("sk-stand-in" in t or "没有回复" in t for t in st["texts"]), "写着原因，没有密钥，也没有「没有回复」（pi-failed.png）")
    # Coming back opens the session again: the notice over the composer and the line at the turn both still say why.
    told = lambda s: [t for t in s["texts"] if "Pi 没有登录，或凭据失效了" in t]
    opened = lambda: len(chat.has("member.status", data__note="session_open"))
    before = opened()
    app.do("open inbox")
    st = app.until(lambda s: opened() > before and len(told(s)) == 2 and "上一轮没有成功" in "".join(s["texts"]), "离开再回来，两处都还写着原因", f"open solo:{chat.id}", show=lambda s: s["texts"])
    app.do("shot pi-failed-again")
    c(drawn(app.picture("pi-failed-again")), f"会话重新打开了，原因还在（{told(st)}，pi-failed-again.png）")
    chat.act("message", text="换好了", member="lead")
    app.until(lambda s: chat.has("member.message") and len(told(s)) == 1 and told(s)[0].startswith("✕"), "下一轮成功后，只有那一轮的位置还写着原因", show=lambda s: s["texts"])


@scenario("chat-edits", beside=True)
def chat_edits(ctx, c):
    """对话里改了的文件：回复下列出每个文件和行数，点开就看到改了哪几行；工作过程里的调用直接看得到，还能打开它提到的文件"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "project": project, "text": "记一笔 [change 账目.md,b.txt,c.txt,d.txt,e.txt]"})["id"]
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{talk}")
    st = app.until(lambda s: "改了 5 个文件" in s["texts"], "回复下写着改了几个文件", show=lead)
    c({"账目.md +2 −0", "d.txt +2 −0", "还有 1 个", "看改动"} <= set(st["clickable"]) and "e.txt +2 −0" not in st["clickable"], "先列四个，每个写着加减的行数")
    lines = "1  +第一行\n2  +第二行"
    st = app.do("click 还有 1 个")
    c("e.txt +2 −0" in st["clickable"] and lines not in st["texts"], "点开剩下的一个，改的行还收着")
    st = app.do("click 账目.md +2 −0", "shot edits")
    c(lines in st["texts"], "点开文件，看到加的两行和行号")
    app.do("appearance dark", "shot edits-dark", "appearance light")
    c(drawn(app.picture("edits")) and drawn(app.picture("edits-dark")), "改了的文件，浅色和深色（edits.png、edits-dark.png）")
    fits(app, c, "改了的文件")
    app.do("click 账目.md +2 −0", "click 展开这一轮的工作过程")
    st = app.until(lambda s: "改 账目.md" in s["clickable"], "展开这一轮，看到改文件的调用", show=lambda s: s["clickable"])
    app.do("shot edit-call")
    c(st["texts"].count(lines) == 5 and "账目.md:1" in st["clickable"], "每次改文件直接看到改的行，也有它提到的文件")
    st = app.do("click 改 账目.md")
    c(st["texts"].count(lines) == 4, "点一下这一行，改的行收起来")
    app.do("click 改 账目.md")
    app.do("click 账目.md:1")
    st = app.until(lambda s: s["windows"], "点文件名，在单独的窗口里打开")
    c(any("账目.md" in w for w in st["windows"]), f"打开的是这个文件（{len(st['windows'])} 个窗口）")
    c(drawn(app.picture("edit-call")), "调用里的改动（edit-call.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("chat-turns")
def chat_turns(ctx, c):
    """对话里进行中的一轮展开，做完收成一行：改动带行号，命令和输出分开，只留最后 16 行，能看全部，失败写退出码；思考的小标题写在「正在工作」那一行；上翻时不收"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    talk = ctx.api("POST", "/api/start", {"who": {"employee": ctx.employee}, "project": project, "text": "[patch] 改账本"})["id"]
    go = os.path.join(ctx.fake.dir, "patch-go")
    app = ctx.open()
    app.ready()
    head = lambda s: [r for r in lead(s)["rows"] if r["kind"] == "head"][-1]  # noqa: E731
    tail = lambda s: next(t for t in reversed(s["texts"]) if t.startswith("test ledger::case_"))  # noqa: E731
    runs = lambda s: head(s)["running"] and "case_40 " in tail(s)  # noqa: E731
    app.do("appearance light", f"open solo:{talk}")
    st = app.until(runs, "测试跑了一半", show=lambda s: (lead(s)["rows"][-4:], s["texts"][-20:]))
    kinds = [r["kind"] for r in lead(st)["rows"]]
    c(head(st)["open"] is True and kinds[kinds.index("head") + 1:] == ["activity", "text", "activity", "activity", "activity"], f"进行中的一轮展开，按先后排（{kinds}）")
    c(head(st)["heading"] == "核对账本的合计" and any("核对账本的合计" in t for t in st["texts"]), "思考的小标题写在「正在工作」那一行")
    c("$ cargo test ledger" in st["texts"] and [x.split()[1] for x in tail(st).splitlines()] == [f"ledger::case_{n}" for n in range(25, 41)] and "全部输出" in st["clickable"],
      f"命令一行，下面是输出的最后 16 行（{tail(st).splitlines()[:1]}）")
    c(any("41  +fn line_41()" in t for t in st["texts"]) and "显示全部 30 行" in st["clickable"], "改动带行号；30 行的新文件先显示开头")
    app.do("shot turn", "appearance dark", "shot turn-dark", "appearance light")
    st = app.do("click 显示全部 30 行", "click 全部输出", "shot turn-whole")
    c("收起" in st["clickable"] and "全部输出" not in st["clickable"] and any("30  +// 第 30 行" in t for t in st["texts"]), "整个改动和整段输出都能看")
    app.do("click 收起")
    fits(app, c, "进行中的一轮")

    open(go, "w").close()
    st = app.until(lambda s: not head(s)["running"] and head(s)["open"] is False and replies(s), "做完收成一行", show=lead)
    kinds = [r["kind"] for r in lead(st)["rows"]]
    c(sorted(k for k in kinds[kinds.index("head") + 1:] if k != "item") == ["edits", "reply"], f"回答和改动卡片留在外面（{kinds}）")
    app.do("shot turn-over", "click 展开这一轮的工作过程")
    st = app.until(lambda s: any("退出码 101" in t for t in s["texts"]), "点开，失败的命令写着退出码", "shot turn-failed")
    c(any(t.endswith("test ledger::total ... FAILED") for t in st["texts"]), "输出的最后一行还在")
    c(all(drawn(app.picture(x)) for x in ("turn", "turn-dark", "turn-whole", "turn-over", "turn-failed")), "进行中和做完的一轮（turn*.png）")

    # Read further up as it ends: nothing moves. Back at the newest, it folds.
    app.do("draft member:lead [patch] 往上翻着", "press return")
    app.until(lambda s: runs(s) and s["run"]["conversation"]["below"] < 2, "又跑了一半")
    app.do("wheel 3")
    time.sleep(1)
    before = app.do()["run"]["conversation"]
    open(go, "w").close()
    st = app.until(lambda s: not head(s)["running"], "翻上去的时候做完")
    time.sleep(1)
    st = app.do("shot turn-read")
    after = st["run"]["conversation"]
    c(not before["following"] and head(st)["open"] is True and abs(after["top"] - before["top"]) < 2, f"往上翻着时做完，这一轮不收，看着的地方不动（{before['top']:.0f} 到 {after['top']:.0f}）")
    back = next(b for b in ("有新消息", "回到最新") if b in st["clickable"])
    app.do(f"click {back}")
    st = app.until(lambda s: head(s)["open"] is False and s["run"]["conversation"]["below"] < 2, "回到最新一行才收起来", show=lambda s: (head(s), s["run"]["conversation"]))
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("chat-reading")
def chat_reading(ctx, c):
    """往上翻着读时页面不跳：只有回复的一轮做完、下一轮说完，看着的地方和正在读的长回复都不动，回到最新才收；失败的编辑写出原因；审批的长改动写出还有几行没显示"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    chat = ctx.open_chat(ctx.employee)
    app = ctx.open()
    app.ready()
    app.do("appearance light", f"open solo:{chat.id}")
    page = lambda s: s["run"]["conversation"]  # noqa: E731
    running = lambda s: any(r["kind"] == "head" and r["running"] for r in lead(s)["rows"])  # noqa: E731
    chat.act("message", text="[stream] 长回复", member="lead")
    app.until(lambda s: running(s) and page(s)["top"] > 120, "回复写得比窗口长", show=page)
    app.do("wheel 3")
    time.sleep(0.5)
    before = page(app.do())
    st = app.until(lambda s: not running(s) and replies(s), "翻上去的时候做完", show=lead)
    time.sleep(1)
    after = page(app.do("shot reading-over"))
    c(not before["following"] and abs(after["top"] - before["top"]) < 2, f"只有回复的一轮做完，看着的地方不动（{before['top']:.0f} 到 {after['top']:.0f}）")
    chat.act("message", text="下一件", member="lead")
    st = app.until(lambda s: len(replies(s)) == 2 and not running(s), "下一轮也说完", show=replies)
    time.sleep(1)
    after = page(app.do("shot reading-next"))
    c("第 40 行" in replies(st)[0] and abs(after["top"] - before["top"]) < 2, f"正在读的长回复还是全文，看着的地方不动（{before['top']:.0f} 到 {after['top']:.0f}）")
    app.do(f"click {next(b for b in ('有新消息', '回到最新') if b in st['clickable'])}")
    app.until(lambda s: "第 40 行" not in replies(s)[0] and page(s)["below"] < 2, "回到最新，上一条长回复才只留开头", show=replies)

    chat.act("message", text="[edit-fails] 改合计", member="lead")
    app.until(lambda s: len(replies(s)) == 3 and not running(s), "改文件失败", show=lead)
    app.do("click 展开这一轮的工作过程")
    st = app.until(lambda s: any("String to replace not found in file." in t for t in s["texts"]), "失败的编辑写着原因", show=lambda s: s["texts"][-20:])
    app.do("shot edit-fails")
    c(any("fn total() -> u32 { 0 }" in t for t in st["texts"]), "要改的内容也在")
    c(not [r for r in lead(st)["rows"] if r["kind"] == "edits"] and not any(t.startswith("改了 ") for t in st["texts"]), "没改成的文件不算改动")

    chat.act("message", text="[ask-diff:700] 写个长文件", member="lead")
    st = app.until(lambda s: any("行没有显示" in t for t in s["texts"]), "审批的长改动写着还有几行没显示", show=lambda s: s["texts"][-20:])
    app.do("shot ask-diff", "appearance dark", "shot ask-diff-dark", "appearance light")
    c(next(t for t in st["texts"] if "行没有显示" in t).startswith("下面的改动还有 100 行"), "服务端只给 600 行，改动上面写着还差 100 行")
    c(all(drawn(app.picture(x)) for x in ("reading-over", "reading-next", "edit-fails", "ask-diff", "ask-diff-dark")), "往上翻着、失败的编辑、长改动的审批（reading-*.png、edit-fails.png、ask-diff*.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
