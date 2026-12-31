"""What an agent hands over: the lead's delivery, the pages it published, and the documents it wrote."""

import os
import struct
import subprocess
import time
import zlib

from app import drawn
from lib import subtask, wait
from scenarios import leave, scenario

REPORT = "## 结论\n季度报告写好了，**结论**在报告里。\n\n## 改了什么\n- notes.md 写了一份笔记 [artifact]"


def png(w, h):
    """A picture of one color."""
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress((b"\0" + b"\x38\x79\x4f" * w) * h)) + chunk(b"IEND", b"")


def card(s):
    return (s.get("part") or {}).get("delivery") or {}


@scenario("delivery", beside=True)
def delivery(ctx, c):
    """交付卡：结论、报告、改的文件和服务端一致；「打开」在浏览器里打开服务端给的地址，没有给别的设备的链接；又开始干活时折成一行；没完成的交付写明等你，留下的提问在卡片上答"""
    ctx.serve()
    t = ctx.team("delivery", lead="claude", members=("m1",), script={"T1": ["write:notes.md"]})
    run = t.run("写一份季度报告")
    run.lead()
    app = ctx.open()
    app.ready()
    st = app.do(f"part delivery run:{run.id} member:lead")
    c(not card(st), "还没交付时没有卡片")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.wait_event("subtask.succeeded", subtask="T1")
    first = run.finish(REPORT)["data"]

    def served():
        return ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=member:lead")

    st = app.until(lambda s: card(s).get("n") == 1 and card(s)["reports"], "交付出现在卡片上")
    view = served()
    reports = view["page"]["changes"]["reports"]
    c(card(st)["headline"] == first["headline"] and card(st)["full"] == view["review"]["full"] and card(st)["reports"] == [r["title"] for r in reports] == ["季度报告"],
      f"结论和报告与服务端一致（{card(st)}）")
    shown = {view["page"]["changes"]["files"], view["page"]["headings"]["result"], reports[0]["title"], reports[0]["meta"], *view["review"]["mergeNote"]}
    c(shown <= set(st["texts"]), f"页面上写着成果、报告的版本和大小、改了几个文件、结果在哪（缺 {shown - set(st['texts'])}）")
    app.do("appearance light", "size 1024x768", "shot delivery-light")
    c(drawn(app.picture("delivery-light")), "浅色，1024×768（delivery-light.png）")

    # The page: at the address the service gives.
    link = ctx.api("GET", f"{ctx.at(run.id)}/artifacts/{reports[0]['artifact']}/link")["path"]
    st = app.until(lambda s: s["opened"], "发布后在浏览器里打开报告")
    c(st["opened"] == [f"http://{ctx.addr}{link}"], f"负责人发布的报告自动在浏览器里打开一次（{st['opened']}）")
    app.do("click 打开")
    st = app.until(lambda s: len(s["opened"]) == 2, "点「打开」再在浏览器里打开报告")
    c(st["opened"][-1] == f"http://{ctx.addr}{link}", "「打开」打开的是服务端给的地址")
    c(not ctx.api("GET", "/api/meta")["system"]["features"]["otherDevices"] and "在别的设备上打开" not in st["clickable"], "Windows 上别的设备打不开它，卡片上没有那个按钮")

    st = app.do("click 看改动", "click 负责人的完整报告", "appearance dark", "shot delivery-dark")
    c(card(st)["askedForChanges"] and "notes.md 写了一份笔记 " in "".join(st["texts"]) + " ", "「看改动」去改动面板，完整报告能展开")
    c(drawn(app.picture("delivery-dark")), "深色（delivery-dark.png）")

    # More is asked: a second delivery, of this round alone.
    run.act("message", text="再补一份说明 [write extra.md]", member="lead")
    wait(lambda: len(run.has("run.delivered")) >= 2, "第二次交付")
    st = app.until(lambda s: card(s).get("n") == 2, "第二次交付")
    view = served()
    c(card(st)["count"] == 2 and card(st)["full"] == view["review"]["full"] and view["page"]["changes"]["files"] in st["texts"], f"第二次交付只列这一轮的（{view['page']['changes']['files']}）")

    # At work again the card folds to a line; interrupted by the person, it says what can be done.
    os.remove(os.path.join(t.fake.dir, "lead-go"))
    run.act("message", text="/goal 只写提纲", member="lead")
    st = app.until(lambda s: not card(s)["full"], "又开始干活，卡片折成一行")
    c(card(st)["line"] in st["texts"] and not card(st)["held"] and "看改动" not in st["clickable"], f"折起的一行写着现在到哪一步（{card(st)['line']}）")
    run.act("interrupt", member="lead")
    app.until(lambda s: card(s)["held"], "打断后等用户")
    st = app.do(f"click 第 2 次交付 {served()['page']['reviewLine']}", "shot delivery-held")
    c({"让它接着做", "按现在的样子交付", "看改动"} <= set(st["clickable"]) and drawn(app.picture("delivery-held")), "打断负责人后有两个选择，折起的交付能展开（delivery-held.png）")
    app.do("click 按现在的样子交付", "click 按现在的样子交付")
    st = app.until(lambda s: card(s).get("n") == 3, "按现在的样子交付")
    c(len(run.has("run.delivered")) == 3, "连点两下只交付一次")
    # The second click may come when the first has taken the button away. That one alone may be among what was not done.
    gone = [u for u in st["unknown"] if u.startswith("click 按现在的样子交付: ") and "no button 「按现在的样子交付」 on screen" in u][:1]
    c(st["unknown"] == gone, f"除了第二下可能已经没有按钮可点，没有做不成的（{st['unknown']}）")
    c(not st["problems"], f"执行中没有出错（{st['problems']}）")

    # One with something left: in the color of what waits for the person, with the question left open.
    left = ctx.team("left", lead="claude", members=("m1", "m2"), script={"T1": ["fail", "work-fail"], "T2": ["write:notes.md"]})
    run = left.run("写笔记，顺便做一件会失败的事")
    lead = run.lead()
    run.orchestrate(subtask("T1", left.member("m1")), subtask("T2", left.member("m2")))
    run.wait_event("subtask.succeeded", subtask="T2")
    run.read_board(lambda b: "[失败] T1" in b and "[完成] T2" in b, timeout=90)
    _, err = lead.call("ask", {"question": "要不要顺便发版？", "options": ["发", "先不发"]})
    c(not err, "负责人留下一个提问")
    run.finish("## 结论\n能做的都做了。")
    app.do(f"part delivery run:{run.id} member:lead", "appearance light")
    st = app.until(lambda s: card(s).get("n"), "没完成的交付")
    view = served()
    c(card(st)["mergeWaits"] and card(st)["waits"] and view["review"]["unresolved"] in st["texts"] and card(st)["issues"], f"写明还有什么没解决，列在一页上（{view['review']['unresolved']}）")
    c(card(st)["decisions"] == 1 and {"发", "先不发"} <= set(st["clickable"]), "留给用户的提问在交付卡上")
    app.do("shot delivery-waits")
    c(drawn(app.picture("delivery-waits")), "等用户的交付（delivery-waits.png）")
    app.do("click 先不发")
    st = app.until(lambda s: card(s)["decisions"] == 0, "答过的提问消失")
    c(run.wait_event("question.answered")["data"]["answer"] == "先不发" and st["unknown"] == gone and not st["problems"], f"在交付卡上答的提问到了服务端（{st['unknown']} {st['problems']}）")

    app.quit()
    app = ctx.open(**{"janus.language": "en"})
    app.ready()
    app.do(f"part delivery run:{run.id} member:lead", "size 720x480")
    app.until(lambda s: card(s).get("n"), "英文")
    st = app.do("shot delivery-english")
    c(drawn(app.picture("delivery-english")) and "Open" in st["clickable"] and "Open on another device" not in st["clickable"] and not st["unknown"], "英文，720×480（delivery-english.png）")


@scenario("in-folder", beside=True)
def in_folder(ctx, c):
    """没有未提交内容的仓库里直接改：开始页写明在哪改、为什么，别的任务开工后跟着变成进副本；在副本里先做完的写明在等谁，等到以后写明已合并；暂存区里另有一份版本时，交付卡写明没提交、为什么、怎么办，「改动」里写明在哪改；提交了的写明提交了什么"""
    ctx.serve()
    t = ctx.team("in-folder", lead="claude", members=("m1",), script={"T1": ["sh:one.md"], "T2": ["sh:same.txt,t2-go"]}, clean=True)
    app = ctx.open()
    app.ready()

    def line():
        return t.draft()["place"]["line"]

    before = line()
    st = app.until(lambda s: s["start"]["place"] == before, "开始页写着在哪改", "appearance light", "size 1100x720", "open start:in-folder", 'start-who {"preset": "in-folder"}', show=lambda s: s["start"])
    c(before.startswith("直接改这个文件夹") and before in st["texts"], f"没有没提交的内容：直接改（{before}）")
    app.do("shot start-in-folder")
    first = t.run("第一件事")
    first.wait_event("run.created")
    st = app.until(lambda s: "「第一件事」正在直接改" in (s["start"]["place"] or ""), "别的任务开工以后，开着的页面跟着变", show=lambda s: s["start"])
    c(st["start"]["place"] == line() and line() in st["texts"], f"再开始会进副本，写明因为谁（{line()}）")
    app.do("shot start-in-copy")
    c(drawn(app.picture("start-in-folder")) and drawn(app.picture("start-in-copy")), "开始页（start-in-folder.png、start-in-copy.png）")

    def note(run):
        return ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["review"]["mergeNote"]

    # Another team's work in the same project is done first, in its copy.
    other = ctx.team("in-folder-second", lead="claude", members=("m1",), script={"T1": ["sh:two.md"]}, clean=True)
    waits = other.run("另一件事", project=t.project["id"])
    waits.lead()
    waits.orchestrate(subtask("T1", other.member("m1")))
    waits.wait_event("subtask.succeeded", subtask="T1")
    waits.finish("另一件事做完了")
    waits.wait_status("delivered")
    app.do(f"part delivery run:{waits.id} member:lead")
    st = app.until(lambda s: card(s).get("n") == 1, "另一件事的交付")
    c(any("第一件事" in line for line in note(waits)) and set(note(waits)) <= set(st["texts"]) and not card(st)["mergeWaits"], f"先做完的写明在等谁，不叫用户处理（{note(waits)}）")
    app.do("shot delivery-in-line")

    first.lead()
    first.orchestrate(subtask("T1", t.member("m1")))
    first.wait_event("subtask.succeeded", subtask="T1")
    first.finish("第一件事做完了")
    first.wait_status("delivered")
    app.do(f"part delivery run:{first.id} member:lead")
    st = app.until(lambda s: card(s).get("n") == 1, "第一件事的交付")
    c("已提交到" in note(first)[0] and set(note(first)) <= set(st["texts"]) and not card(st)["mergeWaits"], f"写明提交到哪、提交了什么（{note(first)}）")
    app.do("shot delivery-committed")
    app.do(f"part delivery run:{waits.id} member:lead")
    st = app.until(lambda s: any("结果已合并到" in x for x in s["texts"]), "等到以后写明已合并", show=lambda s: s["texts"])
    c(set(note(waits)) <= set(st["texts"]), f"第一件事交付以后，等着的自己合并了（{note(waits)}）")

    os.remove(os.path.join(t.fake.dir, "lead-go"))
    second = t.run("第二件事")
    second.orchestrate(subtask("T2", t.member("m1")))
    # The person stages the task's file and then writes on: a commit would lose what is staged.
    second.wait_event("tool.call", subtask="T2")
    subprocess.run(["git", "-C", t.repo, "add", "same.txt"], check=True)
    with open(os.path.join(t.repo, "same.txt"), "a", encoding="utf-8") as f:
        f.write("mine\n")
    t.fake.touch("t2-go")
    second.wait_event("subtask.succeeded", subtask="T2")
    second.finish("第二件事做完了")
    second.wait_status("delivered")
    app.do(f"part delivery run:{second.id} member:lead")
    st = app.until(lambda s: card(s).get("n") == 1 and card(s)["mergeWaits"], "没提交的交付")
    c(note(second)[0] == "改动在文件夹里，还没提交" and set(note(second)) <= set(st["texts"]), f"写明没提交、为什么、怎么办（{note(second)}）")
    with open(os.path.join(t.repo, "same.txt"), encoding="utf-8") as f:
        c(f.read().splitlines() == ["T2", "mine"], "两边写的都在")
    app.do("shot delivery-uncommitted", "appearance dark", "shot delivery-uncommitted-dark", "appearance light")
    c(all(drawn(app.picture(p)) for p in ("delivery-in-line", "delivery-committed", "delivery-uncommitted", "delivery-uncommitted-dark")), "交付卡，浅色和深色（delivery-uncommitted.png）")
    app.do(f"part changes run:{second.id} member:lead")
    where = ctx.api("GET", f"{ctx.at(second.id)}/view?lang=zh")["page"]["git"]
    st = app.until(lambda s: {where["from"], where["to"]} <= set(s["texts"]), "「改动」里写着在哪改", show=lambda s: s["texts"])
    app.do("shot in-folder-changes")
    c(not st["unknown"] and not st["problems"], f"「改动」里写明在哪改、提交了没有（{where['from']} · {where['to']}，{st['problems']}）")


@scenario("documents", beside=True)
def documents(ctx, c):
    """文档：Agent 写的 Markdown 在单独的窗口里排版显示，图片画出来；链接到标题、别的文档和文件各去各处，PDF 和图片用默认应用打开，程序不会被运行，别的机器不去碰；源文本、重新读取、读不到时写明"""
    ctx.serve()
    ctx.hire()
    chat = ctx.open_chat(ctx.employee)
    chat.act("message", text="写一份 [write guide.md]", member="lead")
    wait(lambda: any("回复：写一份" in e["data"].get("text", "") for e in chat.has("member.message")), "写好文档")
    folder = chat.workdir()
    guide, following = os.path.join(folder, "guide.md"), os.path.join(folder, "下一篇.md")
    long = "\n\n".join(f"第 {i} 段，说明怎么用。" for i in range(40))
    text = f"# 指南\n\n![示意图](图.png)\n\n见[后面](#后面-的-一节)、[下一篇](下一篇.md)和[程序](run.exe)。\n\n| 项 | 数 |\n|---|--:|\n| 甲 | 1 |\n\n{long}\n\n## 后面 的 一节\n\n到了。\n\n{long}\n"
    for path, body in ((guide, text.encode()), (following, "# 下一篇\n\n第二篇的内容。\n".encode()), (os.path.join(folder, "图.png"), png(300, 120)), (os.path.join(folder, "run.exe"), b"MZ"),
                       (os.path.join(folder, "报告.PDF"), b"%PDF-1.4"), (os.path.join(folder, "页.html"), b"<p>"), (os.path.join(folder, "报告.pdf.exe"), b"MZ")):
        with open(path, "wb") as f:
            f.write(body)

    app = ctx.open()
    app.ready()

    def doc(s):
        return (s.get("part") or {}).get("doc") or {}

    app.do(f"part delivery solo:{chat.id} member:lead", "appearance light")
    app.do(f"doc {guide}")
    st = app.until(lambda s: doc(s).get("text") == text, "读到文档")
    c({"指南", "甲", "到了。"} <= set(doc(st)["words"]) and "示意图" not in doc(st)["words"], "标题、表格和正文都排出来，图片画在原处，不再是链接")
    app.do("shot-doc document-light")
    c(drawn(app.picture("document-light")), "浅色（document-light.png）")
    app.do("doc-link #后面-的-一节")
    time.sleep(0.5)
    app.do("shot-doc document-heading")
    c(drawn(app.picture("document-heading")), "链接到标题时滚到那里（document-heading.png）")

    st = app.do("doc-link run.exe")
    c([os.path.normcase(p) for p in st["revealed"]] == [os.path.normcase(os.path.join(folder, "run.exe"))] and not st["opened"], "链接到程序时只在文件资源管理器中显示，不运行")
    linked = [os.path.join(folder, name) for name in ("报告.PDF", "图.png")]
    st = app.do("doc-link 报告.PDF", "doc-link 图.png", "doc-link 页.html", "doc-link 报告.pdf.exe")
    c([os.path.normcase(p) for p in st["openedFiles"]] == [os.path.normcase(p) for p in linked], f"链接到 PDF 和图片时用默认应用打开（{st['openedFiles']}）")
    c([os.path.basename(p) for p in st["revealed"]] == ["run.exe", "页.html", "报告.pdf.exe"] and not st["opened"], f"网页和名字像 PDF 的程序只在文件资源管理器中显示（{st['revealed']}）")
    # What the person picks in its menu, and only for what does not run.
    st = app.do("doc-click 更多操作", "doc-click 用默认应用打开")
    c([os.path.normcase(p) for p in st["openedFiles"]] == [os.path.normcase(p) for p in (*linked, guide)], f"菜单里「用默认应用打开」打开的是这份文档（{st['openedFiles']}）")
    program = os.path.join(folder, "run.exe")
    app.do(f"doc {program}")
    app.until(lambda s: doc(s).get("path") == program and doc(s)["problem"], "服务端不给读程序")
    st = app.do("doc-click 更多操作", "shot-doc document-program")
    c("在文件资源管理器中显示" in doc(st)["clickable"] and "用默认应用打开" not in doc(st)["clickable"], "程序的菜单里只有在文件资源管理器中显示，不能打开（document-program.png）")
    app.do("doc-click 复制路径", f"doc {guide}")
    app.until(lambda s: doc(s).get("text") == text, "回到文档")
    st = app.do("doc-link \\\\127.0.0.1\\share\\a.md", "doc-link file://127.0.0.1/share/a.md", "doc-link ms-settings:privacy", "doc-link \\\\127.0.0.1\\share\\a.pdf")
    c(doc(st)["path"] == guide and len(st["revealed"]) == 3 and len(st["openedFiles"]) == 3 and not st["opened"], "链接到别的机器或别的应用时什么都不做")
    st = app.do("doc-link 没有.pdf", "shot-doc document-missing")
    c(any("找不到「没有.pdf」" in w for w in doc(st)["words"]) and len(st["openedFiles"]) == 3, "链接到的文件不在时，在这个窗口里写明（document-missing.png）")
    st = app.do("doc-link #后面-的-一节")
    c(not any("找不到" in w for w in doc(st)["words"]), "再点别的链接，那句话就收起")

    st = app.do("doc-click 源文本", "appearance dark", "shot-doc document-source")
    c(doc(st)["raw"] and any("# 指南" in w for w in doc(st)["words"]) and drawn(app.picture("document-source")), "源文本，深色（document-source.png）")
    with open(guide, "a", encoding="utf-8") as f:
        f.write("\n后来加的一段。\n")
    app.do("doc-click 预览", f"doc {guide}")
    app.until(lambda s: "后来加的一段。" in doc(s)["words"], "再打开时重新读取")
    c(True, "再打开同一份文档，窗口还在，内容是新的")
    app.do("doc-link 下一篇.md")
    st = app.until(lambda s: "第二篇的内容。" in doc(s).get("words", []), "链接到的文档")
    c(doc(st)["path"] == following and not st["unknown"], "链接到的 Markdown 在它自己的窗口里打开")
    os.remove(following)
    app.do(f"doc {following}")
    st = app.until(lambda s: doc(s).get("problem"), "文件不在了")
    c("读取文件失败" in " ".join(doc(st)["words"]) and "重试" in " ".join(doc(st)["words"]), f"读不到时写明原因，可以重试（{doc(st)['words']}）")
    app.do("shot-doc document-gone")


@scenario("pages")
def pages(ctx, c):
    """对话里：Agent 发布的页面自动在浏览器里打开，也是一张卡片，点「打开」再打开；回复里的链接打开 Janus 里的文档窗口，切到别的页面窗口还在；程序只在文件夹里显示；自己选的 Markdown 文件也在这样的窗口里打开"""
    ctx.serve()
    ctx.hire()
    chat = ctx.open_chat(ctx.employee)
    folder = chat.workdir()
    for name in ("run.exe", "a.pdf"):
        with open(os.path.join(folder, name), "wb") as f:
            f.write(b"MZ")
    with open(os.path.join(folder, "使用 步骤.md"), "w", encoding="utf-8") as f:
        f.write("# 使用步骤\n\n先打开，再点开始。\n")
    app = ctx.open()
    app.ready()
    app.do(f"open solo:{chat.id}", "appearance light", "size 1024x768")
    chat.act("message", text="[artifact] [write guide.md] 见[说明](guide.md)、[程序](run.exe)、[报告](a.pdf)、[步骤](使用 步骤.md)和[旧图](没有.png)", member="lead")
    st = app.until(lambda s: "季度报告" in s["texts"] and any("见" in t for t in s["texts"]), "对话里出现页面的卡片")
    published = chat.has("artifact.published")[0]["data"]["artifact"]
    app.do("shot pages")
    c(drawn(app.picture("pages")), "页面的卡片（pages.png）")
    link = ctx.api("GET", f"{ctx.at(chat.id)}/artifacts/{published}/link")["path"]
    st = app.until(lambda s: s["opened"], "发布后在浏览器里打开")
    c(st["opened"] == [f"http://{ctx.addr}{link}"], f"发布后自动在浏览器里打开一次（{st['opened']}）")
    app.do("click 打开")
    st = app.until(lambda s: len(s["opened"]) == 2, "点「打开」再在浏览器里打开")
    c(st["opened"][-1] == f"http://{ctx.addr}{link}", "「打开」打开的是服务端给的地址")
    st = app.do("link 说明")
    guide = os.path.join(folder, "guide.md")
    c([os.path.normcase(p) for p in st["windows"]] == [os.path.normcase(guide)], f"回复里的链接在自己的窗口里打开文档（{st['windows']}）")
    st = app.do("open inbox", f"open solo:{chat.id}", "link 说明")
    c(len(st["windows"]) == 1, "离开再回来，还是那一个窗口")
    st = app.do("link 程序")
    c([os.path.normcase(p) for p in st["revealed"]] == [os.path.normcase(os.path.join(folder, "run.exe"))] and len(st["opened"]) == 2, "链接到程序时只在文件资源管理器中显示")
    st = app.do("link 报告", "link 旧图")
    c([os.path.normcase(p) for p in st["openedFiles"]] == [os.path.normcase(os.path.join(folder, "a.pdf"))], f"链接到 PDF 时用默认应用打开（{st['openedFiles']}）")
    c("找不到「没有.png」" in (st["toast"] or ""), f"链接到的文件不在时写明（{st['toast']}）")
    mine = os.path.join(ctx.tmp, "我的笔记.md")
    with open(mine, "w", encoding="utf-8") as f:
        f.write("# 我的笔记\n\n不在任何项目里。\n")
    app.do(f"pick-file {mine}", "key ctrl-o")
    st = app.until(lambda s: "不在任何项目里。" in s["read"], "读到自己选的文件", show=lambda s: s["read"])
    c(len(st["windows"]) == 2, f"自己选的 Markdown 文件在另一个窗口里打开（{st['windows']}）")
    c(not st["unknown"] and not st["problems"], f"执行中没有出错（{st['unknown']} {st['problems']}）")
    app.do("link 步骤")
    app.until(lambda s: "先打开，再点开始。" in s["read"], "回复里的链接打开名字带空格的文档", show=lambda s: s["read"])
    os.remove(mine)
    app.do(f"pick-file {mine}", "key ctrl-o")
    app.until(lambda s: "找不到「我的笔记.md」，它可能被移走或删除了。" in s["read"], "文件不在了就写明", show=lambda s: s["read"])
    c(leave(app) == 0, "开着两个文档窗口也能退出")
