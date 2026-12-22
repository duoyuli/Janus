"""A project's memory: memories kept through the janus tools, read by later runs and chats there, kept to their project, consolidated."""

import os

from app import drawn
from lib import subtask, wait
from scenarios import scenario


def by_id(rows, id_):
    return next(m for m in rows if m["id"] == id_)


@scenario("memory")
def memory(ctx, c):
    """项目记忆：负责人和协作者用 remember 写记忆，记下是谁在哪个任务里写的、从哪来（用户说的、核对过、推断的）、依据哪些文件，用户的要求记成偏好；recall 按 id 读、按词搜，读到依据的文件变没变，交给会话的记忆记在事件里；在项目里的对话和任务一样能查能记，临时对话没有；新记忆和旧记忆相近时提醒；不收空记忆、未知类型和像凭据的内容；别的项目的记忆读不到也改不了；只有整理能删记忆；协作者的会话和之后任务的负责人只拿到用法，需要时按关键词检索记忆；你改过的记忆算你的，整理不能改也不能删；记忆留着历史版本，可以恢复；现在整理由负责人（可以改成别人）开一个整理会话，只有记忆工具，同一时间只有一个；整理把一条并进另一条，来源算到那一条上；整理一轮后记下改了什么、已交付，收件箱里出现「项目记忆整理好了」；整理页逐条列出改了什么，可以整次撤销；记忆写着被检索几次，依据的文件没了的标成需要关注；应用的项目页（记忆、来源、检索次数、需要关注的原因、整理删掉的、整理）、项目记忆的弹出框和它的「需要关注的（N）」筛选、记忆的表单和整理页都与服务端一致"""
    t = ctx.team("memory", members=("m1",), script={"T1": ["hold:t1-go"]})
    other = ctx.team("memory-b", members=("m1",))
    ws = t.project["id"]

    def memories(w=ws):
        return ctx.api("GET", f"/api/projects/{w}/memories")["memories"]

    def zh(w=ws):
        """The memories as the server words them in Chinese, whatever the app's language."""
        return ctx.api("GET", f"/api/projects/{w}/memories?lang=zh")

    # Another project's memory, written by its own lead.
    rb = other.run("别的项目的目标")
    text, err = rb.lead().call("remember", {"kind": "fact", "title": "别的项目的事", "hook": "只属于 memory-b", "body": "b"})
    c(not err, f"另一个项目的负责人记下一条记忆（{text[:30]}）")
    foreign = memories(other.project["id"])[0]["id"]

    r = t.run("整理测试命令")
    lead = r.lead()
    names = lead.tools()
    c("recall" in names and "remember" in names and "forget" not in names, f"负责人能读写项目记忆，不能删（{names}）")
    text, err = lead.call("remember", {"kind": "howto", "basis": "checked", "title": "怎么跑测试", "hook": "先装依赖再跑测试", "body": "运行 just setup，再运行 just test。"})
    c(not err, f"负责人记下一条记忆（{text[:30]}）")
    r.orchestrate(subtask("T1", t.member("m1")))
    t1 = t.fake.board(r.id, "T1")
    text, err = t1.call("remember", {"kind": "pitfall", "title": "端口被占用", "hook": "别用 7878", "body": "测试一律用空闲端口。"})
    c(not err, f"协作者记下一条记忆（{text[:30]}）")
    saved = memories()
    by_title = {m["title"]: m for m in saved}
    howto, pitfall = by_title.get("怎么跑测试"), by_title.get("端口被占用")
    c(len(saved) == 2 and howto and pitfall and howto["who"] == "lead" and howto["recordId"] == r.id and pitfall["who"] == t.member("m1")
      and pitfall["author"] == "memory m1" and pitfall["recordTitle"] == "整理测试命令",
      "每条记忆记着是谁在哪个任务里写的")
    c(howto["basis"] == "checked" and howto["basisLabel"] == "核对过" and pitfall["basis"] == "inferred" and pitfall["basisLabel"] == "推断的，没核对过",
      "每条记忆写明从哪来：说了核对过的是核对过，没说的算推断的")
    c(len(r.has("memory.remembered")) == 2, "写记忆记在任务的事件里")

    # A memory rests on files of the working directory: reading it says whether they changed since.
    cwd = r.workdir()
    with open(os.path.join(cwd, "ports.md"), "w") as f:
        f.write("测试用空闲端口\n")
    text, err = t1.call("remember", {"id": pitfall["id"], "kind": "pitfall", "title": "端口被占用", "hook": "别用 7878",
                                     "body": "测试一律用空闲端口。", "refs": ["ports.md"]})
    c(not err and [x["path"] for x in by_id(memories(), pitfall["id"])["refs"]] == ["ports.md"], f"记忆记着依据的文件（{text[:30]}）")
    text, _ = lead.call("recall", {"id": pitfall["id"]})
    c("依据：ports.md（没变）" in text, "读到记忆时依据的文件没变")
    with open(os.path.join(cwd, "ports.md"), "w") as f:
        f.write("测试用 7979\n")
    text, _ = lead.call("recall", {"id": pitfall["id"]})
    c("依据：ports.md（和写下时不一样了）" in text, "依据的文件改过，读到的记忆写明")
    os.remove(os.path.join(cwd, "ports.md"))
    text, err = lead.call("remember", {"kind": "fact", "title": "t", "hook": "h", "body": "b", "refs": ["../outside.md"]})
    c(err and "refs" in text, "依据只能是工作目录里的文件")
    # The person's requests are a kind of their own; a memory close to one already there is pointed at it.
    text, err = lead.call("remember", {"kind": "preference", "title": "先给用户看计划", "hook": "用户说：动手前先给我看计划",
                                       "body": "用户在这次任务开始时说「先给我看计划」，适用于改代码之前。"})
    pref = next((m for m in zh()["memories"] if m["kind"] == "preference"), None)
    c(not err and pref and pref["kindLabel"] == "偏好", f"用户的要求记成偏好（{text[:30]}）")
    text, err = lead.call("remember", {"kind": "pitfall", "title": "测试端口被占用", "hook": "7878 端口被占用时测试失败", "body": "换空闲端口。"})
    c(not err and "主题和它相近" in text and pitfall["id"] in text, "新记忆和已有的相近时提醒并进那一条")
    for m in memories():
        if m["id"] not in (howto["id"], pitfall["id"]):
            ctx.api("DELETE", f"/api/memories/{m['id']}")
    c(len(memories()) == 2, "多余的记忆删掉了")

    text, err = t1.call("recall", {"id": howto["id"]})
    c(not err and "just setup" in text and "写于" in text, "按 id 读到整条记忆和谁在哪天写的")
    text, _ = lead.call("recall", {"query": "空闲 端口"})
    c("端口被占用" in text and "怎么跑测试" not in text, "按词搜到对的记忆")
    handed = r.has("memory.recalled")
    c(any(e.get("subtask") == "T1" and e["data"]["ids"] == [howto["id"]] for e in handed)
      and any(e["data"]["ids"] == [pitfall["id"]] for e in handed), "交给会话的记忆记在任务的事件里")
    seen = by_id(zh()["memories"], pitfall["id"])
    c(seen["usage"].startswith("被检索 ") and seen["recalls"] >= 1 and seen["recalledAt"], f"记忆写着被检索过几次、最近一次（{seen['usage']}）")
    seen = by_id(zh()["memories"], howto["id"])
    c((seen["attention"], seen["attentionLabel"]) == ("none", ""), "被检索过、没有依据文件的记忆不需要关注")
    for args, why in (({"kind": "fact", "title": "", "hook": "h", "body": "b"}, "空标题"),
                      ({"kind": "rumor", "title": "t", "hook": "h", "body": "b"}, "未知类型"),
                      ({"kind": "fact", "title": "令牌", "hook": "h", "body": "token ghp_abcdefghijklmnopqrstuvwxyz0123456789"}, "像凭据的内容")):
        text, err = lead.call("remember", args)
        c(err, f"{why}的记忆被拒绝（{text[:30]}）")
    text, err = lead.call("recall", {"id": foreign})
    c(err and "只属于" not in text, "读不到别的项目的记忆")
    text, err = t1.call("remember", {"id": foreign, "kind": "fact", "title": "改写", "hook": "h", "body": "b"})
    c(err and memories(other.project["id"])[0]["title"] == "别的项目的事", "改不了别的项目的记忆")
    for who, mcp in (("负责人", lead), ("协作者", t1)):
        text, err = mcp.call("forget", {"id": howto["id"], "reason": "x"})
        c(err and "没有这个工具" in text, f"{who}不能删记忆")
    c(len(memories()) == 2, "记忆都还在")

    layer = next((e["data"]["prompt"] for e in r.events() if e["type"] == "session.prompt" and e.get("subtask") == "T1"
                  and (e.get("data") or {}).get("channel") == "collaboration"), "")
    c("项目记忆：" in layer and "janus.recall" not in layer and howto["id"] not in layer,
      "协作者的会话知道有项目记忆，说明里不列工具，记忆本身不在里面")
    status, body = t1.post({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {}})
    say = (body or {}).get("result", {}).get("instructions") or ""
    c(status == 200 and "- recall、remember：" in say and "- submit：" in say, f"看板服务器的 instructions 一行一个列出协作者的工具：{say[:80]}")
    t.fake.touch("t1-go")
    r.finish()
    t.fake.remove("lead-go")  # The first run's word to finish would end the next one at once.

    # The next run's lead is told how many memories there are and searches them; the memories are not
    # in its instructions.
    r2 = t.run("加一个命令")
    lead2 = r2.lead()
    first = next((e["data"]["prompt"] for e in r2.events() if e["type"] == "session.prompt" and not e.get("subtask")
                  and (e.get("data") or {}).get("channel") == "collaboration"), "")
    c("有 2 条" in first and howto["id"] not in first and "端口被占用" not in first, "之后任务的负责人只知道有几条记忆，记忆不在说明里")
    text, _ = lead2.call("recall", {"query": "测试的端口被占用"})
    c("端口被占用" in text and foreign not in text, "之后任务的负责人按需检索到这个项目的记忆，别的项目的检索不到")
    # The files a memory rests on count only once its run is over: until then the project's folder
    # does not have its work.
    with open(os.path.join(r2.workdir(), "deploy.md"), "w") as f:
        f.write("先打标签再发布\n")
    text, err = lead2.call("remember", {"kind": "howto", "title": "怎么部署", "hook": "先打标签再发布", "body": "按 deploy.md 来。",
                                        "refs": ["deploy.md"]})
    deploy = next(m for m in zh()["memories"] if m["title"] == "怎么部署")
    c(not err and deploy["attention"] == "none", f"写记忆的任务还在做时，依据的文件不算没了（{deploy['attentionLabel']}）")
    r2.finish()
    gone = os.path.join(t.project["path"], "deploy.md")
    if os.path.exists(gone):
        os.remove(gone)
    deploy = by_id(zh()["memories"], deploy["id"])
    c((deploy["attention"], deploy["attentionLabel"]) == ("refs_gone", "依据的文件没了"),
      f"任务交付后，项目的文件夹里没了依据的文件，记忆需要关注（{deploy['attention']}）")

    # A chat in the project searches its memory and adds to it, as a run there does; a temporary
    # chat has none.
    here = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": t.member("m1")}, "project": ws})["id"])
    ctx.wait_open(here.id)
    board = t.fake.board(here.id, "lead")
    names = board.tools()
    c("recall" in names and "remember" in names and "forget" not in names, f"项目里的对话能查能记项目记忆，不能删（{names}）")
    text, err = board.call("recall", {"query": "测试的端口被占用"})
    c(not err and "端口被占用" in text and foreign not in text, "项目里的对话检索到这个项目的记忆，别的项目的检索不到")
    text, err = board.call("remember", {"kind": "fact", "title": "对话里写的", "hook": "x", "body": "x"})
    noted = next((m for m in zh()["memories"] if m["title"] == "对话里写的"), None)
    c(not err and noted and noted["recordId"] == here.id, f"对话记下的记忆归这个项目，记着是哪个对话写的（{text[:30]}）")
    ctx.api("DELETE", f"/api/memories/{noted['id']}")
    away = ctx.open_chat(t.member("m1"))
    c("recall" not in t.fake.board(away.id, "lead").tools(), "临时对话没有项目记忆")

    # The person's change makes the memory theirs.
    edited = ctx.api("PUT", f"/api/memories/{pitfall['id']}", {"hook": "测试别用 7878"})
    c(edited["who"] == "user" and edited["author"] == "你" and edited["hook"] == "测试别用 7878" and edited["basis"] == "said",
      "你改过的记忆算你写的，从哪来写成用户说的")
    history = ctx.api("GET", f"/api/memories/{pitfall['id']}/history?lang=zh")
    c(history["current"]["hook"] == "测试别用 7878" and history["versions"][0]["hook"] == "别用 7878"
      and history["versions"][0]["ended"].endswith("你改写"), "改之前的版本留在历史里")
    seq = history["versions"][0]["seq"]
    back = ctx.api("POST", f"/api/memories/{pitfall['id']}/restore", {"seq": seq})
    c(back["hook"] == "别用 7878" and back["who"] == t.member("m1"), "恢复更早的版本，来源也跟着回来")
    edited = ctx.api("PUT", f"/api/memories/{pitfall['id']}", {"hook": "测试别用 7878"})
    c(back["refs"] and edited["refs"] == [] and by_id(zh()["memories"], pitfall["id"])["attention"] == "none",
      "你保存记忆时，依据的文件以项目的文件夹里现在的为准，不在了的去掉，不再需要关注")
    code, _ = ctx.api_error("POST", f"/api/memories/{pitfall['id']}/restore", {"seq": 999999})
    c(code == 404, f"恢复不存在的版本返回 404（{code}）")
    code, _ = ctx.api_error("PUT", "/api/memories/m-missing", {"hook": "x"})
    c(code == 404, f"改不存在的记忆返回 404（{code}）")

    if ctx.app:
        def shown(s):
            return ((s.get("memories") or {}).get(ws) or {}).get("memories") or []
        server = memories()
        st = ctx.app.until(lambda s: [n["id"] for n in shown(s)] == [m["id"] for m in server], "项目页列出项目记忆", "reload", f"open home:{ws}")
        rows = {n["id"]: n for n in shown(st)}
        c(all(rows[m["id"]]["facts"] == [m[k] for k in ("basisLabel", "origin", "usage", "refsLine", "externalLabel") if m[k]] for m in server),
          "应用：每条记忆旁的来源、检索次数、依据和外部内容标记与服务端一致")
        c(all(rows[m["id"]]["title"] == m["title"] and rows[m["id"]]["hook"] == m["hook"] for m in server)
          and rows[pitfall["id"]]["kind"] in ("坑", "Pitfall") and rows[pitfall["id"]]["source"].startswith(("你 · ", "You · "))
          and "memory 负责人" in rows[howto["id"]]["source"],
          "应用：项目页的记忆（类型、标题、摘要、来源）与服务端一致")
        c(all(rows[m["id"]]["tone"] == m["kindTone"] for m in server) and rows[pitfall["id"]]["tone"] == "amber",
          "应用：记忆类型的颜色是服务端给的（坑是 amber）")
        c(all(rows[m["id"]]["usage"] == m["usage"] and rows[m["id"]]["attention"] == m["attentionLabel"]
              and rows[m["id"]]["attentionTone"] == m["attentionTone"] for m in server)
          and rows[deploy["id"]]["attention"] in ("依据的文件没了", "Its files are gone") and rows[deploy["id"]]["attentionTone"] == "red"
          and rows[howto["id"]]["attention"] == "" and rows[pitfall["id"]]["attention"] == "",
          f"应用：每条记忆写着被检索几次、需要关注的原因和颜色，与服务端一致（{rows[deploy['id']]['attention']}）")
        st = ctx.app.do(f"open home:{ws}", "shot memory-home")
        c(st.get("screen") == f"home:{ws}"
          and [n["id"] for n in shown(st)] == [m["id"] for m in server]
          and (st.get("home") or {}).get("memory") in (f"{len(server)} 条记忆", f"{len(server)} memories")
          and drawn(ctx.app.picture("memory-home")),
          f"应用：项目首页名称旁的项目记忆写着 {len(server)} 条记忆，记忆与服务端一致（memory-home.png）")
        # The popover of the memory tile: each row's count and reason as the server words and colours
        # them, and 「需要关注的（N）」 leaving only those memories.
        def panel(s):
            return s.get("memoryPanel") or {}
        attention = [m for m in server if m["attentionLabel"]]
        rows_of = lambda listed: [(n["id"], n["usage"], n["attention"], n["attentionTone"]) for n in listed]
        expect = lambda ms: [(m["id"], m["usage"], m["attentionLabel"], m["attentionTone"]) for m in ms]
        st = ctx.app.do(f"open home:{ws}", f"memory-panel {ws}", "shot memory-panel")
        c(panel(st).get("shown") is True and rows_of(panel(st)["listed"]) == expect(server)
          and panel(st)["filter"] in (f"需要关注的（{len(attention)}）", f"Needs Attention ({len(attention)})")
          and drawn(ctx.app.picture("memory-panel")),
          f"应用：项目记忆的弹出框逐条写着被检索几次、需要关注的原因和颜色，与服务端一致，底下是「需要关注的（{len(attention)}）」（memory-panel.png）")
        st = ctx.app.do(f"open home:{ws}", f"memory-panel {ws} attention", "shot memory-panel-attention")
        c(panel(st).get("shown") is True and panel(st)["onlyAttention"] is True and rows_of(panel(st)["listed"]) == expect(attention)
          and [n["id"] for n in panel(st)["listed"]] == [deploy["id"]] and panel(st)["listed"][0]["attentionTone"] == "red"
          and panel(st)["filter"] in ("看全部记忆", "Show All Memories") and drawn(ctx.app.picture("memory-panel-attention")),
          f"应用：点「需要关注的」后弹出框只剩需要关注的记忆，链接换成「看全部记忆」（{panel(st).get('filter')}，memory-panel-attention.png）")
        st = ctx.app.do("open inbox", f"open home:{ws}")
        c(st.get("memoryPanel") is None, "应用：离开项目页弹出框就关了，回来时不会自己再弹出")
        # One batch: scenarios running beside this one move the app between batches.
        st = ctx.app.do(f"open home:{ws}", f"memory {howto['id']}", "shot memory-editor")
        c(st["editingMemory"] == howto["id"] and drawn(ctx.app.picture("memory-editor")), "应用：记忆的表单打开了这条记忆（memory-editor.png）")
        ctx.app.do("close-sheet")

    ctx.api("DELETE", f"/api/memories/{deploy['id']}")

    # Consolidating: the session of whoever the project's work goes to over the memories, one at a time.
    if ctx.app:
        ctx.app.do(f"consolidate {ws}")
        consolidation = wait(lambda: ctx.api("GET", f"/api/projects/{ws}/memories")["consolidation"]["running"], "整理开始", 30)
    else:
        consolidation = ctx.api("POST", f"/api/projects/{ws}/memories/consolidate")["solo"]
    code, why = ctx.api_error("POST", f"/api/projects/{ws}/memories/consolidate")
    c(code == 409 and "正在整理" in str(why), f"同一时间只有一次整理（{code}）")
    row = ctx.api("GET", ctx.at(consolidation))["run"]
    c(row["kind"] == "consolidation" and row["snapshot"]["project"]["id"] == ws, "整理是这个项目的一个整理会话")
    keeper = t.fake.board(consolidation, "lead")
    names = sorted(keeper.tools())
    c(names == ["forget", "recall", "remember"], f"整理会话只有记忆工具（{names}）")
    text, err = keeper.call("forget", {"id": pitfall["id"], "reason": "已写进测试脚本"})
    c(err and "用户改过" in text and len(memories()) == 2, f"整理不能删你改过的记忆（{text[:30]}）")
    text, err = keeper.call("remember", {"id": howto["id"], "kind": "howto", "title": "怎么跑测试（合并后）", "hook": "先装依赖再跑测试",
                                         "body": "运行 just setup，再运行 just test；之前先清缓存。"})
    c(not err, f"整理改写一条记忆（{text[:30]}）")
    text, err = keeper.call("remember", {"kind": "howto", "title": "测试前先清缓存", "hook": "清缓存", "body": "运行 just clean。"})
    extra = next(m["id"] for m in memories() if m["title"] == "测试前先清缓存")
    text, err = keeper.call("forget", {"id": extra, "reason": "并进怎么跑测试", "into": howto["id"]})
    c(not err and len(memories()) == 2, f"整理把一条并进另一条（{text[:30]}）")
    t.fake.wait_call("consolidation prompt")
    # What the lead ends with is long, as a real one's is: a first line (the summary on top of the
    # page) with a run of characters that cannot break, then a path, a code block and JSON on
    # lines of their own. None of it may push the page past the window or widen it.
    summary = "合并 1 条：清缓存并进怎么跑测试，依据 " + "x" * 150
    t.fake.touch("consolidation-go", summary + "\n\n路径：/tmp/" + "/a-very-long-folder-name" * 12 + "/cache.json\n\n```json\n"
                 + '{"memories": [' + ", ".join(f'{{"id": "m{i}", "title": "怎么跑测试", "hook": "先装依赖再跑测试"}}' for i in range(12)) + "]}\n```\n")
    done = wait(lambda: [e for e in ctx.api("GET", ctx.at(consolidation))["events"] if e["type"] == "memory.consolidated"], "整理结束", 60)[0]["data"]
    c(done["forgotten"] == 1 and done["saved"] == 2 and done["summary"] == summary, "整理记下改了什么")
    wait(lambda: ctx.api("GET", ctx.at(consolidation))["run"]["status"] == "delivered", "整理已交付", 30)
    full = zh()
    view = full["consolidation"]
    c(view["running"] is None and view["last"]["solo"] == consolidation, "项目记下上一次整理")
    c(by_id(full["memories"], howto["id"])["origin"].startswith("最初由 ") and "整理时并入了 1 条" in by_id(full["memories"], howto["id"])["origin"]
      and [m["id"] for m in full["takenOut"]] == [extra], "并进去的记忆算到留下的那条上，被并的那条 30 天内可以恢复")
    changes = ctx.api("GET", f"/api/memories/consolidations/{consolidation}?lang=zh")
    c([(x["id"], x["did"]) for x in changes["changes"]] == [(howto["id"], "改写"), (extra, "并进「怎么跑测试（合并后）」")]
      and changes["changes"][0]["before"]["title"] == "怎么跑测试" and changes["changes"][1]["title"] == "测试前先清缓存"
      and changes["canUndo"], "整理页逐条列出改了什么，可以撤销")

    if ctx.app:
        st = ctx.app.until(lambda s: any(e["run"] == consolidation and e["kind"] == "consolidated" for e in s.get("pending", [])),
                           "收件箱出现整理好了", "reload", "open inbox")
        entry = next(e for e in st["pending"] if e["run"] == consolidation)
        c(entry["canWait"] and entry["title"] in ("项目记忆整理好了", "Project memory consolidated"), "应用：收件箱里是「项目记忆整理好了」，可以推迟，看过可以忽略")
        # The project page lays the window out as every page should: the sidebar and the page fill
        # its height, side by side.
        home = ctx.app.do(f"open home:{ws}")["mainLayout"]
        st = ctx.ui(c, consolidation, lambda run, s: run["consolidation"] and (run.get("consolidated") or {}).get("forgotten") == 1, "整理页显示整理的结果")
        st = ctx.app.do(f"open {ctx.owner(consolidation)}:{consolidation}", "shot memory-consolidation")
        c(drawn(ctx.app.picture("memory-consolidation")), "应用：整理页画出来了（memory-consolidation.png）")
        laid = st["mainLayout"]
        window, page, side = laid["window"], laid["page"], laid["sidebar"]
        c(page == home["page"] and side == home["sidebar"] and page["y"] >= 0 and page["y"] + page["height"] <= window["height"]
          and page["x"] + page["width"] <= window["width"] and st["composerInWindow"] is True,
          f"应用：整理页长长的总结、不断行的字、路径、代码块和 JSON 不把页面撑出窗口，侧栏和页面的位置、宽高和项目页一样，输入框在窗口里（{laid}，项目页 {home}）")
        st = ctx.app.until(lambda s: [x["id"] for x in ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("changes", [])] == [howto["id"], extra]
                           and ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("canUndo") is True,
                           "整理页列出改了的记忆", f"open {ctx.owner(consolidation)}:{consolidation}")
        drawn_tones = [x["tone"] for x in st["consolidationChanges"][consolidation]["changes"]]
        c(drawn_tones == [x["tone"] for x in changes["changes"]] == ["blue", "red"],
          f"应用：整理页逐条列出改了的记忆，可以撤销，与服务端一致；改写是蓝色、并掉的是红色（{drawn_tones}）")
        server = memories()
        st = ctx.app.until(lambda s: ((s.get("memories") or {}).get(ws) or {}).get("last") == consolidation
                           and [n["id"] for n in ((s.get("memories") or {}).get(ws) or {}).get("memories", [])] == [m["id"] for m in server]
                           and ((s.get("memories") or {}).get(ws) or {}).get("takenOut") == [extra],
                           "项目页跟上整理的结果", f"open home:{ws}")
        c(True, "应用：项目页的记忆、整理删掉的和上次整理跟上了服务端")

    # Undoing the consolidation: the memory it rewrote goes back, once only.
    undone = ctx.api("POST", f"/api/memories/consolidations/{consolidation}/undo")
    c(undone["restored"] == 1 and undone["left"] == [], f"撤销整理（{undone['text']}）")
    c(by_id(memories(), howto["id"])["title"] == "怎么跑测试", "整理改写的记忆回到整理之前")
    code, _ = ctx.api_error("POST", f"/api/memories/consolidations/{consolidation}/undo")
    c(code == 409, f"一次整理只能撤销一次（{code}）")
    if ctx.app:
        ctx.app.until(lambda s: ((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("canUndo") is False
                      and (((s.get("consolidationChanges") or {}).get(consolidation) or {}).get("undone") or "").startswith(("撤销了这次整理", "撤销")),
                      "整理页跟上撤销", f"open {ctx.owner(consolidation)}:{consolidation}")
        ctx.app.do(f"open {ctx.owner(consolidation)}:{consolidation}", "shot memory-undone")
        c(drawn(ctx.app.picture("memory-undone")), "应用：整理页写着撤销了这次整理（memory-undone.png）")
