"""What the person answers and reviews in a task: an agent's requests, and its changes."""

import json
import os
import time
from urllib.parse import quote

from app import drawn
from lib import subtask, wait
from scenarios import leave, left_to_person, scenario, tab_to

NOTE = "补充说明，或写别的回答"


@scenario("requests")
def requests(ctx, c):
    """审批、提问、表单和负责人的决定：卡片和服务端一致，点了立刻有反馈，答复原样到 Agent；没填完不能提交，别处答过了卡片自己消失"""
    ctx.serve()
    t = ctx.team("asks", lead="claude", members=("m1", "m2", "m3"), script={"T1": ["permission-two-always"], "T2": ["elicit-choices"], "T3": ["permission-edit"]})
    run = t.run("需要用户决定的目标")
    lead = run.lead()
    run.orchestrate(*(subtask(f"T{i}", t.member(f"m{i}")) for i in (1, 2, 3)))
    text, err = lead.call("ask", {"question": "部署到哪个环境？", "options": ["测试", "生产"], "recommend": "测试"})
    c(not err, "负责人用 ask 把决定交给用户")
    first, edit = left_to_person(run, "T1", "T3").values()
    form = run.wait_event("input.requested", subtask="T2")
    asked = run.wait_event("question.escalated", actor="lead")
    keys = {name: e["data"]["key"] for name, e in (("T1", first), ("T2", form), ("T3", edit), ("lead", asked))}

    app = ctx.open()
    app.ready()

    def cards(s):
        return {x["key"]: x for x in (s.get("part") or {}).get("cards", [])}

    # Something waits, so the app opened its inbox, whose buttons have the cards' names: none of it is to be reached under them.
    app.until(lambda s: s["screen"] == "inbox" and "测试" in s["clickable"], "收件箱里也有要回答的事")

    # The edit it asks about comes with the session the view is read for.
    app.do(f"part requests run:{run.id} subtask:T3")
    st = app.until(lambda s: len(cards(s)) == 4, "四件事都有卡片")
    served = {x["key"]: x for x in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["cards"]}
    c({k: x["title"] for k, x in cards(st).items()} == {k: x["title"] for k, x in served.items()} and all(x["open"] for x in cards(st).values()),
      f"卡片的标题和服务端一致，都能答（{[x['title'] for x in cards(st).values()]}）")
    st = app.do("appearance light", "size 1024x768", "shot requests-light")
    c("收件箱" not in st["clickable"] and drawn(app.picture("requests-light")), "四张卡片，浅色，1024×768（requests-light.png）")

    st = app.do("bring 拒绝", "shot requests-approval")
    c("拒绝" in st["part"]["whole"] and drawn(app.picture("requests-approval")), "审批的命令和选项（requests-approval.png）")

    # An approval: the options are the agent's, in its order.
    labels = [a["label"] for a in served[keys["T1"]]["actions"]]
    c(set(labels) <= set(st["clickable"]) and len(labels) == 4, f"审批的按钮是 Agent 给的选项（{labels}）")
    # Two that allow for good say which is which: the longest labels there are, in the smallest window.
    long = max(labels, key=len)
    st = app.do("size 720x480", f"bring {long}", "shot requests-long-options")
    c(set(labels) <= set(st["part"]["whole"]) and not st["beyond"] and drawn(app.picture("requests-long-options")), f"选项再长也不挤出卡片，720×480（{long}，{st['beyond']}，requests-long-options.png）")
    app.do("size 1024x768")
    mine = next(x["key"] for x in cards(st).values() if x["kind"] == "approval")
    which, other = ("T1", "T3") if mine == keys["T1"] else ("T3", "T1")
    st = app.do("dock-answer allow")
    c(mine not in cards(st) or not cards(st)[mine]["open"], "审批答复后立刻不能再点")
    app.until(lambda s: mine not in cards(s), "答过的审批卡片消失")
    c(run.wait_event("subtask.succeeded", subtask=which)["data"]["summary"] == "picked a1", f"Agent 收到服务端建议的那个选项（{which}）")

    # Answered by another client: the card goes with nothing done here.
    run.act("approve", key=keys[other], subtask=other, allow=False, option="r1", label="Reject")
    app.until(lambda s: keys[other] not in cards(s), "别处答过的审批卡片自己消失")
    c(run.wait_event("subtask.succeeded", subtask=other)["data"]["summary"] == "picked r1", "别处答过的审批，应用里的卡片自己消失")

    # A decision: an option goes with what is written as its note.
    st = app.do(f"fill {NOTE} 先别发公告", "bring 回答", "shot requests-note")
    c(cards(st)[keys["lead"]]["note"] == "先别发公告" and "回答" in st["clickable"], "写了字才出现「回答」（requests-note.png）")
    app.do("click 测试")
    app.until(lambda s: keys["lead"] not in cards(s), "答过的决定卡片消失")
    said = run.wait_event("question.answered", data__key=keys["lead"])["data"]
    c("测试" in json.dumps(said, ensure_ascii=False) and "先别发公告" in json.dumps(said, ensure_ascii=False), f"选项和补充说明一起到了服务端（{said}）")

    # A form: nothing goes while something it needs is missing; a choice picked again is taken back.
    st = app.do()
    c(cards(st)[keys["T2"]]["missing"] == ["发到哪个环境"] and "提交" not in st["clickable"] and "跳过" in st["clickable"], "必填项没填时不能提交，写明缺什么")
    st = app.do("click 正式", "click 预发", "click 邮件", "click 群", "click 邮件", "click 先备份", "fill 失败后重试几次 3", "fill 发布说明 第一版", "bring 提交", "shot requests-form")
    c({"发布说明", "提交", "取消请求"} <= set(st["part"]["whole"]) and drawn(app.picture("requests-form")), "填好的表单，最后一个字段和按钮完整可见（requests-form.png）")
    # There and back, and right after something else changed on the page.
    seen = ("legible 失败后重试几次", "legible 发布说明")
    st = app.do("appearance dark", *seen, "click 先备份", "appearance light", *seen, "click 先备份", "appearance dark", *seen, "shot requests-dark", "click 提交")
    c(drawn(app.picture("requests-dark")) and not st["unknown"], f"换成深色后，填好的字也看得清（requests-dark.png，{st['unknown']}）")
    app.until(lambda s: not cards(s), "交了的表单消失")
    c(run.wait_event("subtask.succeeded", subtask="T2")["data"]["summary"] == 'accept {"backup": true, "env": "staging", "retries": 3, "tell": ["chat"], "words": "第一版"}',
      "表单的内容原样回到 Agent，没填的不带")

    # A question in words alone, in English.
    text, err = lead.call("ask", {"question": "版本叫什么？"})
    key = run.wait_event("question.escalated", actor="lead", data__question="版本叫什么？")["data"]["key"]
    st = app.until(lambda s: key in cards(s), "没有选项的提问")
    c(not err and "回答" not in st["clickable"], "没写之前「回答」点不了")
    tab_to(app, "你的回答")
    # The theme changes in the middle of writing, as Windows' own does at dusk.
    app.do("letters 冬至版", "appearance light", "legible 你的回答", "shot requests-writing", "appearance dark", "legible 你的回答", "shot requests-writing-dark", "key enter")
    app.until(lambda s: key not in cards(s), "用文字答过的提问消失")
    c("冬至版" in json.dumps(run.wait_event("question.answered", data__key=key)["data"], ensure_ascii=False), "用键盘走到输入框，写完按回车就是回答")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"执行中没有出错（{st['unknown']} {st['problems']}）")


def readable(c, st, answers, where, lines=3):
    """What waits over a composer can be read without scrolling: its title and the first lines under it, none of them cut through, and every answer to it."""
    asking = st["asking"]
    c(len(asking) == 1 and asking[0]["title"] and asking[0]["lines"] >= min(lines, asking[0]["of"]) and not asking[0]["cut"],
      f"{where}：不滚动就看得到标题和下面至少 {lines} 行，没有切到半行（{asking}）")
    c(set(answers) <= set(asking[0]["whole"]), f"{where}：每个选项也都看得见（缺 {set(answers) - set(asking[0]['whole'])}）")
    c(asking[0]["lines"] == asking[0]["of"] or "还有内容，往下看" in asking[0]["whole"], f"{where}：没显示完时写着还有内容")


def reasoned(c, st, where):
    """Why it asks is read without scrolling too: what the options mean comes after it."""
    read = [t for asking in st["asking"] for t in asking["read"]]
    c(any(t.startswith("来自：") for t in read) and any(t.startswith("原因：") for t in read), f"{where}：不滚动就看得到来自谁、为什么问（{read}）")


@scenario("answering")
def answering(ctx, c):
    """在真实对话里答审批：卡片在输入框上方，长的在原地滚动；没写字时 Ctrl+Enter 批准、Ctrl+Backspace 拒绝，正写着字时不会误答"""
    ctx.serve()
    ctx.hire()
    chat = ctx.open_chat(ctx.employee)
    app = ctx.open()
    app.ready()

    def lead(s):
        return ((s.get("run") or {}).get("conversations") or {}).get("member:lead") or {}

    def waits(s):
        return [r["key"] for r in lead(s).get("requests", [])]

    def answers():
        return [(e["type"], e["data"]["key"]) for kind in ("approval.granted", "approval.denied") for e in chat.has(kind)]

    app.do(f"open solo:{chat.id}", "appearance light", "size 1024x768")
    chat.act("message", member="lead", text="[ask-diff] 写个长文件")
    st = app.until(lambda s: waits(s) and any("在输入框上方" in t for t in s["texts"]), "审批出现在输入框上方，对话里留一行写明在哪里处理")
    key = waits(st)[0]
    served = next(x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if x["key"] == key)
    c(served["title"] in st["texts"] and {a["label"] for a in served["actions"]} <= set(st["clickable"]), f"卡片和选项与服务端一致（{served['title']}）")
    readable(c, app.do("shot answering"), {a["label"] for a in served["actions"]}, "1024×768，浅色", lines=8)
    c(drawn(app.picture("answering")), "浅色，1024×768（answering.png）")

    # With something written the two keys are the draft's.
    st = app.do("type 等等", "press command-return")
    app.until(lambda s: lead(s)["draft"] == "", "写着字时 Ctrl+Enter 发的是消息")
    st = app.do("type word", "press command-backspace")
    c(lead(st)["draft"] == "" and waits(st) == [key] and not answers(), "写着字时，这两个键只管文字，审批还在等")
    sent = lead(st)["onTheirWay"]
    # Held down it deletes word after word, and is still down when nothing is left.
    st = app.do("type one two three", "press command-backspace-held")
    c(lead(st)["draft"] == "", f"按住 Ctrl+Backspace 一路删空（剩下「{lead(st)['draft']}」）")
    c(waits(st) == [key], f"删空以后审批还在等（{waits(st)}）")
    c(not answers(), f"没有误答成拒绝（{answers()}）")
    st = app.do("press command-return")
    c(lead(st)["onTheirWay"] in (sent, []), f"空着时 Ctrl+Enter 没有发出消息（{lead(st)['onTheirWay']}）")
    app.until(lambda s: not waits(s), "空着时 Ctrl+Enter 答了审批")
    c(wait(answers, "审批有了结果") == [("approval.granted", key)], "服务端记下的是批准")

    chat.act("message", member="lead", text="[ask-diff] 再写一个")
    st = app.until(lambda s: waits(s) and waits(s) != [key], "第二个审批")
    key = waits(st)[0]
    st = app.do("appearance dark", "size 720x480", "shot answering-dark")
    offered = {a["label"] for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if x["key"] == key for a in x["actions"]}
    readable(c, st, offered, "720×480，深色")
    c(drawn(app.picture("answering-dark")), "深色，720×480（answering-dark.png）")
    st = app.do("click 在对话里看", "shot answering-asked")
    readable(c, st, offered, "720×480，对话滚到那一步")
    seen = st["asking"][0]["lines"]

    def turn(label, shot=""):
        app.do(f"click {label}")
        # It scrolls there.
        time.sleep(0.6)
        return app.do(*[f"shot {shot}"] if shot else [])

    st = turn("还有内容，往下看", "answering-more")
    now = st["asking"][0]
    c(now["lines"] >= 3 and not now["cut"] and offered <= set(now["whole"]), f"点了往下翻，看到的都是整行，选项还在（answering-more.png，{st['asking']}）")
    # In a larger window, page after page to the end and back to the first.
    pages = [app.do("size 1024x768")["asking"][0]]
    while len(pages) < 60 and "看完了，回到开头" not in pages[-1]["whole"]:
        pages.append(turn("还有内容，往下看")["asking"][0])
    app.do("shot answering-end")
    c("看完了，回到开头" in pages[-1]["whole"] and all(p["lines"] >= 8 and not p["cut"] for p in pages[1:]), f"一页页翻到最后，每页都是整行（{[(p['lines'], p['cut']) for p in pages]}，answering-end.png）")
    c(seen + sum(p["lines"] for p in pages) >= now["of"], f"没有漏掉的行（共 {now['of']} 行）")
    readable(c, turn("看完了，回到开头", "answering-top"), offered, "回到开头，1024×768", lines=8)
    app.do("press command-backspace")
    app.until(lambda s: not waits(s), "空着时 Ctrl+Backspace 答了审批")
    c(wait(lambda: [a for a in answers() if a[1] == key], "第二个审批有了结果") == [("approval.denied", key)], "服务端记下的是拒绝")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"执行中没有出错（{st['unknown']} {st['problems']}）")


@scenario("settled-elsewhere")
def settled_elsewhere(ctx, c):
    """回答写到一半，在别处答掉了：对话里成员的表单、负责人的提问都不能再写，写了的字移到输入框，接在原来那句后面，并说一句；接着打的字不进另一个提问"""
    ctx.serve()
    t = ctx.team("settled", lead="claude", members=("m1", "m2"), script={"T1": ["elicit"], "T2": ["elicit"]})
    run = t.run("先问清楚再做")
    lead = run.lead()
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    # Both ask at once: the one that asked first is above.
    first = min((run.wait_event("input.requested", subtask=id_) for id_ in ("T1", "T2")), key=lambda e: e["seq"])
    app = ctx.open()
    app.ready()

    def talk(s):
        return s["run"]["conversations"]["member:lead"] if s["run"] and s["run"]["loaded"] else {"draft": ""}

    def written(s, name):
        return [f["text"] for f in s["fields"] if f["name"] == name]

    # What a member asks is in the conversation, where it asked.
    app.until(lambda s: written(s, "Name") == ["", ""], "两个成员的表单在负责人的对话里", "appearance light", f"open run:{run.id}", show=lambda s: s["fields"])
    st = app.do("draft member:lead 还有一件", "fill Name 写到一半", "shot settled-writing")
    c(written(st, "Name") == ["写到一半", ""], f"写在第一张里（{written(st, 'Name')}）")
    run.act("input", key=first["data"]["key"], subtask=first["subtask"], action="decline")
    st = app.until(lambda s: written(s, "Name") == [""], "别处答掉的那张消失，另一张还空着", show=lambda s: s["fields"])
    draft = "还有一件\nName：写到一半"
    c(talk(st)["draft"] == draft, f"写了一半的字移到输入框，接在原来那句后面（{talk(st)['draft']!r}）")
    c("这个请求不用回答了，你写的已移到输入框" in st["toasts"], "说了一句字到哪去了")

    # What the lead asks is in the conversation too, each where it asked.
    asked = []
    for question in ("部署到哪个环境？", "什么时候发？"):
        _, err = lead.call("ask", {"question": question, "options": ["甲", "乙"]})
        c(not err, f"负责人提问：{question}")
        asked.append(run.wait_event("question.escalated", data__question=question)["data"]["key"])
    app.until(lambda s: written(s, NOTE) == ["", ""], "负责人的两个提问在对话里", show=lambda s: s["fields"])
    app.do("focus member:lead")
    tab_to(app, NOTE, "shift-tab")
    st = app.do("letters abc", "shot settled-asked")
    c(sorted(written(st, NOTE)) == ["", "abc"], f"正写着其中一个的回答（{written(st, NOTE)}）")
    run.act("answer", key=asked[written(st, NOTE).index("abc")], answer="甲")
    st = app.until(lambda s: written(s, NOTE) == [""], "别处答掉的提问不能再写，另一个还空着", show=lambda s: s["fields"])
    c(talk(st)["draft"] == draft + "\nabc", f"写的字也移到输入框（{talk(st)['draft']!r}）")
    st = app.do("letters-anywhere xyz", "shot settled-kept")
    c(written(st, NOTE) == [""], f"接着打的字没有进另一个提问（{written(st, NOTE)}，settled-writing.png、settled-asked.png、settled-kept.png）")
    c(all(drawn(app.picture(p)) for p in ("settled-writing", "settled-asked", "settled-kept")) and not st["unknown"] and not st["problems"], f"没有不认的命令，也没出错（{st['unknown']} {st['problems']}）")
    leave(app)
    t.fake.finish_lead("停在这里")


@scenario("changes", beside=True)
def changes(ctx, c):
    """看改动：三千个文件也只画看得见的几行，可按路径搜索，后面的文件点开再读；点一行写评论，一起发给负责人或做的人；单独窗口、深浅色；对话列出它改的文件"""
    ctx.serve()
    t = ctx.team("changes", lead="claude", members=("m1",), script={"T1": ["many:3000"]})
    run = t.run("生成一批文件")
    run.lead()
    run.orchestrate(subtask("T1", t.member("m1")))
    run.wait_event("subtask.succeeded", subtask="T1")
    path = wait(lambda: [a for a in run.has("output.created", subtask="T1") if a["data"]["kind"] == "subtask_changes"], "T1 的 diff")[0]["data"]["path"]
    served = ctx.api("GET", f"{ctx.at(run.id)}/diff?path={quote(path)}")
    files = served["files"]
    first, later = files[0]["hunks"][0]["lines"], next(f for f in files if f["hunks"] is None)

    app = ctx.open()
    app.ready()

    def review(s):
        return (s.get("part") or {}).get("review") or {}

    app.do(f"part changes run:{run.id} member:lead")
    st = app.until(lambda s: review(s).get("path") == path and review(s)["files"], "读到 T1 的 diff")
    r = review(st)
    lines = lambda f: None if f["hunks"] is None else sum(len(h["lines"]) for h in f["hunks"])  # noqa: E731
    c([(f["id"], f["path"], f["shown"], f["cut"]) for f in r["files"]] == [(f["id"], f["path"], lines(f), f["cut"]) for f in files]
      and (r["total"], r["matched"]) == (served["total"], served["matched"]) == (3001, 3001) and r["searchable"] and "500" in r["heading"],
      f"列出的文件和行数与服务端一致，可以搜索（{r['heading']}）")
    c(r["rows"] > 2000 and 0 < r["drawn"] < 200, f"{r['rows']} 行里只画了 {r['drawn']} 行")
    app.do("appearance light", "size 1024x768", "shot changes-light")
    c(drawn(app.picture("changes-light")), "大 diff，浅色，1024×768（changes-light.png）")

    # A comment on a line, and one begun and left.
    st = app.do(f"row line {first[1]['id']}", "fill 这一行要怎么改 这里为什么要生成 🤔", "shot changes-writing", "click 加上评论")
    c(review(st)["comments"] == 1 and review(st)["editing"] is None and not st["unknown"], f"评论加上了（{st['unknown']}）")
    st = app.do(f"row line {first[2]['id']}", "fill 这一行要怎么改 没写完", f"row line {first[3]['id']}", "shot changes-comments")
    c(review(st)["comments"] == 1 and "没写完" not in json.dumps(run.events(), ensure_ascii=False), "没写完的评论留在那一行，不算数（changes-comments.png）")
    app.do(f"row comment {first[2]['id']}", "click 取消")

    # Files past the first ones.
    app.do(f"row file {later['id']}")
    st = app.until(lambda s: next(f for f in review(s)["files"] if f["id"] == later["id"])["shown"] == 10, "点开后面的文件读到它的改动")
    c(True, f"列表里没带改动的文件点开后读到 10 行（{later['path']}）")
    app.do("fill 按路径搜索文件 F02999")
    st = app.until(lambda s: [f["path"] for f in review(s)["files"]] == ["gen/f02999.txt"] and review(s)["files"][0]["shown"] == 10, "按路径搜索")
    c(review(st)["comments"] == 1, "搜索找到列表以外的文件，写好的评论还在")
    app.do("shot changes-search")
    app.do("fill 按路径搜索文件 ")
    app.until(lambda s: len(review(s)["files"]) == 500, "清空搜索回到前 500 个")

    # In a window of its own: the same review.
    st = app.do("click 在单独的窗口里审阅", "appearance dark", "shot changes-dark", "shot-review changes-window")
    c(review(st)["window"] and drawn(app.picture("changes-window")) and drawn(app.picture("changes-dark")), "单独的窗口，深色（changes-window.png、changes-dark.png）")

    # Sent: the server's words, to the lead, then to the one who did it.
    app.do("fill 总体意见（可选） 总的还行", "click 一起发给负责人")
    st = app.until(lambda s: review(s)["comments"] == 0, "发出去的评论清空")
    said = wait(lambda: [e for e in run.has("user.message") if "这里为什么要生成 🤔" in e["data"].get("text", "")], "评论发给负责人")[0]["data"]
    c("gen/a-big.txt 第 2 行" in said["text"] and "总的还行" in said["text"] and review(st)["sent"] == "已发给负责人", f"负责人收到带文件和行号的意见（{review(st)['sent']}）")
    name = f"{t.name} m1"
    app.do(f"row line {first[0]['id']}", "fill 这一行要怎么改 换个名字", "click 加上评论", f"click 发给 {name}")
    st = app.until(lambda s: review(s)["comments"] == 0, "发给做的人")
    said = wait(lambda: [e for e in run.has("user.message") if "换个名字" in e["data"].get("text", "")], "评论发给做的人")[0]
    c(t.member("m1") in json.dumps(said, ensure_ascii=False) and review(st)["sent"] == f"已发给 {name}", "做这个子任务的人收到意见")

    # A chat: what its one person changed, to read.
    chat = ctx.open_chat(t.member("m1"))
    st = app.do(f"part changes solo:{chat.id} member:lead", "shot changes-none")
    c(review(st) == {"edited": []}, "还没改文件的对话是空状态（changes-none.png）")
    chat.act("message", text="记一笔 [change notes.md]", member="lead")
    st = app.until(lambda s: review(s).get("edited"), "对话列出它改的文件")
    edited = ctx.api("GET", f"{ctx.at(chat.id)}/view?session=member:lead")["sessions"]["member:lead"]["edited"]
    c([(f["path"], f["added"], f["removed"]) for f in review(st)["edited"]] == [(f["path"], f["added"], f["removed"]) for f in edited] and "notes.md" in " ".join(st["texts"]), f"和服务端一致（{edited}）")
    st = app.do("shot changes-chat")
    c(not st["unknown"] and not st["problems"], f"执行中没有出错（{st['unknown']} {st['problems']}）")

    # In English, in the narrowest window.
    app.quit()
    app = ctx.open(**{"janus.language": "en"})
    app.ready()
    app.do(f"part changes run:{run.id} member:lead", "size 720x480")
    st = app.until(lambda s: review(s)["heading"].startswith("Files: 3001"), "英文")
    st = app.do("shot changes-english")
    c(drawn(app.picture("changes-english")) and "Review in Its Own Window" in st["clickable"] and not st["unknown"], "英文，720×480（changes-english.png）")


@scenario("undrawable", beside=True)
def undrawable(ctx, c):
    """窗口里有一处画不出来：应用不退出，写明出了错、可以反馈，日志里有原因；画出来之后说明自己消失"""
    ctx.serve()
    app = ctx.open()
    app.ready()
    app.do("undrawable")
    st = app.until(lambda s: s["problems"], "说明有一处没能显示")
    c([p["title"] for p in st["problems"]] == ["窗口里有一处没能显示"] and "详细信息" in st["texts"], "写明出了什么事，能看详细信息")
    app.do("shot undrawable")
    noted = os.path.join(ctx.home, "logs", "app.log")
    with open(noted, encoding="utf-8") as f:
        said = f.read()
    c(said.count("InvalidOperationException: undrawable") == 1, "日志里写了一次原因")
    st = app.until(lambda s: not s["problems"], "画出来之后说明消失")
    st = app.do("open inbox")
    c(st["screen"] == "inbox" and not st["unknown"], "应用还能用")
    # Meant here; anywhere else it fails the scenario (`product.py`).
    os.remove(noted)
