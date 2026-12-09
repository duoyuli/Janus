"""A workspace's team memory: notes kept through the janus tools, read by later runs, kept to their workspace, consolidated."""

import os

from app import drawn
from lib import task, wait
from scenarios import scenario


def by_id(rows, id_):
    return next(m for m in rows if m["id"] == id_)


@scenario("memory")
def memory(ctx, c):
    """团队记忆：负责人和协作者用 remember 记笔记，记下是谁在哪个任务里写的、依据哪些文件，用户的要求记成偏好；recall 按 id 读、按词搜，读到依据的文件变没变，交给会话的笔记记在事件里；新笔记和旧笔记相近时提醒；不收空笔记、未知类型和像凭据的内容；别的工作区的笔记读不到也改不了；只有整理能删笔记；协作者的会话和之后任务的负责人只拿到用法，需要时按关键词检索笔记；你改过的笔记算你的，整理不能改也不能删；笔记留着历史版本，可以恢复；现在整理开一个负责人的整理会话，只有记忆工具，同一时间只有一个；整理把一条并进另一条，来源算到那一条上；整理一轮后记下改了什么、已交付，收件箱里出现「团队记忆整理好了」；整理页逐条列出改了什么，可以整次撤销；应用的工作区页（笔记、来源、检索次数、整理删掉的、整理）、笔记的表单和整理页都与服务端一致"""
    t = ctx.team("memory", members=("m1",), script={"T1": ["hold:t1-go"]})
    other = ctx.team("memory-b", members=("m1",))
    ws = t.ws["id"]

    def notes(w=ws):
        return ctx.api("GET", f"/api/workspaces/{w}/memories")["memories"]

    def zh(w=ws):
        """The notes as the server words them in Chinese, whatever the app's language."""
        return ctx.api("GET", f"/api/workspaces/{w}/memories?lang=zh")

    # Another workspace's note, written by its own lead.
    rb = other.run("别的工作区的目标")
    text, err = rb.lead().call("remember", {"kind": "fact", "title": "别的工作区的事", "hook": "只属于 memory-b", "body": "b"})
    c(not err, f"另一个工作区的负责人记下一条笔记（{text[:30]}）")
    foreign = notes(other.ws["id"])[0]["id"]

    r = t.run("整理测试命令")
    lead = r.lead()
    names = lead.tools()
    c("recall" in names and "remember" in names and "forget" not in names, f"负责人能读写团队记忆，不能删（{names}）")
    text, err = lead.call("remember", {"kind": "howto", "title": "怎么跑测试", "hook": "先装依赖再跑测试", "body": "运行 just setup，再运行 just test。"})
    c(not err, f"负责人记下一条笔记（{text[:30]}）")
    r.orchestrate(task("T1", t.member("m1")))
    t1 = t.fake.board(r.id, "T1")
    text, err = t1.call("remember", {"kind": "pitfall", "title": "端口被占用", "hook": "别用 7878", "body": "测试一律用空闲端口。"})
    c(not err, f"协作者记下一条笔记（{text[:30]}）")
    saved = notes()
    by_title = {m["title"]: m for m in saved}
    howto, pitfall = by_title.get("怎么跑测试"), by_title.get("端口被占用")
    c(len(saved) == 2 and howto and pitfall and howto["who"] == "lead" and howto["run"] == r.id and pitfall["who"] == t.member("m1")
      and pitfall["author"] == "memory m1" and pitfall["runGoal"] == "整理测试命令",
      "每条笔记记着是谁在哪个任务里写的")
    c(len(r.has("memory.saved")) == 2, "写笔记记在任务的事件里")

    # A note rests on files of the working directory: reading it says whether they changed since.
    cwd = r.cwd()
    with open(os.path.join(cwd, "ports.md"), "w") as f:
        f.write("测试用空闲端口\n")
    text, err = t1.call("remember", {"id": pitfall["id"], "kind": "pitfall", "title": "端口被占用", "hook": "别用 7878",
                                     "body": "测试一律用空闲端口。", "refs": ["ports.md"]})
    c(not err and [x["path"] for x in by_id(notes(), pitfall["id"])["refs"]] == ["ports.md"], f"笔记记下依据的文件（{text[:30]}）")
    text, _ = lead.call("recall", {"id": pitfall["id"]})
    c("依据：ports.md（没变）" in text, "读到笔记时依据的文件没变")
    with open(os.path.join(cwd, "ports.md"), "w") as f:
        f.write("测试用 7979\n")
    text, _ = lead.call("recall", {"id": pitfall["id"]})
    c("依据：ports.md（和写下时不一样了）" in text, "依据的文件改过，读到的笔记写明")
    os.remove(os.path.join(cwd, "ports.md"))
    text, err = lead.call("remember", {"kind": "fact", "title": "t", "hook": "h", "body": "b", "refs": ["../outside.md"]})
    c(err and "refs" in text, "依据只能是工作目录里的文件")
    # The person's requests are a kind of their own; a note close to one already there is pointed at it.
    text, err = lead.call("remember", {"kind": "preference", "title": "先给用户看计划", "hook": "用户说：动手前先给我看计划",
                                       "body": "用户在这次任务开始时说「先给我看计划」，适用于改代码之前。"})
    pref = next((m for m in zh()["memories"] if m["kind"] == "preference"), None)
    c(not err and pref and pref["kindLabel"] == "偏好", f"用户的要求记成偏好（{text[:30]}）")
    text, err = lead.call("remember", {"kind": "pitfall", "title": "测试端口被占用", "hook": "7878 端口被占用时测试失败", "body": "换空闲端口。"})
    c(not err and "主题和它相近" in text and pitfall["id"] in text, "新笔记和已有的相近时提醒并进那一条")
    for m in notes():
        if m["id"] not in (howto["id"], pitfall["id"]):
            ctx.api("DELETE", f"/api/memories/{m['id']}")
    c(len(notes()) == 2, "多余的笔记删掉了")

    text, err = t1.call("recall", {"id": howto["id"]})
    c(not err and "just setup" in text and "写于" in text, "按 id 读到整条笔记和谁在哪天写的")
    text, _ = lead.call("recall", {"query": "空闲 端口"})
    c("端口被占用" in text and "怎么跑测试" not in text, "按词搜到对的笔记")
    handed = r.has("memory.recalled")
    c(any(e.get("task") == "T1" and e["data"]["ids"] == [howto["id"]] for e in handed)
      and any(e["data"]["ids"] == [pitfall["id"]] for e in handed), "交给会话的笔记记在任务的事件里")
    usage = by_id(zh()["memories"], pitfall["id"])["usage"]
    c(usage.startswith("被检索 "), f"笔记写着被检索过几次（{usage}）")
    for args, why in (({"kind": "fact", "title": "", "hook": "h", "body": "b"}, "空标题"),
                      ({"kind": "rumor", "title": "t", "hook": "h", "body": "b"}, "未知类型"),
                      ({"kind": "fact", "title": "令牌", "hook": "h", "body": "token ghp_abcdefghijklmnopqrstuvwxyz0123456789"}, "像凭据的内容")):
        text, err = lead.call("remember", args)
        c(err, f"{why}的笔记被拒绝（{text[:30]}）")
    text, err = lead.call("recall", {"id": foreign})
    c(err and "只属于" not in text, "读不到别的工作区的笔记")
    text, err = t1.call("remember", {"id": foreign, "kind": "fact", "title": "改写", "hook": "h", "body": "b"})
    c(err and notes(other.ws["id"])[0]["title"] == "别的工作区的事", "改不了别的工作区的笔记")
    for who, mcp in (("负责人", lead), ("协作者", t1)):
        text, err = mcp.call("forget", {"id": howto["id"], "reason": "x"})
        c(err and "没有这个工具" in text, f"{who}不能删笔记")
    c(len(notes()) == 2, "笔记都还在")

    layer = next((e["data"]["prompt"] for e in r.events() if e["type"] == "session.prompt" and e.get("task") == "T1"
                  and (e.get("data") or {}).get("channel") == "system"), "")
    c("团队记忆：" in layer and "janus.recall" not in layer and howto["id"] not in layer,
      "协作者的会话知道有团队记忆，说明里不列工具，笔记本身不在里面")
    status, body = t1.post({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {}})
    say = (body or {}).get("result", {}).get("instructions") or ""
    c(status == 200 and "- recall、remember：" in say and "- submit：" in say, f"看板服务器的 instructions 一行一个列出协作者的工具：{say[:80]}")
    t.fake.touch("t1-go")
    r.finish()

    # The next run's lead is told how many notes there are and searches them; the notes are not
    # in its instructions.
    r2 = t.run("加一个命令")
    lead2 = r2.lead()
    first = next((e["data"]["prompt"] for e in r2.events() if e["type"] == "session.prompt" and not e.get("task")
                  and (e.get("data") or {}).get("channel") == "system"), "")
    c("有 2 条" in first and howto["id"] not in first and "端口被占用" not in first, "之后任务的负责人只知道有几条笔记，笔记不在说明里")
    text, _ = lead2.call("recall", {"query": "测试的端口被占用"})
    c("端口被占用" in text and foreign not in text, "之后任务的负责人按需检索到这个工作区的笔记，别的工作区的检索不到")
    r2.finish()

    # The person's change makes the note theirs.
    edited = ctx.api("PUT", f"/api/memories/{pitfall['id']}", {"hook": "测试别用 7878"})
    c(edited["who"] == "user" and edited["author"] == "你" and edited["hook"] == "测试别用 7878", "你改过的笔记算你写的")
    history = ctx.api("GET", f"/api/memories/{pitfall['id']}/history?lang=zh")
    c(history["current"]["hook"] == "测试别用 7878" and history["versions"][0]["hook"] == "别用 7878"
      and history["versions"][0]["ended"].endswith("你改写"), "改之前的版本留在历史里")
    seq = history["versions"][0]["seq"]
    back = ctx.api("POST", f"/api/memories/{pitfall['id']}/restore", {"seq": seq})
    c(back["hook"] == "别用 7878" and back["who"] == t.member("m1"), "恢复更早的版本，来源也跟着回来")
    edited = ctx.api("PUT", f"/api/memories/{pitfall['id']}", {"hook": "测试别用 7878"})
    code, _ = ctx.api_error("POST", f"/api/memories/{pitfall['id']}/restore", {"seq": 999999})
    c(code == 404, f"恢复不存在的版本返回 404（{code}）")
    code, _ = ctx.api_error("PUT", "/api/memories/m-missing", {"hook": "x"})
    c(code == 404, f"改不存在的笔记返回 404（{code}）")

    if ctx.app:
        def shown(s):
            return ((s.get("memories") or {}).get(ws) or {}).get("notes") or []
        server = notes()
        st = ctx.app.until(lambda s: [n["id"] for n in shown(s)] == [m["id"] for m in server], "工作区页列出团队记忆", "reload", f"open home:{ws}")
        rows = {n["id"]: n for n in shown(st)}
        c(all(rows[m["id"]]["facts"] == [m[k] for k in ("origin", "usage", "refsLine", "externalLabel") if m[k]] for m in server),
          "应用：每条笔记旁的来源、检索次数、依据和外部内容标记与服务端一致")
        c(all(rows[m["id"]]["title"] == m["title"] and rows[m["id"]]["hook"] == m["hook"] for m in server)
          and rows[pitfall["id"]]["kind"] in ("坑", "Pitfall") and rows[pitfall["id"]]["source"].startswith(("你 · ", "You · "))
          and "memory 负责人" in rows[howto["id"]]["source"],
          "应用：工作区页的笔记（类型、标题、摘要、来源）与服务端一致")
        c(all(rows[m["id"]]["tone"] == m["kindTone"] for m in server) and rows[pitfall["id"]]["tone"] == "amber",
          "应用：笔记类型的颜色是服务端给的（坑是 amber）")
        st = ctx.app.do(f"open home:{ws}", "shot memory-home")
        c(st.get("screen") == f'Optional(Janus.Screen.home("{ws}"))'
          and [n["id"] for n in shown(st)] == [m["id"] for m in server]
          and (st.get("home") or {}).get("memory") in (f"{len(server)} 条笔记", f"{len(server)} notes")
          and drawn(ctx.app.picture("memory-home")),
          f"应用：工作区首页名称旁的团队记忆写着 {len(server)} 条笔记，笔记与服务端一致（memory-home.png）")
        # One batch: scenarios running beside this one move the app between batches.
        st = ctx.app.do(f"open home:{ws}", f"memory {howto['id']}", "shot memory-editor")
        c(st["editingMemory"] == howto["id"] and drawn(ctx.app.picture("memory-editor")), "应用：笔记的表单打开了这条笔记（memory-editor.png）")
        ctx.app.do("close-sheet")

    # Consolidating: the lead's own session over the notes, one at a time.
    if ctx.app:
        ctx.app.do(f"consolidate {ws}")
        consolidation = wait(lambda: ctx.api("GET", f"/api/workspaces/{ws}/memories")["consolidation"]["running"], "整理开始", 30)
    else:
        consolidation = ctx.api("POST", f"/api/workspaces/{ws}/memories/consolidate")["run"]
    code, why = ctx.api_error("POST", f"/api/workspaces/{ws}/memories/consolidate")
    c(code == 409 and "正在整理" in str(why), f"同一时间只有一次整理（{code}）")
    row = ctx.api("GET", f"/api/runs/{consolidation}")["run"]
    c(row["kind"] == "consolidation" and row["config"]["workspace"]["id"] == ws, "整理是这个工作区的一个整理会话")
    keeper = t.fake.board(consolidation, "lead")
    names = sorted(keeper.tools())
    c(names == ["forget", "recall", "remember"], f"整理会话只有记忆工具（{names}）")
    text, err = keeper.call("forget", {"id": pitfall["id"], "reason": "已写进测试脚本"})
    c(err and "用户改过" in text and len(notes()) == 2, f"整理不能删你改过的笔记（{text[:30]}）")
    text, err = keeper.call("remember", {"id": howto["id"], "kind": "howto", "title": "怎么跑测试（合并后）", "hook": "先装依赖再跑测试",
                                         "body": "运行 just setup，再运行 just test；之前先清缓存。"})
    c(not err, f"整理改写一条笔记（{text[:30]}）")
    text, err = keeper.call("remember", {"kind": "howto", "title": "测试前先清缓存", "hook": "清缓存", "body": "运行 just clean。"})
    extra = next(m["id"] for m in notes() if m["title"] == "测试前先清缓存")
    text, err = keeper.call("forget", {"id": extra, "reason": "并进怎么跑测试", "into": howto["id"]})
    c(not err and len(notes()) == 2, f"整理把一条并进另一条（{text[:30]}）")
    t.fake.wait_call("consolidation prompt")
    t.fake.touch("consolidation-go", "合并 1 条：清缓存并进怎么跑测试")
    done = wait(lambda: [e for e in ctx.api("GET", f"/api/runs/{consolidation}")["events"] if e["type"] == "memory.consolidated"], "整理结束", 60)[0]["data"]
    c(done["forgotten"] == 1 and done["saved"] == 2 and done["summary"] == "合并 1 条：清缓存并进怎么跑测试", "整理记下改了什么")
    wait(lambda: ctx.api("GET", f"/api/runs/{consolidation}")["run"]["status"] == "delivered", "整理已交付", 30)
    full = zh()
    view = full["consolidation"]
    c(view["running"] is None and view["last"]["run"] == consolidation, "工作区记下上一次整理")
    c(by_id(full["memories"], howto["id"])["origin"].startswith("最初由 ") and "整理时并入了 1 条" in by_id(full["memories"], howto["id"])["origin"]
      and [m["id"] for m in full["takenOut"]] == [extra], "并进去的笔记算到留下的那条上，被并的那条 30 天内可以恢复")
    changes = ctx.api("GET", f"/api/memories/consolidations/{consolidation}?lang=zh")
    c([(x["id"], x["did"]) for x in changes["changes"]] == [(howto["id"], "改写"), (extra, "并进「怎么跑测试（合并后）」")]
      and changes["changes"][0]["before"]["title"] == "怎么跑测试" and changes["changes"][1]["title"] == "测试前先清缓存"
      and changes["canUndo"], "整理页逐条列出改了什么，可以撤销")

    if ctx.app:
        st = ctx.app.until(lambda s: any(e["run"] == consolidation and e["kind"] == "consolidated" for e in s.get("open", [])),
                           "收件箱出现整理好了", "reload", "open inbox")
        entry = next(e for e in st["open"] if e["run"] == consolidation)
        c(entry["canWait"] and entry["title"] in ("团队记忆整理好了", "Team memory consolidated"), "应用：收件箱里是「团队记忆整理好了」，可以推迟，看过可以忽略")
        st = ctx.ui(c, consolidation, lambda run, s: run["consolidation"] and (run.get("consolidated") or {}).get("forgotten") == 1, "整理页显示整理的结果")
        ctx.app.do(f"open run:{consolidation}", "shot memory-consolidation")
        c(drawn(ctx.app.picture("memory-consolidation")), "应用：整理页画出来了（memory-consolidation.png）")
        st = ctx.app.until(lambda s: [x["id"] for x in ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("changes", [])] == [howto["id"], extra]
                           and ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("canUndo") is True,
                           "整理页列出改了的笔记", f"open run:{consolidation}")
        drawn_tones = [x["tone"] for x in st["consolidationChanges"][consolidation]["changes"]]
        c(drawn_tones == [x["tone"] for x in changes["changes"]] == ["blue", "red"],
          f"应用：整理页逐条列出改了的笔记，可以撤销，与服务端一致；改写是蓝色、并掉的是红色（{drawn_tones}）")
        server = notes()
        st = ctx.app.until(lambda s: ((s.get("memories") or {}).get(ws) or {}).get("last") == consolidation
                           and [n["id"] for n in ((s.get("memories") or {}).get(ws) or {}).get("notes", [])] == [m["id"] for m in server]
                           and ((s.get("memories") or {}).get(ws) or {}).get("takenOut") == [extra],
                           "工作区页跟上整理的结果", f"open home:{ws}")
        c(True, "应用：工作区页的笔记、整理删掉的和上次整理跟上了服务端")

    # Undoing the consolidation: the note it rewrote goes back, once only.
    undone = ctx.api("POST", f"/api/memories/consolidations/{consolidation}/undo")
    c(undone["restored"] == 1 and undone["left"] == [], f"撤销整理（{undone['text']}）")
    c(by_id(notes(), howto["id"])["title"] == "怎么跑测试", "整理改写的笔记回到整理之前")
    code, _ = ctx.api_error("POST", f"/api/memories/consolidations/{consolidation}/undo")
    c(code == 409, f"一次整理只能撤销一次（{code}）")
    if ctx.app:
        ctx.app.until(lambda s: ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("canUndo") is False
                      and (((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("undone") or "").startswith(("撤销了这次整理", "撤销")),
                      "整理页跟上撤销", f"open run:{consolidation}")
        ctx.app.do(f"open run:{consolidation}", "shot memory-undone")
        c(drawn(ctx.app.picture("memory-undone")), "应用：整理页写着撤销了这次整理（memory-undone.png）")
