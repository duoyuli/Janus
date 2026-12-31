"""Decisions that reach the person: approvals, forms, the lead's questions, and questions left behind."""

import re
import time

from app import drawn
from lib import Failure, subtask, wait
from scenarios import listed, scenario


@scenario("decisions", budget=45)
def decisions(ctx, c):
    """表单和负责人的提问 到用户，在应用收件箱里就地处理；协作者的审批和提问先给负责人，它没处理就结束时转给用户"""
    t = ctx.team("decisions", members=("m1", "m2", "m3"), script={"T1": ["permission"], "T2": ["elicit"], "T3": ["ask", "mute", "mute", "ok"]})
    run = t.run("需要用户决定的目标")
    lead = run.lead()
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    text, err = lead.call("ask", {"question": "部署到哪个环境？", "options": ["测试", "生产"], "recommend": "测试"})
    c(not err, "负责人用 ask 把决定交给用户")
    approval = run.wait_event("approval.requested", subtask="T1")
    form = run.wait_event("input.requested", subtask="T2")
    asked = run.wait_event("question.escalated", actor="lead")
    c(len(approval["data"]["options"]) == 3, "审批请求带着 Agent 的三个选项")
    c(form["data"]["schema"]["properties"]["name"]["type"] == "string", "表单请求带着 JSON Schema")
    c(run.status() == "running", "等待用户时 Run 仍在执行")
    # The lead has T1's approval first: it is the person's once the lead leaves it, below.
    c([e["kind"] for e in ctx.api("GET", "/api/inbox")["pending"] if e["run"] == run.id and e["kind"] == "approval"] == [], "审批先给负责人，用户的收件箱里没有")

    if ctx.app:
        # T2's form and the lead's question keep the run waiting on the person, and the scripted agents
        # write no events meanwhile: a card that only counted events would stand still here. This
        # runs before the inbox state below is captured, so the answers are not delayed.
        # The run's record comes before its view and ledger: the first reading is taken once the
        # page shows it live and running with its elapsed time, which only those bring.
        opened = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == run.id and s["run"]["live"] and s["run"]["status"] == "running"
                               and s["run"].get("elapsedMs") is not None, "应用打开这个 Run，任务标题下有耗时", f"open {ctx.owner(run.id)}:{run.id}")
        first = opened["run"]
        time.sleep(3)
        second = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk", f"shot {run.id}-elapsed")["run"]
        c(second["live"] and second["status"] == "running", "按秒推进：3 秒后再读，Run 仍是实时、执行中")
        c(first["events"] == second["events"],
          f"两次读取之间没有新事件（{first['events']} 条），耗时仍在推进")
        a, b = first.get("elapsedMs"), second.get("elapsedMs")
        c(a is not None and b is not None and b - a >= 2000, f"应用：没有新事件时，任务标题下的耗时仍按秒推进（{a} → {b} ms）")
        c(drawn(ctx.app.picture(f"{run.id}-elapsed")), f"应用：任务页画出来了（{run.id}-elapsed.png）")
        st = ctx.app.until(lambda s: len([e for e in s["pending"] if e["run"] == run.id]) >= 2, "收件箱列出两个等用户处理的事项",
                           "open inbox", timeout=60)
        mine = [e for e in st["pending"] if e["run"] == run.id]
        c(True, f"应用：收件箱有 {len(mine)} 个事项：{[e['kind'] for e in mine]}")
        # The project's number in the sidebar and how many things its row says wait, with the first of
        # them named at the row's end, are the server's (`projectCounts`, the record's own line), not
        # counted again in the app.
        ws = t.project["id"]
        group = lambda s: next(g for g in s["sidebar"]["projects"] if g["id"] == ws)

        def agrees(s):
            served = next(r for r in ctx.api("GET", f"/api/records?project={ws}&lang=zh")["records"] if r["id"] == run.id)
            row = listed(s, ws)[run.id]
            return ((row["waiting"], row["time"]) == (served["waiting"], served["time"])
                    and group(s)["waiting"] == ctx.api("GET", "/api/inbox?lang=zh")["projectCounts"].get(ws))
        st = ctx.app.until(agrees, "侧栏里项目的数字和任务在等什么来自服务端", f"open project:{ws}")
        row = listed(st, ws)[run.id]
        c(row["waiting"] == len(mine) and row["time"].startswith("等你") and group(st)["waiting"] >= len(mine),
          f"应用：侧栏里项目的数字（{group(st)['waiting']}）和任务在等什么（{row['waiting']} 件，{row['time']}）与服务端一致")
        # Renamed on the project page (right click › 重命名): its record and its page take the title,
        # its goal stays and the lead hears nothing of it.
        title = "上线前要拍板的事"
        told = len(run.has("user.message"))
        st = ctx.app.do(f"open project:{ws}", f"rename {run.id}", f"shot {run.id}-rename")
        c(st["renaming"] == run.id and drawn(ctx.app.picture(f"{run.id}-rename")),
          f"应用：右键「重命名」后项目页「等你」里的这条任务变成输入框（{run.id}-rename.png）")
        ctx.app.until(lambda s: listed(s, ws)[run.id]["title"] == title and s["renaming"] is None, "侧栏的任务换成新标题",
                      f"rename {run.id}|{title}", f"open project:{ws}", f"shot {run.id}-renamed")
        ctx.app.until(lambda s: (s.get("run") or {}).get("title") == title, "任务页的标题换成新标题", f"open {ctx.owner(run.id)}:{run.id}")
        c(run.detail()["run"]["goal"] == "需要用户决定的目标" and len(run.has("user.message")) == told,
          f"应用：在项目页改名后，侧栏和任务页都是「{title}」，目标不变，负责人没有收到消息")
        ctx.app.do("open inbox", "shot inbox")
        blocking = [e for e in mine if not e["canWait"]]
        c(len(blocking) >= 1, "会卡住 Agent 的表单不能推迟")
        # Another client snoozing one anyway: the mark is taken and has no effect, it stays in pending.
        ctx.api("POST", "/api/inbox/marks", {"key": blocking[0]["key"], "snoozedUntil": int(time.time() * 1000) + 3_600_000})
        served = ctx.api("GET", "/api/inbox")
        st = ctx.app.until(lambda s: blocking[0]["key"] in [e["key"] for e in s["pending"]], "推迟不了的事项仍在待处理")
        c(blocking[0]["key"] in [e["key"] for e in served["pending"]] and blocking[0]["key"] not in [e["key"] for e in served["later"] + st["later"]],
          f"不能推迟的事项（{blocking[0]['kind']}）被别的客户端推迟也仍在待处理，服务端和应用都没有把它放进稍后")

    fk, ak = form["data"]["key"], asked["data"]["key"]
    if ctx.app:
        answer_in_app(ctx, c, run, fk, ak)
    else:
        run.act("input", key=fk, subtask="T2", action="accept", content={"name": "e2e-name"})
    c(run.wait_event("subtask.succeeded", subtask="T2")["data"]["summary"] == "accept e2e-name", "表单的内容回到 Agent")
    again = run.act("input", key=fk, subtask="T2", action="accept", content={"name": "x"})
    c(again.get("settled") == "answered" and again.get("note") == "这个请求已经在别处回答了",
      f"已经处理过的请求再答一次，服务说它在别处答过了，不当作失败（{again}）")
    if not ctx.app:
        run.act("answer", key=ak, subtask="", answer="测试")
    board = run.read_board(lambda b: "[用户决定]" in b)
    c("测试" in board.split("[用户决定]", 1)[1], "用户对 ask 的回答以「用户决定」回到负责人")

    # A question the lead leaves behind goes to the person, and the run still finishes.
    run.orchestrate(subtask("T3", t.member("m3")))
    run.wait_event("question.asked", subtask="T3")
    waiting_on(ctx, c, run, "等负责人回答", "协作者的提问在负责人那里")
    # What the lead says without answering is a turn of its own; T3 waits again after it.
    text, err = lead.call("send", {"to": "T3", "text": "文件名带上月份"})
    c(not err and "不算回答" in text, f"负责人先带一句话，不算回答（{text}）")
    run.wait_event("member.status", subtask="T3", data__note="still_asking")
    rows = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["sessions"]["subtask:T3"]["rows"]
    heads = [r["running"] for r in rows if r["kind"] == "head"]
    c(heads and not any(heads), f"那一轮结束后，T3 的会话不写正在工作（{heads}）")
    waiting_on(ctx, c, run, "等负责人回答", "读完那句话以后")
    # A question the lead hands over and then delivers without: it stays with the delivery.
    text, err = lead.call("ask", {"question": "要不要顺便发版？"})
    c(not err, "负责人又交出一个问题，没等回答就交付")
    unanswered = run.wait_event("question.escalated", actor="lead", data__question="要不要顺便发版？")["data"]["key"]
    if ctx.app:
        # The lead's turn has grown past the window: what it is at stands at the end of the page, not only on its first line.
        long = ctx.app.until(lambda s: s["run"]["id"] == run.id and s["run"]["conversation"]["going"], "负责人这一轮的开头滚出去以后，页底写着它在忙",
                             f"open {ctx.owner(run.id)}:{run.id}", "page talk", "density summary", "size 1000x640", f"shot {run.id}-going",
                             show=lambda s: s["run"]["conversation"])["run"]["conversation"]
        head = next(r for r in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["sessions"]["member:lead"]["rows"] if r["kind"] == "head" and r["running"])
        c(long["going"].startswith("正在工作 · ") and head["stats"] and head["stats"] not in long["going"] and next(r for r in long["rows"] if r["id"] == head["id"])["bottom"] <= long["offset"] + 40,
          f"应用：那一行只写在忙什么，不再数一遍做过的（{long['going']}；开头写着 {head['stats']}）")
    t.fake.finish_lead("先交付，T3 的问题请用户回答")
    q = run.wait_event("question.escalated", subtask="T3")
    c(q, "负责人结束后，协作者的提问转给用户")
    waiting_on(ctx, c, run, "等你回答", "提问转给用户以后")
    # What the lead adds after that is no answer either: T3 goes over it, and waits for the person still.
    waited = len(run.has("member.status", subtask="T3", data__note="still_asking"))
    text, err = lead.call("send", {"to": "T3", "text": "文件名用英文"})
    c(not err and "不算回答" in text, f"负责人又带一句话，不算回答（{text}）")
    wait(lambda: len(run.has("member.status", subtask="T3", data__note="still_asking")) > waited, "T3 读完这句话，那一轮结束", 30)
    waiting_on(ctx, c, run, "等你回答", "负责人又带了一句话以后")
    # Left by the lead too, T1's approval is the person's now.
    run.wait_event("question.returned", subtask="T1")
    if ctx.app:
        # Approve in the app, through the same code as a click on the inbox's quick answer. The
        # parallel scenarios deliver meanwhile and reorder the inbox, so the entry goes by its key.
        fresh = ctx.app.do("open inbox")
        e = next((e for e in fresh["pending"] if e["run"] == run.id and e["kind"] == "approval"), None)
        if e is None:
            raise Failure(f"收件箱里找不到这个 Run 的审批事项：{[e['kind'] for e in fresh['pending'] if e['run'] == run.id]}")
        served = next(x for x in ctx.api("GET", "/api/inbox")["pending"] if x["key"] == e["key"])
        c(e["actions"] and e["actions"] == [a["label"] for a in served["actions"]], f"应用：审批的就地按钮和服务端一致（{e['actions']}）")
        approve_docked(ctx, c, run, approval["data"]["key"])
    else:
        run.act("approve", key=approval["data"]["key"], subtask="T1", allow=True, option="a1", label="Allow once")
    summary = run.wait_event("subtask.succeeded", subtask="T1")["data"]["summary"]
    c(summary.startswith("picked a"), f"Agent 收到所选的审批项（{summary}）")
    # Answered in words, none of its options picked: in the app as the person types it.
    if ctx.app:
        answer_in_words(ctx, c, run, q["data"]["key"])
    else:
        run.act("answer", key=q["data"]["key"], subtask="T3", answer="gamma")
    c("按回答 gamma 完成" in run.wait_event("subtask.succeeded", subtask="T3")["data"]["summary"], "用户的回答回到 T3 的会话")
    wait(lambda: run.has("run.delivered"), "Run 交付")
    c(True, "处理完所有决定后 Run 交付")
    delivered = run.wait_event("run.delivered")["data"]
    c(delivered["decisions"] == ["要不要顺便发版？"] and not run.has("decision.withdrawn", data__key=unanswered),
      f"负责人没等到回答的提问留着，随交付列为要你决定的事（{delivered['decisions']}）")
    ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("stage") == "delivered"
           and len(r["review"]["decisions"]) == 1 and "要不要顺便发版？" in r["review"]["decisions"][0],
           "交付卡片上是这个提问的卡片，在那里回答，交付照样完成")
    if ctx.app:
        ctx.app.until(lambda s: s["run"]["id"] == run.id and s["run"]["conversation"]["going"] is None, "这一轮结束，页底那一行就没有了", "page talk", "size 1280x860")
    # Answered after the delivery: nobody reads the board, so the answer goes to the lead as a message.
    run.act("answer", key=unanswered, subtask="", answer="发")
    told = wait(lambda: [m for m in run.has("user.message", actor="janus", to="lead")
                         if "要不要顺便发版？" in m["data"]["text"] and "发" in m["data"]["text"]], "回答作为消息发给负责人")
    c(told and run.has("question.answered", data__key=unanswered, data__asMessage=True),
      f"交付后的回答作为消息发给负责人，不再进看板（{told[0]['data']['text']}）")
    if ctx.app:
        def questions(s):
            return [e for e in s["pending"] + s["later"] if e["run"] == run.id and e["kind"] == "question"]
        ctx.app.until(lambda s: not questions(s), "应用：收件箱里没有这个 Run 的提问", "open inbox", timeout=30)
        c(True, "应用：回答之后，收件箱里没有这个 Run 的提问")
    ctx.ui(c, run.id, lambda r, s: all(i["kind"] == "session" for i in r["inbox"]) and all(x["status"] == "succeeded" for x in r["subtasks"]),
           "没有待处理的事项，T1–T3 都已完成", pages=("talk", "subtask:T1", "audit"))
    replied_in_conversation(ctx, c, t, run, lead)


def replied_in_conversation(ctx, c, t, run, lead):
    """Issue #31: the lead hands the person two more questions after the delivery, and the person
    answers one of them in the lead's conversation instead of on its card. The message withdraws
    nothing by itself: the lead reads it with both open questions and their keys, and withdraws the
    one it answers with settle_questions, after the message. That one leaves the inbox and the
    counts and its post says why; the other stays on its card, not asked again."""
    asked = ["先上哪个渠道？", "要不要发公告？"]
    for q in asked:
        text, err = lead.call("ask", {"question": q, "options": ["A", "B"], "recommend": "A"})
        c(not err, f"交付后负责人又交出一个问题：{q}（{text}）")
    keys = [run.wait_event("question.escalated", actor="lead", data__question=q)["data"]["key"] for q in asked]
    reply, why = "渠道先上 A", "你在对话里回复了，这个问题不再等你回答"

    def questions(s):
        return [e for e in s["pending"] + s["later"] if e["run"] == run.id and e["kind"] == "question"]
    if ctx.app:
        ctx.app.until(lambda s: len(questions(s)) == 2, "应用：两个问题进了收件箱", "open inbox", timeout=30)
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", f"draft member:lead {reply}", "press command-return")
    else:
        run.act("message", member="lead", text=reply)
    sent = wait(lambda: [e["data"]["prompt"] for e in run.has("session.prompt", data__channel="followup")
                         if reply in e["data"]["prompt"]], "负责人收到这条消息", 30)[0]
    named = re.findall(r"^- (#\d+)：", sent, re.M)
    c(len(named) == len(keys) and all(q in sent for q in asked) and "settle_questions" in sent,
      f"负责人读到的消息后面列出还开着的问题和编号：{sent[-160:]}")
    said = [e for e in run.has("user.message", actor="user", to="lead") if e["data"]["text"] == reply][0]
    c(not run.has("decision.withdrawn", data__reason="replied") and len(questions(ctx.api("GET", "/api/inbox?lang=zh"))) == 2,
      "消息本身不撤回问题，两个都还在收件箱")

    text, err = lead.call("settle_questions", {"keys": [named[0]]})
    c(not err, f"负责人撤回这条消息答到的问题（{text}）")
    gone = run.has("decision.withdrawn", data__reason="replied")
    c([e["data"]["key"] for e in gone] == [keys[0]] and gone[0]["text"] == why and gone[0]["seq"] > said["seq"],
      f"只撤回答到的那个，在用户消息之后，写明原因：{gone[0]['text'] if gone else gone}")
    served = ctx.api("GET", "/api/inbox?lang=zh")
    c(len(questions(served)) == 1, "服务端：收件箱里只剩没答到的那个问题")
    if ctx.app:
        ws = t.project["id"]

        def agrees(s):
            group = next(g for g in s["sidebar"]["projects"] if g["id"] == ws)
            return len(questions(s)) == 1 and group["waiting"] == ctx.api("GET", "/api/inbox?lang=zh")["projectCounts"].get(ws)
        ctx.app.until(agrees, "应用：收件箱、侧栏的项目数字里只剩一个问题", "open inbox", timeout=30)
        c(True, "应用：负责人撤回后，收件箱和项目数字里只剩没答到的问题")
        cards = [(asked[0], "已撤回", why), (asked[1], "等你回答", "")]
        ctx.ui(c, run.id, lambda r, s: [(d["text"], d["state"], d["answer"]) for p in r["posts"] if p["kind"] == "ask" for d in [p["drawn"]] if d["text"] in asked] == cards,
               f"对话里答到的问题的卡片写着「已撤回」和「{why}」，另一个照常等回答", pages=("talk",))
    run.act("answer", key=keys[1], subtask="", answer="B")
    wait(lambda: not questions(ctx.api("GET", "/api/inbox?lang=zh")), "没答到的那个照常在卡片上回答", 30)
    c(True, "没答到的问题照常在卡片上回答")

    # One the lead takes back before the person said anything to it: the card says who did.
    asked, why = "要不要换个名字？", "提问的 Agent 自己收回了，不用再回答"
    _, err = lead.call("ask", {"question": asked})
    c(not err, "负责人又问了一个")
    key = run.wait_event("question.escalated", actor="lead", data__question=asked)["data"]["key"]
    number = next(x["code"] for x in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["cards"] if x["key"] == key)
    text, err = lead.call("settle_questions", {"keys": [number]})
    gone = run.wait_event("decision.withdrawn", data__key=key)
    c(not err and (gone["data"]["reason"], gone["text"]) == ("taken_back", why), f"用户还没说话，负责人就收回了它，记录写明是谁收回的（{gone['text']}）")
    ctx.ui(c, run.id, lambda r, s: [(d["state"], d["answer"]) for p in r["posts"] if p["kind"] == "ask" for d in [p["drawn"]] if d["text"] == asked] == [("已撤回", why)],
           f"卡片写着「{why}」，没有说用户回复了", pages=("talk",))
    if ctx.app:
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk", "shot decisions-taken-back")
        c(drawn(ctx.app.picture("decisions-taken-back")), "应用：自己收回的问题（decisions-taken-back.png）")


def approve_docked(ctx, c, run, key):
    """T1's approval above its composer, as the run page shows it: worded with the agent's title
    and description, its tool call saying it waits for approval, and answered with ⌘↩, which sends
    the option the server suggests."""
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=subtask:T1")
    served = next(x for x in view["cards"] if x["key"] == key)
    prominent = next(a for a in served["actions"] if a.get("prominent"))
    st = ctx.app.until(lambda s: ((s.get("run") or {}).get("dock") or {}).get("key") == key,
                       "T1 的输入框上方停着它的审批", f"open {ctx.owner(run.id)}:{run.id}", "page subtask:T1")
    r = st["run"]
    shown = next(x for x in r["cards"] if x["key"] == key)
    c(shown["title"] == served["title"] and "删除构建目录" in shown["title"] and shown["text"] == "会删掉 build/ 下的所有文件",
      f"应用：审批卡片用 Agent 给的标题和说明（{shown['title']}：{shown['text']}）")
    c(r["dock"]["target"] == "subtask:T1" and r["dock"]["primary"] == prominent["label"] and r["dock"]["deny"] == "拒绝",
      f"应用：⌘↩ 选服务端建议的「{r['dock']['primary']}」，⌘⌫ 是「{r['dock']['deny']}」")
    conv = r["conversations"]["subtask:T1"]
    c([a["asks"] for a in conv["asking"]] == ["等你审批"], f"应用：要批准的那一步写着等你审批（{conv['asking']}）")
    waiting = next(w for w in conv["requests"] if w["key"] == key)
    c(waiting["row"] is not None and any(waiting["row"] in (row.get("id"), row.get("seq")) for row in conv["rows"]),
      f"应用：「在对话里看」能滚到它要批准的那一步（对话的行 {waiting['row']}）")
    ctx.app.do("shot decisions-docked")
    c(drawn(ctx.app.picture("decisions-docked")), "应用：输入框上方的审批画出来了（decisions-docked.png）")
    ctx.app.do("dock-answer primary")
    granted = run.wait_event("approval.granted", subtask="T1", timeout=30)
    c(granted["data"].get("option") == prominent["body"].get("option"), "应用里按 ⌘↩ 的审批到达服务，选的是建议的那一项")


def answer_in_app(ctx, c, run, fk, ak):
    """T2's form and the lead's decision answered on the run page as the person fills them: each
    card's answer is the one the server laid out (`reply`), the app only puts the values in, and
    its submit stays off while a need is unfilled."""
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    served = {x["key"]: x["reply"] for x in view["cards"] if x["key"] in (fk, ak)}

    def cards(s):
        return {x["key"]: x for x in (s.get("run") or {}).get("cards", [])}
    st = ctx.app.until(lambda s: {fk, ak} <= cards(s).keys(), "应用的任务页列出表单和负责人的提问", f"open {ctx.owner(run.id)}:{run.id}")
    shown = cards(st)
    for k in (fk, ak):
        c(shown[k]["body"] == served[k]["body"] and shown[k]["missing"] == [n["title"] for n in served[k]["needs"]],
          f"应用：{shown[k]['kind']} 卡片要发的请求体是服务端给的骨架，没填的必填项和服务端一致（{shown[k]['missing']}）")
    ctx.app.do(f"card-field {fk} name \"e2e-name\"", f"card-pick {ak} 测试", f"card-note {ak} 先在测试环境试",
               "page talk", f"shot {run.id}-cards")
    c(drawn(ctx.app.picture(f"{run.id}-cards")), f"应用：填好的卡片画出来了（{run.id}-cards.png）")
    # The drafts stay with the app while the run's view is read again; the cards come back with it.
    shown = cards(ctx.app.until(lambda s: {fk, ak} <= cards(s).keys(), "应用的任务页仍列出填好的两张卡片", f"open {ctx.owner(run.id)}:{run.id}"))
    c(shown[fk]["missing"] == [] and shown[fk]["body"]["content"] == {"name": "e2e-name"},
      "应用：填了必填项，表单可以提交，内容放在服务端指定的字段")
    c(shown[ak]["missing"] == [] and (shown[ak]["body"]["answer"], shown[ak]["body"]["note"]) == ("测试", "先在测试环境试"),
      "应用：选了选项，回答和补充说明放在服务端指定的字段")
    ctx.app.do(f"card-send {fk}", f"card-send {ak}")
    answered = run.wait_event("question.answered", data__key=ak, timeout=30)
    c((answered["data"]["answer"], answered["data"]["note"]) == ("测试", "先在测试环境试"), "应用里提交的回答到达服务")


def waiting_on(ctx, c, run, says, when):
    """Who T3's question waits for, on the subtask and on its member's row; only a question passed
    on to the person is listed for them."""
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    t3 = next(t for t in view["subtasks"] if t["id"] == "T3")
    line = next(m["line"] for m in view["members"] if m["id"] == t3["member"])
    asked = [r for r in view["inbox"] if r.get("subtask") == "T3"]
    c(t3["pill"]["text"] == says and line.endswith(f" · {says}") and bool(asked) == (says == "等你回答"),
      f"{when}：子任务写「{t3['pill']['text']}」，成员写「{line}」，等你处理的 {len(asked)} 件")
    if ctx.app:
        ctx.app.until(lambda s: any(m["line"] == line for m in (s.get("run") or {}).get("members", [])),
                      f"应用：成员一行写「{says}」", f"open {ctx.owner(run.id)}:{run.id}", timeout=30)
        c(True, f"应用：成员一行写「{says}」")


def answer_in_words(ctx, c, run, key):
    """A collaborator's question with options, answered with words alone on the run page: the
    text is the answer (the server's `reply.free`), and its submit is on without an option."""
    def card(s):
        return next((x for x in (s.get("run") or {}).get("cards", []) if x["key"] == key), None)
    shown = card(ctx.app.until(card, "应用的任务页列出 T3 的提问", f"open {ctx.owner(run.id)}:{run.id}"))
    c(shown["kind"] == "question" and shown["missing"], f"应用：没选选项也没写字时，提问不能提交（{shown['missing']}）")
    shown = card(ctx.app.until(lambda s: card(s) and not card(s)["missing"], "应用：只写了回答，提问可以提交",
                               f"card-note {key} gamma", f"open {ctx.owner(run.id)}:{run.id}"))
    c((shown["body"]["answer"], shown["body"]["note"]) == ("gamma", ""), "应用：不选选项时写的字就是回答，不是补充说明")
    ctx.app.do("page talk", f"shot {run.id}-words")
    c(drawn(ctx.app.picture(f"{run.id}-words")), f"应用：只写了字的提问卡片画出来了（{run.id}-words.png）")
    ctx.app.do(f"card-send {key}")
    answered = run.wait_event("question.answered", data__key=key, timeout=30)
    c(answered["data"]["answer"] == "gamma", "应用里只写了字的回答到达服务")
