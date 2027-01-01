"""Chats with one digital employee."""

import os
import time

from app import drawn, speak_while_it_works
from lib import Failure, paths_with, wait
from scenarios import scenario


@scenario("chats", budget=90)
def chats(ctx, c):
    """单 Agent 对话：点一名数字员工就打开会话（只带数字员工的指令，等用户先说），在自己新建的工作目录里来回发消息，第一条消息作为标题，用户可以在侧栏改名；没有看板，在侧栏列为临时对话，和任务一起按页读取，删除时目录一起删除"""
    t = ctx.team("chats", members=("m1",))
    employee = t.member("m1")
    code, _ = ctx.api_error("POST", "/api/start", {"who": {"employee": "chats-nobody"}})
    c(code == 400, f"不存在的数字员工不能对话（{code}）")

    h = ctx.open_chat(employee)
    chat = h.id
    c("chat session" in t.fake.calls() and not h.has("member.message"),
      "点开就通过 ACP 打开了会话，Agent 还没有说话")
    c("janus-collaboration" not in t.fake.calls() and not h.has("session.prompt", data__channel="collaboration"),
      "对话只带数字员工自己的指令，不注入 Janus 的协作说明")
    c(ctx.api("GET", ctx.at(chat))["run"]["goal"] == "", "第一条消息之前对话没有标题")
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r.get("chat") and r["status"] == "running", "新对话打开，输入框等用户先说", pages=("density detail",))
        c(ctx.api("GET", f"/api/chats/{chat}/proposal") is None and st["run"]["proposals"] == [],
          f"没有提议数字员工的对话里没有提议卡片（{st['run']['proposals']}）")
    h.act("message", member="lead", text="你好")

    def replied(text):
        return ctx.replied(chat, text)

    wait(lambda: replied("你好"), "数字员工回复第一条消息", 60)
    detail = ctx.api("GET", ctx.at(chat))
    row = detail["run"]
    c(row["kind"] == "chat" and row["status"] == "running", f"对话是 chat 类型的 Run，会话打开着（{row['kind']} / {row['status']}）")
    c(row["goal"] == "你好", "第一条消息成为对话的标题")
    cwd = row["workdir"]
    home = os.path.realpath(ctx.home)
    c(os.path.isdir(cwd) and os.path.realpath(cwd) == os.path.join(home, "work", "chats", chat), f"对话在 Janus home 下自己的目录里，和任务分开：{cwd}")
    c([m["employee"] for m in row["snapshot"]["members"]] == [employee] and row["snapshot"].get("project") is None,
      "对话里只有选中的数字员工，不属于任何项目")
    servers = [line for line in t.fake.calls().splitlines() if line.startswith("mcp ")]
    c(servers and '"name": "janus"' in servers[-1], "对话的会话连着 janus 服务器（只有 Artifacts 的工具，没有看板）")
    c(f"chat session {os.path.realpath(cwd)}" in t.fake.calls() or f"chat session {cwd}" in t.fake.calls(), "会话在对话自己的目录里")

    listed = next(r for r in ctx.api("GET", "/api/records?loose=1&limit=500")["records"] if r["id"] == chat)
    c((listed["kind"], listed["owner"], listed["project"]) == ("chat", "solo", None) and [p["id"] for p in listed["people"]] == [employee],
      f"列表里它是一个临时对话，写着和谁聊（{listed['kind']}，{[p['name'] for p in listed['people']]}）")
    bar = ctx.api("GET", "/api/sidebar")
    c(chat in [r["id"] for r in bar["loose"]] and not any(r["id"] == chat for p in bar["projects"] for r in p["records"]),
      "侧栏把它列在临时对话里，不在任何项目下")
    code, _ = ctx.api_error("GET", "/api/records?loose=1&project=chats")
    c(code == 400, f"临时对话和项目不能一起选（{code}）")
    # Lists come a page at a time, so every chat can be reached however many there are.
    # Other scenarios open chats meanwhile, so the pages are walked to the end, not counted.
    other = ctx.open_chat(employee, opened=False).id
    page, pages = ctx.api("GET", "/api/records?loose=1&limit=1"), []
    while True:
        pages.append([r["id"] for r in page["records"]])
        if page["next"] is None or len(pages) > 200:
            break
        page = ctx.api("GET", f"/api/records?loose=1&limit=1&cursor={page['next']}")
    ids = [i for p in pages for i in p]
    c(all(len(p) == 1 for p in pages) and len(ids) == len(set(ids)) and other in ids and chat in ids
      and ids.index(other) < ids.index(chat) and page["next"] is None,
      f"临时对话按页读取：一页一个，下一页接着上一页，新的在前，最后一页没有 next（{len(pages)} 页）")
    code, _ = ctx.api_error("GET", "/api/records?loose=1&cursor=nonsense")
    c(code == 400, f"不对的 cursor 被拒绝（{code}）")
    ctx.api("DELETE", ctx.at(other))

    h.act("message", member="lead", text="第二条")
    wait(lambda: replied("第二条"), "同一个会话回复第二条消息", 60)
    # Only this chat's sessions: the paging check above opened another chat with the same agent.
    mine = [l for l in t.fake.calls().splitlines() if l.startswith("chat session") and chat in l]
    c(len(mine) == 1, f"第二条消息在同一个会话里（这个对话打开过 {len(mine)} 次会话）")

    # A reply in Markdown is drawn as blocks: a table and a code block, not a paragraph of pipes.
    table = "表格\n\n| 仓库 | 分支 |\n|---|---|\n| biz | `feature/p0` |\n\n```bash\ngit push\n```"
    h.act("message", member="lead", text=table)
    wait(lambda: replied(table), "数字员工用 Markdown 回复", 60)
    if ctx.app:
        want = ["para", "table:仓库,分支", "code:bash"]
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("lastReply") == want, "应用把 Markdown 回复画成表格和代码块",
                           f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-markdown")
        c(drawn(ctx.app.picture(f"{chat}-markdown")), f"应用：回复里的表格和代码块按块显示（{st['run']['lastReply']}），画出来了（{chat}-markdown.png）")

    # Words with the separators text pasted from WeChat has: JSON leaves them as they are, and the
    # event that holds them is read whole.
    pasted = "第一段\u2028第二段\u2029第三段"
    h.act("message", member="lead", text=pasted)
    wait(lambda: replied(pasted), "数字员工回复带行分隔符的消息", 60)
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: any(pasted in x.get("text", "") for x in r["conversations"]["member:lead"]["rows"] if x["kind"] == "reply"),
               "带行分隔符（U+2028、U+2029）的回复显示在会话里，文字没变")

    # A notice from the agent and a turn it stopped short are lines Janus words, the same in the app.
    short = "[notice] [stop:max_tokens] 写长一点"
    h.act("message", member="lead", text=short)
    wait(lambda: replied(short) and h.has("turn.stopped"), "数字员工提醒了一句、这一轮停在长度上限", 60)
    view = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")
    lines = [view["lines"].get(str(r["seq"]), {}) for r in view["sessions"]["member:lead"]["rows"] if r["kind"] == "item"]
    notes = [{"text": l["text"], "tone": l.get("tone")} for l in lines if l.get("kind") == "note"]
    said = [n for n in notes if "MCP server unavailable" in n["text"] or "长度上限" in n["text"]]
    c([n["tone"] for n in said] == ["amber", "amber"] and "接着写" in said[-1]["text"],
      f"服务端：提醒和停在半截各是一行橙色的说明，并说可以怎么办（{said}）")
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r["conversations"]["member:lead"]["notes"] == notes,
                    "提醒和停在半截的说明在会话里，和服务端一致")

    # A long reply with a wide table, taller than the window: the table stays inside the message,
    # the rows do not overlap, and the view lands on the newest row instead of the list's estimate
    # of where the end is (which left an empty view).
    long = _long_reply()
    h.act("message", member="lead", text=long)
    wait(lambda: replied(long), "数字员工回复带宽表格的长消息", 60)
    if ctx.app:
        ctx.app.do("size 1000x800")
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and "table:编号,名称,地址,请求,结论" in s["run"]["lastReply"]
                           and _settled(s["run"]["conversation"]), "长回复画完，停在最新一行",
                           f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-long-reply", show=lambda s: s["run"]["conversation"]["rows"][-3:])
        cv = st["run"]["conversation"]
        rows = cv["rows"]
        # The reply and the status line under it, the newest two rows.
        c(len(rows) >= 2 and rows[-1]["top"] >= rows[-2]["bottom"] - 0.5, f"应用：最后的回复和它下面的状态行不重叠（{rows[-2:]}）")
        c(cv["following"] and _settled(cv),
          f"应用：长回复之后停在最新一行，仍在跟随（{cv['following']}，最后一行底边 {rows[-1]['bottom'] if rows else None} / 可见高度 {cv['height']}）")
        c(drawn(ctx.app.picture(f"{chat}-long-reply")), f"应用：带宽表格的长回复画出来了（{chat}-long-reply.png）")

        # A reply that streams in for seconds, as an agent writing a long answer: the view follows it
        # down and never jumps back up on the way (it bounced between two ends a few points apart).
        start = int(time.time() * 1000)
        h.act("message", member="lead", text="[stream] 慢慢写")
        wait(lambda: replied("[stream] 慢慢写"), "数字员工一段一段写完回复", 60)
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and _settled(s["run"]["conversation"]), "流式回复写完，停在最新一行")
        trail = [p for p in st["run"]["conversation"]["trail"] if p[0] >= start]
        back = [(a, b) for a, b in zip(trail, trail[1:]) if a[3] and b[3] and b[2] >= a[2] and b[1] < a[1] - 1]
        c(len(trail) > 10 and not back,
          f"应用：回复一边写一边跟着往下，没有往回跳（{len(trail)} 个位置，往回跳 {len(back)} 次：{back[:3]}）")

        # An agent at work as real ones are: step after step it thinks, runs a command and says
        # something, and each goes on record while the turn goes on. A preview gives way to its record
        # in the same redraw, and thinking is one line at the end of the conversation, so while the
        # turn runs the view only goes down (it shrank and grew back at every step, and jumped).
        start = int(time.time() * 1000)
        h.act("message", member="lead", text="[work] 一步一步干")
        time.sleep(2.5)
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-working")
        end = wait(lambda: replied("[work] 一步一步干"), "数字员工一步一步干完活", 60)[0]["ts"]
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and _settled(s["run"]["conversation"]), "干完活，停在最新一行")
        trail = [p for p in st["run"]["conversation"]["trail"] if start <= p[0] < end]
        back = [i for i, (a, b) in enumerate(zip(trail, trail[1:])) if a[3] and b[3] and b[1] < a[1] - 1]
        # Each jump with the places around it ([ms, offset, content height, following]): whether the
        # content shrank at that moment (a row folded or changed height) shows in the third column.
        c(len(trail) > 10 and not back,
          f"应用：Agent 边想边做时，会话只往下走，没有跳回去（{len(trail)} 个位置，往回跳 {len(back)} 次"
          + "".join(f"；{trail[max(0, i - 2):i + 4]}" for i in back[:3]) + "）")
        c(drawn(ctx.app.picture(f"{chat}-working")), f"应用：干活时会话最后一行是一行思考（{chat}-working.png）")

        # The two levels look apart. While the agent works, the summary is its turn's one live line
        # naming the step it is on: no call, no thought and no line of work under it; the detail lists
        # them as they come.
        h.act("message", member="lead", text="[work] 两档对照")
        shots = []

        def look(name, *commands):
            for appearance in ("light", "dark"):
                shot = f"{chat}-{name}-{appearance}"
                ctx.app.do(f"appearance {appearance}", *commands, f"shot {shot}")
                shots.append(shot)
            ctx.app.do("appearance system")

        def summary_at_work(s):
            cv = _lead(s)
            heads = [r for r in cv["rows"] if r["kind"] == "head"]
            return (heads[-1]["running"] and heads[-1]["open"] is False and heads[-1]["step"]
                    and not any(r["kind"] in ("activity", "text") for r in cv["rows"]) and not cv["calls"] and not cv["working"])
        st = ctx.app.until(summary_at_work, "摘要档：干活的一轮只有一行活的状态，接着它此刻的一步",
                           "density summary", f"open {ctx.owner(chat)}:{chat}", show=lambda s: _lead(s)["rows"][-3:])
        head = [r for r in _lead(st)["rows"] if r["kind"] == "head"][-1]
        c("ls step" in head["step"], f"应用：摘要档干活时 Agent 那一行接着它此刻的一步（{head['step']!r}），没有调用、思考和转圈")
        look("summary-working", f"open {ctx.owner(chat)}:{chat}")
        st = ctx.app.until(lambda s: any(r["kind"] == "activity" for r in _lead(s)["rows"]) and _lead(s)["calls"] and _lead(s)["working"],
                           "详细档：干活的一轮列出调用和思考，下面是在干活的一行", "density detail", show=lambda s: _lead(s)["rows"][-3:])
        c(not [r for r in _lead(st)["rows"] if r["kind"] == "head"][-1]["step"], "应用：详细档的调用就在下面，Agent 那一行不另写这一步")
        look("detail-working")
        wait(lambda: replied("[work] 两档对照"), "数字员工干完对照的一轮", 60)

        # Once it is over, the summary is the turn's line and its reply; the detail is all of the work.
        def last_turn(s):
            rows = _lead(s)["rows"]
            k = max(i for i, r in enumerate(rows) if r["kind"] == "head")
            return rows[k], rows[k + 1:]

        def summary_done(s):
            head, below = last_turn(s)
            return (not head["running"] and head["open"] is False and any(r["kind"] == "reply" for r in below)
                    and not any(r["kind"] in ("activity", "text") for r in _lead(s)["rows"]) and not _lead(s)["calls"])
        st = ctx.app.until(summary_done, "摘要档：结束的一轮是 Agent 那一行和回复", "density summary", f"open {ctx.owner(chat)}:{chat}",
                           show=lambda s: _lead(s)["rows"][-3:])
        reply = next(r for r in last_turn(st)[1] if r["kind"] == "reply")["text"]
        c("[work] 两档对照" in reply, f"应用：摘要档结束的一轮直接看到回复，不用先展开（{reply[-20:]!r}）")
        look("summary-done")
        st = ctx.app.until(lambda s: not _lead(s)["working"] and any(r["kind"] == "text" for r in _lead(s)["rows"]), "详细档：结束的一轮全部展开",
                           "density detail", show=lambda s: _lead(s)["rows"][-3:])
        calls = _lead(st)["calls"]
        c(any("thought" in x for x in calls) and any("ls step" in x.get("what", "") for x in calls)
          and any(r["kind"] == "text" for r in _lead(st)["rows"]),
          f"应用：详细档列出每次调用、思考和过程中说的话（{len(calls)} 行调用和思考）")
        look("detail-done")
        c(all(drawn(ctx.app.picture(x)) for x in shots), f"应用：两档在浅色和深色下都画出来了（{', '.join(x + '.png' for x in shots)}）")

        # A request taller than the window (an approval with a long diff) waits above the composer in
        # a place of its own that scrolls: the page's header, the conversation and the composer stay in
        # the window. It used to push them all out, and the page showed only the middle of the card
        # (issue #8).
        h.act("message", member="lead", text="[ask-diff] 写个长文件")
        asked = wait(lambda: h.has("approval.requested"), "数字员工请求批准写一个长文件", 60)[-1]
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and any(i["kind"] == "approval" for i in s["run"]["inbox"]) and s["run"]["conversation"]["height"] >= 200,
                           "长审批停在输入框上方，会话仍有地方显示", f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-long-approval")
        c(st["run"]["conversation"]["height"] >= 200 and drawn(ctx.app.picture(f"{chat}-long-approval")),
          f"应用：带长 diff 的审批在输入框上方自己滚动，会话可见高度 {st['run']['conversation']['height']}（{chat}-long-approval.png）")
        # The sidebar's number beside the chat is the server's count of what waits in it.
        def counted(s):
            served = ctx.api("GET", "/api/inbox?lang=zh")["byRun"].get(chat, {}).get("count", 0)
            mine = next((x["waiting"] for x in s["sidebar"]["loose"] if x["id"] == chat), None)
            return served > 0 and mine == served
        ctx.app.until(counted, "侧栏对话旁的数字是服务端算的待处理件数",
                      show=lambda s: [ctx.api("GET", "/api/inbox?lang=zh")["byRun"], s["sidebar"]["loose"]])
        c(True, "应用：侧栏里对话旁的待处理件数和服务端的 byRun 一致")
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "approve", "key": asked["data"]["key"], "member": "lead", "allow": True,
                                                      "option": "a1", "label": "Allow once"})
        wait(lambda: replied("[ask-diff] 写个长文件"), "批准后数字员工回复", 60)

    ctx.ui(c, chat, lambda r, s: r.get("chat") and r["status"] == "running" and any(x["id"] == chat for x in s["sidebar"]["loose"]),
           "对话页打开，侧栏的临时对话里有它", pages=("draft member:lead 第三条", "open start:loose"))

    if ctx.app:
        # The send key from Settings › 通用, pressed in the chat's composer: ↩ sends by default.
        st = ctx.app.do(f"open {ctx.owner(chat)}:{chat}", "draft member:lead 第三条", "press shift-return")
        c(st["sendKey"] == "return" and _new_line(st) and not replied("第三条"),
          f"应用：默认 ↩ 发送，⇧↩ 换行不发送（{st['sendKey']} / {st['run']['drafts']}）")
        st = ctx.app.do("send-key commandReturn", "open settings:general", "shot settings-send-key", "close-sheet",
                        f"open {ctx.owner(chat)}:{chat}", "draft member:lead 第三条", "press return")
        c(st["sendKey"] == "commandReturn" and _new_line(st) and not replied("第三条"),
          f"应用：改成 ⌘↩ 发送后，↩ 只换行（{st['run']['drafts']}）")
        c(drawn(ctx.app.picture("settings-send-key")), "应用：设置 › 通用里的「发送消息」画出来了（settings-send-key.png）")
        # Scenarios share the app: each batch opens the chat itself, since another one may have
        # opened its own run between batches.
        ctx.app.do("send-key return", f"open {ctx.owner(chat)}:{chat}", "draft member:lead 第三条", "press return")
        wait(lambda: replied("第三条"), "按 ↩ 发出的消息得到回复", 60)
        st = ctx.app.do(f"open {ctx.owner(chat)}:{chat}")
        c(st["run"]["drafts"].get("member:lead", "") == "", "应用：按 ↩ 把第三条发给了数字员工，输入框清空")
        speak_while_it_works(ctx, c, ctx.app, t.fake, chat)

    # The person renames the chat: the server keeps the title trimmed and refuses an empty one with why.
    code, err = ctx.api_error("POST", f"{ctx.at(chat)}/actions", {"type": "rename", "title": "  "})
    c(code == 400 and "标题不能为空" in err, f"空标题被拒绝，写明原因（{code} {err}）")
    title = "周末旅行计划"
    if ctx.app:
        st = ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"rename {chat}", f"shot {chat}-rename")
        c(st["renaming"] == chat and drawn(ctx.app.picture(f"{chat}-rename")),
          f"应用：右键「重命名」后侧栏的这一行变成输入框（{chat}-rename.png）")
        st = ctx.app.until(lambda s: any(x["id"] == chat and x["title"] == title for x in s["sidebar"]["loose"])
                           and (s.get("run") or {}).get("title") == title and s["renaming"] is None,
                           "侧栏和对话页都换成新标题", f"rename {chat}| {title} ", f"open {ctx.owner(chat)}:{chat}")
        c(True, f"应用：在侧栏改名后，侧栏和对话页的标题都是「{title}」")
    else:
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "rename", "title": f" {title} "})
    row = ctx.api("GET", ctx.at(chat))["run"]
    c(row["goal"] == title, f"服务端记下去掉首尾空白的新标题（{row['goal']}）")
    listed = next(r for r in ctx.api("GET", "/api/records?loose=1&limit=500")["records"] if r["id"] == chat)
    c(listed["title"] == title, f"列表用新标题（{listed['title']}）")

    with open(os.path.join(cwd, "notes.md"), "w") as f:
        f.write("scratch\n")
    ctx.api("DELETE", ctx.at(chat))
    left = paths_with(ctx.home, chat)
    c(not os.path.exists(cwd) and not left, f"删除对话时它的工作目录、资源包和日志都删除：{left}")
    code, _ = ctx.api_error("GET", ctx.at(chat))
    c(code == 404, f"删除后对话不存在（{code}）")


@scenario("long-chats", app=True, budget=45)
def long_chats(ctx, c):
    """长对话：只建最新一批行，每行都量过真实高度，更早的点「显示更早的」一批批加上；Agent 跑一个持续输出的命令时，会话总高度只往上长，跟随时视图只往下走"""
    t = ctx.team("long-chats", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat = h.id

    def replied(text):
        return ctx.replied(chat, text)

    # A conversation much longer than one batch of rows, its replies many lines each: long enough
    # that the summary shows the earlier ones in brief.
    body = "\n".join(f"第 {i + 1} 行：一段比较长的回复，把会话撑得比一批行还长。" for i in range(12))
    for i in range(40):
        h.act("message", member="lead", text=f"第 {i + 1} 条\n{body}")
        wait(lambda: replied(f"第 {i + 1} 条"), f"数字员工回复第 {i + 1} 条", 60)
    st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and _settled(s["run"]["conversation"]), "长对话打开，停在最新一行",
                       "size 1000x800", "density summary", f"open {ctx.owner(chat)}:{chat}")
    served = len(ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["rows"])
    built = len(st["run"]["conversation"]["rows"])
    c(served > 60 and built <= 60, f"应用：长对话只建最新的一批行（建了 {built} 行，会话共 {served} 行）")

    # Scrolling up while the conversation is still building its newest rows: the view stays where
    # the person took it, nothing more is put above what they read, and older rows come from the
    # button. (It went on building, and took the view back down for a second or two.)
    ctx.app.do("open inbox", f"open {ctx.owner(chat)}:{chat}")
    # Tall enough to go up, and down at its newest already: the swipe starts from there.
    before = ctx.app.until(lambda s: (lambda cv: cv["content"] > cv["height"] + 400
                                      and cv["offset"] + cv["height"] >= cv["content"] - 50)(s["run"]["conversation"]),
                           "会话停在最新一行、可以往上翻了")["run"]["conversation"]
    moved = ctx.app.do("swipe 400")["run"]["conversation"]
    time.sleep(1.5)
    later = ctx.app.do()["run"]["conversation"]
    c(moved["offset"] < before["offset"] - 100 and not later["following"] and later["offset"] == moved["offset"]
      and len(later["rows"]) == len(moved["rows"]),
      f"应用：打开后马上往上滑，停在滑到的位置，上方不再自动加行（{len(moved['rows'])} 行，位置 {before['offset']} → {moved['offset']} → {later['offset']}，"
      f"跟随 {moved['following']} → {later['following']}，内容高 {moved['content']}，可见高 {moved['height']}）")
    # Opened afresh, the conversation starts at its newest again for what follows.
    ctx.app.until(lambda s: _settled(s["run"]["conversation"]), "重新打开后回到最新一行", "open inbox", f"open {ctx.owner(chat)}:{chat}")

    # The summary shows each earlier long reply in brief: the opening the server cut, closed; the
    # newest reply whole. A click opens one whole and leaves the others as they were.
    view = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["rows"]
    served = {r["id"]: r.get("summary") for r in view if r["kind"] == "text" and r.get("reply")}
    replies = [r for r in st["run"]["conversations"]["member:lead"]["rows"] if r["kind"] == "reply"]
    shown = [(r["folded"] or {}).get("summary") for r in replies]
    c(len(replies) > 2 and shown == [served.get(r["id"]) for r in replies] and shown[-1] is None
      and all(b and r["folded"]["open"] is False for b, r in zip(shown[:-1], replies[:-1])),
      f"应用：摘要档里更早的长回复显示服务端截好的开头一段，最新一条完整（{len(replies)} 条回复，开头：{shown[0]!r}）")
    first = replies[0]["id"]
    st = ctx.app.until(lambda s: next(r for r in s["run"]["conversations"]["member:lead"]["rows"] if r.get("id") == first)["folded"]["open"],
                       "点开一条回复", f"fold row:{first} open")
    rows = {r.get("id"): r for r in st["run"]["conversations"]["member:lead"]["rows"]}
    c(rows[first]["folded"]["open"] and rows[replies[1]["id"]]["folded"]["open"] is False,
      "应用：点开一条回复看到全文，别的回复仍是开头一段")
    ctx.app.do(f"fold row:{first} closed")

    # An agent running a command whose output streams in: every row built is measured, so the
    # conversation only grows and, following, the view only goes down. Older rows a lazy list had not
    # built were estimated, and the estimate changed while the output came: the scroll bar jumped and
    # the content moved by a thousand points at a time. The summary folds the running command away,
    # so this is watched in the detail.
    ctx.app.do("density detail")
    time.sleep(1)
    ctx.app.until(lambda s: _settled(s["run"]["conversation"]), "换到详细档，停在最新一行")
    start = int(time.time() * 1000)
    h.act("message", member="lead", text="[run-long] 跑测试")
    end = wait(lambda: replied("[run-long] 跑测试"), "命令跑完，数字员工回复", 90)[0]["ts"]
    st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat and _settled(s["run"]["conversation"]), "命令跑完，停在最新一行")
    trail = [p for p in st["run"]["conversation"]["trail"] if start <= p[0] < end and p[3]]
    shrank = [(a, b) for a, b in zip(trail, trail[1:]) if b[2] < a[2]]
    back = [(a, b) for a, b in zip(trail, trail[1:]) if b[1] < a[1] - 1]
    c(len(trail) > 10 and not shrank and not back,
      f"应用：命令输出期间会话只往上长、视图只往下走（{len(trail)} 个位置，变矮 {len(shrank)} 次 {shrank[:2]}，往回 {len(back)} 次 {back[:2]}）")
    ctx.app.do("density summary")

    # Only the newest rows are built: with turns of one height the oldest go as the new ones come,
    # the content's height stays what it was, and the view still shows each newest reply.
    away, oldest = [], ctx.app.until(lambda s: _settled(s["run"]["conversation"]), "停在最新一行")["run"]["conversation"]["rows"][0]["id"]
    for n in range(10, 22):
        h.act("message", member="lead", text=f"第 {n} 句")
        wait(lambda: replied(f"第 {n} 句"), f"数字员工回复第 {n} 句", 30)
        st = ctx.app.until(lambda s: any(f"第 {n} 句" in r.get("text", "") for r in _lead(s)["rows"] if r["kind"] == "reply"), f"第 {n} 句到了应用里")
        try:
            st = ctx.app.until(lambda s: _settled(s["run"]["conversation"]), "停在最新一行", timeout=5)
        except Failure:
            away.append(n)
    cv = st["run"]["conversation"]
    c(cv["following"] and all(r["id"] != oldest for r in cv["rows"]) and not away, f"应用：旧的行随新的一轮离开，每一句之后画面都在最新一行（{len(cv['rows'])} 行，没到底的：{away}）")

    # 「显示更早的」 builds a batch more above; at the end, the view stays there.
    st = ctx.app.until(lambda s: len(s["run"]["conversation"]["rows"]) > built, "加上更早的一批行", "earlier", f"open {ctx.owner(chat)}:{chat}")
    st = ctx.app.until(lambda s: _settled(s["run"]["conversation"]), "加上更早的行之后仍停在最新一行", f"shot {chat}-earlier")
    cv = st["run"]["conversation"]
    c(len(cv["rows"]) > built and cv["following"] and drawn(ctx.app.picture(f"{chat}-earlier")),
      f"应用：「显示更早的」多建一批行（{built} → {len(cv['rows'])} 行），仍停在最新一行（{chat}-earlier.png）")


def _long_reply():
    """A reply like an agent's report: a five-column table whose cells are too long for one line,
    then lists and paragraphs, taller than the window."""
    rows = "\n".join(f"| {n} | 第 {n} 个服务（北区 0.{n}） | service-{n}.example.invalid | {n * 37} | "
                     f"全部 `model-{n}-long-name`，另有 {n} 条 `relay/model-{n}-long-name`（mismatch=true） |" for n in range(1, 4))
    items = "\n".join(f"- 第 {n} 项：`/api/v1/admin/ops/item-{n}?filter=all&page=1` 记录了这一项的请求和结论，按时间顺序列出。" for n in range(1, 9))
    return (f"结论先说：**三个服务都正常返回，没有出现别的模型。**\n\n## 调用情况\n\n| 编号 | 名称 | 地址 | 请求 | 结论 |\n|---|---|---|---|---|\n{rows}\n\n"
            f"## 依据\n\n{items}\n\n## 顺带发现\n\n1. **配置矛盾**：一项回退规则指向不允许的协议，触发时会被拒绝。\n2. **刷屏**：一个不支持的端点被反复调用。\n\n今天没有触发告警。")


def _lead(st):
    """The chat's one conversation in the app's state, as its card lays it out."""
    return st["run"]["conversations"]["member:lead"]


def _settled(cv):
    """The newest row is wholly in view at the bottom of the conversation: no further from it than
    the app's own idea of being at the end (`ThreadScroll.slack`, 32 points)."""
    rows = cv.get("rows") or []
    return bool(rows) and 0 < rows[-1]["bottom"] <= cv["height"] and cv["height"] - rows[-1]["bottom"] <= 32


def _new_line(st):
    """The chat's draft is 第三条 with a new line added where the caret was."""
    draft = st["run"]["drafts"].get("member:lead", "")
    return draft.count("\n") == 1 and draft.replace("\n", "") == "第三条"
