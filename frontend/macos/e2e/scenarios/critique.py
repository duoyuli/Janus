"""Having someone find fault with the work before it is delivered:
what they find goes back to whoever did it and is checked once more, and what the lead leaves as it is
stays on the delivery; what the second round, the last one, finds is fixed once more and delivered as
nobody confirmed it; what whoever did the work says is missing goes back only when a critique asks for it; and a critique starts ahead of the queue within a run's concurrency cap."""

import os

from app import drawn
from lib import http, read_file, subtask, wait
from scenarios import scenario
from scenarios.artifacts import opened, page_html


@scenario("critique")
def critique(ctx, c):
    """交付前挑错：改了成果的任务，负责人说完结论之后先由没做这件事的人在新会话里挑错，找到的问题发回做它的人在原会话改，第二轮核对改好没有；负责人写明不改的问题仍算没解决，由 Janus 列成一页，用户可以在页面上逐条回复，结果先不放进分支；成果没改过的任务直接交付。应用里挑错的子任务、问题在哪一步和交付卡片都和服务端一致"""
    t = ctx.team("critique", members=("m1", "m2"),
                 script={"T1": ["write:notes.md"], "C1": ["find:T1 find"], "C2": ["still:I2"], "lead-told": ["decline:I2", "ok"]})
    m = t.member
    run = t.run("写一份笔记")
    run.orchestrate(subtask("T1", m("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    c(not run.has("critique.opened"), "负责人还没说完结论时不挑错")
    delivered = run.finish("## 结论\n笔记写好了")["data"]
    rounds = [e["data"]["subtasks"][0] for e in run.has("critique.opened")]
    first = run.has("attempt.started", subtask="C1")[0]
    c([x["id"] for x in rounds] == ["C1", "C2"] and rounds[0]["member"] != m("m1"),
      f"挑错两轮，由没做 T1 的人来做（{[(x['id'], x['member']) for x in rounds]}）")
    c(first["data"]["session"] not in [e["data"]["session"] for e in run.has("attempt.started") if e["seq"] != first["seq"]],
      "每一轮挑错都是新会话")
    raised = [e["data"] for e in run.has("issue.raised")]
    sent = run.has("issue.sent_back")[0]["data"]
    c([x["id"] for x in raised] == ["I1", "I2"] and sent["subtasks"] == [{"subtask": "T1", "issues": ["I1"]}] and sent["lead"] == ["I2"],
      f"T1 的问题发回 T1，说不清是谁的交给负责人（{sent}）")
    t1 = [e["data"] for e in run.has("attempt.started", subtask="T1")]
    c(len(t1) == 2 and t1[1]["session"] == t1[0]["session"] and raised[0]["what"] in t1[1]["prompt"],
      "T1 在原来的会话里改，问题原样交给它")
    c([e["data"]["id"] for e in run.has("issue.resolved")] == ["I1"], "第二轮确认 I1 已经解决，I2 还在")
    left = delivered["issues"]
    c([(i["id"], i.get("declined")) for i in left] == [("I2", "用户要的就是这样")] and delivered["critique"]["rounds"] == 2,
      f"负责人写明不改的 I2 和理由列在交付里（{left}，{delivered['critique']}）")
    c(delivered["merge"]["state"] == "held" and "1 个问题没解决" in delivered["merge"]["note"] and not os.path.exists(f"{t.repo}/notes.md"),
      f"有问题没解决：照常交付，结果先不放进分支（{delivered['merge']}）")

    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    pills = {x["id"]: x["pill"]["text"] for x in view["subtasks"]}
    issues = {t: [(i["id"], i["pill"]["text"], i["detail"]) for i in e["issues"]] for t, e in view["page"]["subtasks"].items() if e.get("issues")}
    c([x[:2] for x in issues["T1"]] == [("I1", "已解决")] and [x[:2] for x in issues["C1"]] == [("I1", "已解决"), ("I2", "负责人不改")]
      and issues["C1"][1][2].endswith("负责人不改：用户要的就是这样"),
      f"服务端：T1 和挑错 C1 的页上都写着问题到了哪一步（{issues}）")
    page = view["page"]["issuesPage"]
    c(view["review"]["unresolved"] == "1 个问题没解决" and view["capsule"]["text"] == "已交付 · 有没完成的" and page
      and not view["page"]["changes"]["reports"], f"服务端：交付卡片写「1 个问题没解决」和 Janus 发布的页面，不算成果（{page}）")
    link, html = page_html(ctx, run.id, page)
    c(left[0]["what"] in html and left[0]["basis"] in html and "用户要的就是这样" in html and left[0]["id"] in html,
      "打开这一页，能看到问题的原文、依据和负责人不改的理由")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["pill"] for x in r["subtasks"]} == pills
           and {t: [(i["id"], i["pill"], i["detail"]) for i in e] for t, e in r["issues"].items()} == issues
           and r["review"]["unresolved"] == view["review"]["unresolved"] and r["review"]["issuesPage"]["artifact"] == page["artifact"],
           "子任务、问题和交付卡片和服务端一致", pages=("talk", "plan", "subtask:T1", "subtask:C1", "audit"))
    # The group as the person reads it: each round's findings once, what the second still saw, and nothing Janus
    # told an agent drawn as the person's words.
    rows = view["sessions"]["member:lead"]["rows"]
    group = [r["post"] for r in rows if r["kind"] == "post"]
    found = [(p["subtask"], p["found"]["title"], p["found"].get("still", ""), p["found"]["tone"]) for p in group if p.get("found")]
    c(found == [("C1", "挑出 2 个问题", "", "amber"), ("C2", "没有发现新问题", "之前的还在：I2", "amber")],
      f"服务端：团队动态里每一轮挑错的结果只有一张卡片，第二轮写明 I2 还在（{found}）")
    back = [p["text"] for p in group if p["kind"] == "rework"]
    c(back and all("（依据：" in x and "\n  依据" not in x for x in back), f"服务端：发回去的问题和依据分得开（{back}）")
    bubbles = [b["text"] for line in view["lines"].values() if line["kind"] == "bubbles" for b in line["items"]]
    c(not any("[Janus]" in b for b in bubbles), f"服务端：Janus 对 Agent 说的话不画成用户的（{bubbles}）")
    heads = [r["running"] for r in view["sessions"]["subtask:T1"]["rows"] if r["kind"] == "head"]
    c(len(heads) == 2 and not any(heads), f"服务端：T1 两次尝试各是一轮，都结束了（{heads}）")
    ctx.ui(c, run.id, lambda r, s: [p["drawn"]["still"] for p in r["posts"] if (p["drawn"] or {}).get("found")] == ["", "之前的还在：I2"],
           "团队动态里第二轮挑错写着 I2 还在", pages=("talk",))
    if ctx.app:
        st = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk")
        c(not any(page["artifact"] in u for u in opened(st, run.id)), "应用：Janus 列问题的页面不自动打开")
        st = ctx.app.until(lambda s: any(page["artifact"] in u for u in opened(s, run.id)), "点卡片上的「打开」", "report-open issues")
        c(opened(st, run.id)[-1].endswith(link), "应用：交付卡片上的「打开」在浏览器里打开这一页")
        for look in ("light", "dark"):
            for at in ("talk", "audit"):
                shot = f"{run.id}-{at}-{look}"
                ctx.app.do(f"appearance {look}", f"page {at}", f"shot {shot}")
                c(drawn(ctx.app.picture(shot)), f"应用：{at} 页的 {look} 外观画出来了（{shot}.png）")
        ctx.app.do("appearance system", "page talk")
    # The person answers one of them on the page: the lead gets the issue's id and words with the answer, and
    # nothing is settled or merged by it.
    name = f"{left[0]['id']} {left[0]['what']}"
    answer = {"comments": [{"kind": "form", "label": "没解决的问题", "data": {name: ["要改", "写上单位"]}}]}
    http(ctx.addr, "POST", link, answer, local=False, headers={"Origin": f"http://{ctx.addr}"})
    told = wait(lambda: [e["data"]["text"] for e in run.has("user.message", to="lead") if "写上单位" in e["data"].get("text", "")], "负责人收到回复")
    c(name in told[0] and "要改" in told[0] and told[0].startswith("用户在 Janus 列的「没解决的问题」"), f"回复送到负责人，写明是哪一条（{told[0]}）")
    c(len(run.has("issue.resolved")) == 1 and not run.has("run.merged") and not os.path.exists(f"{t.repo}/notes.md"),
      "回复不改问题的状态，也不触发合并")
    wait(lambda: ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["review"]["stage"] == "delivered", "负责人答完这条回复")
    # The person asks for it in the conversation: the lead merges it with git, and Janus finds it there.
    run.say("这个问题先不管，合并吧 [merge]")
    c(read_file(f"{t.repo}/notes.md") == "T1\nT1\n" and run.has("run.merged")[-1]["data"]["acceptedIssues"] == [left[0]["id"]],
      f"用户在对话里要求合并后，结果带着这个问题放进分支，问题记为用户已接受")

    # Nothing changed: nobody has anything to look at.
    quiet = ctx.team("critique-none", members=("m1",))
    look = quiet.run("只查一下")
    look.orchestrate(subtask("T1", quiet.member("m1")))
    look.read_board(lambda b: "[完成] T1" in b)
    done = look.finish("## 结论\n查过了")["data"]
    c(not look.has("critique.opened") and "critique" not in done, "什么都没改的任务不挑错，直接交付")


@scenario("critique-last")
def critique_last(ctx, c):
    """挑错最多两轮：第二轮还有问题时再改最后一次就交付，不挑第三轮；改过的问题写「已经改过，还没有人再确认」，和没动过的分开，结果先不放进分支；应用里的子任务、问题、交付卡片和 Janus 列问题的页面都这样写"""
    t = ctx.team("critique-last", members=("m1", "m2"), script={
        "T1": ["write:notes.md", "write:notes.md", "leave:I2,notes.md"], "C1": ["find:T1"], "C2": ["still find:T1"]})
    run = t.run("写一份笔记")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    delivered = run.finish("## 结论\n笔记写好了")["data"]
    c([e["data"]["subtasks"][0]["critique"]["round"] for e in run.has("critique.opened")] == [1, 2] and delivered["critique"]["rounds"] == 2,
      f"挑了两轮，没有第三轮（{delivered['critique']}）")
    sent = [(e["data"]["subtasks"], e["data"]["last"]) for e in run.has("issue.sent_back")]
    c(sent == [([{"subtask": "T1", "issues": ["I1"]}], False), ([{"subtask": "T1", "issues": ["I1", "I2"]}], True)]
      and len(run.has("attempt.started", subtask="T1")) == 3, f"第二轮找出的问题也发回 T1 改了一次（{sent}）")
    c([(i["id"], i.get("reworked", False)) for i in delivered["issues"]] == [("I1", True), ("I2", False)],
      f"改过的 I1 和 T1 写明没有改的 I2 分得开（{delivered['issues']}）")
    c(delivered["merge"]["state"] == "held" and not run.has("run.merged") and not os.path.exists(f"{t.repo}/notes.md"),
      f"还没有人确认，结果先不放进分支（{delivered['merge']}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    pills = {x["id"]: x["pill"]["text"] for x in view["subtasks"]}
    issues = {t: [(i["id"], i["pill"]["text"], i["detail"]) for i in e["issues"]] for t, e in view["page"]["subtasks"].items() if e.get("issues")}
    page = view["page"]["issuesPage"]
    c([x[:2] for x in issues["T1"]] == [("I1", "改过，没确认"), ("I2", "没解决")] and "已经改过，还没有人再确认" in issues["T1"][0][2],
      f"服务端：T1 的页上写着哪个改过、还没有人确认（{issues['T1']}）")
    c(view["review"]["unresolved"] == "1 个问题没解决、1 个问题改过但还没有人确认", f"服务端：交付卡片分开数（{view['review']['unresolved']}）")
    _, html = page_html(ctx, run.id, page)
    c(html.count("已经改过，还没有人再确认") == 1 and "还要改" in html and "可以不改" in html, "列问题的页面写明哪个改过、还没有人确认")
    c("第 3 轮" not in str(view) and "第 3 轮" not in str(run.events()), "哪里都没有「第 3 轮」")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["pill"] for x in r["subtasks"]} == pills
           and {t: [(i["id"], i["pill"], i["detail"]) for i in e] for t, e in r["issues"].items()} == issues
           and r["review"]["unresolved"] == view["review"]["unresolved"],
           "子任务、问题和交付卡片和服务端一致", pages=("talk", "subtask:T1", "subtask:C2"))


@scenario("critique-gaps")
def critique_gaps(ctx, c):
    """自己写明的缺口：交结果时说没查到的不触发返工，挑错的人点名要补的那一处才发回去，写着怎样算改好，用到它的下游跟着改，别的子任务不重开；改完又写明的缺口不再发回；剩下的在交付卡片和 Janus 列的页面上写成已知缺口，不算没解决，结果照常合并"""
    t = ctx.team("critique-gaps", members=("m1", "m2", "m3"), script={
        "T1": ["gaps:2,cost.md"], "T2": ["gaps:2,price.md"], "T3": ["gaps:1,sum.md"], "C1": ["close:I1>T3"]})
    m = t.member
    run = t.run("研究一家公司的股票")
    # T1 first, so that its gaps are I1 and I2.
    run.orchestrate(subtask("T1", m("m1")), subtask("T2", m("m2"), deps=["T1"]), subtask("T3", m("m3"), deps=["T1", "T2"]))
    run.read_board(lambda b: "[完成] T3" in b)
    delivered = run.finish("## 结论\n研究完了")["data"]
    required = [e["data"] for e in run.has("issue.required")]
    c([(x["id"], x["critique"]) for x in required] == [("I1", "C1")], f"五处缺口里挑错的人只点名 I1（{required}）")
    sent = [e["data"]["subtasks"] for e in run.has("issue.sent_back")]
    ran = {x: len(run.has("attempt.started", subtask=x)) for x in ("T1", "T2", "T3")}
    c(len(sent) == 1 and sent[0][0] == {"subtask": "T1", "issues": ["I1"]} and ran == {"T1": 2, "T2": 1, "T3": 2},
      f"只有 T1 和用到它的 T3 又做了一次，T2 没有重开（{sent}，{ran}）")
    again = run.has("attempt.started", subtask="T1")[-1]["data"]["prompt"]
    c(required[0]["how"] in again and "I2" not in again, "发回 T1 的只有 I1，写着怎样算改好")
    c([e["data"]["id"] for e in run.has("issue.resolved")] == ["I1"] and len(run.has("critique.opened")) == 2,
      "第二轮确认 I1 补上了，返工时又写明的缺口没有再发回去")
    left = delivered["issues"]
    c(left and all(i["kind"] == "gap" and "required" not in i for i in left) and "I1" not in [i["id"] for i in left],
      f"其余的都作为已知缺口列在交付里（{[i['id'] for i in left]}）")
    c(delivered["merge"]["state"] == "merged" and os.path.exists(f"{t.repo}/cost.md"), f"已知缺口不挡合并（{delivered['merge']}）")

    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    page = view["page"]["issuesPage"]
    issues = {t: [(i["id"], i["pill"]["text"], i["detail"]) for i in e["issues"]] for t, e in view["page"]["subtasks"].items() if e.get("issues")}
    c(view["capsule"]["text"] == "已交付" and view["review"]["unresolved"] == f"{len(left)} 个已知缺口",
      f"服务端：照常「已交付」，卡片写有几个已知缺口（{view['capsule']}，{view['review']['unresolved']}）")
    c([x[:2] for x in issues["T1"]][:2] == [("I1", "已解决"), ("I2", "已知缺口")], f"服务端：T1 的页上分得开补上的和已知缺口（{issues['T1']}）")
    _, html = page_html(ctx, run.id, page)
    c("已知缺口" in html and "没解决的问题" not in html and all(i["what"] in html and i["basis"] in html for i in left),
      "列出来的页面标题是「已知缺口」，每一处都是原文和依据")
    ctx.ui(c, run.id, lambda r, s: r["capsule"] == "已交付" and r["capsuleTone"] != "amber"
           and {t: [(i["id"], i["pill"], i["detail"]) for i in e] for t, e in r["issues"].items()} == issues
           and r["review"]["unresolved"] == view["review"]["unresolved"] and r["review"]["issuesPage"]["artifact"] == page["artifact"],
           "已知缺口和交付卡片和服务端一致，不变橙色", pages=("talk", "subtask:T1"))


@scenario("critique-first", own=True)
def critique_first(ctx, c):
    """并发上限内的先后：同时只能做一个子任务时，依赖都完成、只在排队的子任务写「排队中」，依赖没完成的写「等上游」；负责人要求挑错的子任务完成后，对它的挑错先于排在前面的普通子任务开始，依赖它的下游等挑错结束；应用里子任务的状态和服务端一致"""
    # A server of its own: one subtask in progress at a time.
    with ctx.private("critique-first", JANUS_MAX_CONCURRENT_ATTEMPTS="1", **ctx.short_waits) as ctx:
        t = ctx.team("critique-first", members=("m1", "m2", "m3"),
                     script={"T1": ["hold:t1-go"], "C1": ["hold:c1-go"], "T2": ["hold:t2-go"]})
        m = t.member
        run = t.run("先挑错再接着做")
        run.orchestrate(subtask("T1", m("m1"), critique=True), subtask("T2", m("m3")), subtask("T3", m("m2"), deps=["T1"]))
        run.wait_event("attempt.started", subtask="T1")

        def pills():
            """Each subtask's status and pill as the server words them in Chinese."""
            view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
            return {x["id"]: (x["status"], x["pill"]["text"]) for x in view["subtasks"]}

        def shown(want):
            """The app draws these subtasks' pills (the others are not checked)."""
            return lambda r, s: {k: v for k, v in ((x["id"], x["pill"]) for x in r["subtasks"]) if k in want} == want

        p = pills()
        c(p["T2"] == ("pending", "排队中") and p["T3"] == ("pending", "等上游"),
          f"T1 占着唯一的位置：没有依赖的 T2 写「排队中」，等 T1 的 T3 写「等上游」（{p}）")
        ctx.ui(c, run.id, shown({"T2": "排队中", "T3": "等上游"}),
               "子任务的状态和服务端一致：T2 排队中、T3 等上游", pages=("talk",))

        t.fake.touch("t1-go")
        run.wait_event("attempt.started", subtask="C1")
        c(not run.has("attempt.started", subtask="T2"), "T1 完成后空出的位置给了对它的挑错 C1，T2 仍在排队")
        p = pills()
        c(p["C1"][1] == "挑错中" and p["T2"][1] == "排队中" and p["T3"][1] == "等上游",
          f"C1 写「挑错中」，T2 仍在排队，T1 完成了但 T3 还等着挑错（{p}）")
        ctx.ui(c, run.id, shown({"C1": "挑错中", "T2": "排队中", "T3": "等上游"}),
               "C1 挑错中、T2 排队中、T3 等上游", pages=("page talk",))  # a picture of its own name

        t.fake.touch("c1-go")
        t.fake.touch("t2-go")
        for id_ in ("T2", "T3"):
            run.wait_event("subtask.succeeded", subtask=id_)
        seq = {e["subtask"]: e["seq"] for e in reversed(run.has("attempt.started"))}  # each one's first start
        c(seq["T1"] < seq["C1"] < min(seq["T2"], seq["T3"]), f"开始的先后是 T1、C1，然后才是 T2 和 T3（{seq}）")
        run.finish()
