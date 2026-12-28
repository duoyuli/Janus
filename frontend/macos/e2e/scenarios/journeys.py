"""The main journeys: a goal from submission to delivery, with each built-in lead."""

import base64
import json
import re
import socket
import time
from urllib.parse import quote

from lib import HOMES, Mcp, jsonl, local_token, subtask, wait
from scenarios import scenario

# A 1×1 PNG: what a pasted screenshot looks like to Janus.
PNG = base64.b64encode(bytes.fromhex(
    "89504e470d0a1a0a0000000d4948445200000001000000010806000000"
    "1f15c4890000000d49444154789c6360f8cf00000301010018dd8db4000000"
    "0049454e44ae426082")).decode()


@scenario("goal-codex")
def goal_codex(ctx, c):
    """目标全流程（Codex 负责人）：编排校验、看板令牌、进展与提问、交付、输出、导出、事件流、过期和重复的操作"""
    t = ctx.team("goal-codex", members=("m1", "m2"), script={"T1": ["write:notes.md"], "T2": ["ask", "ok"]})
    m1, m2 = t.member("m1"), t.member("m2")
    run = t.run("写一份笔记", images=[{"data": PNG, "name": "草图.png", "mimeType": "image/png"}])
    lead = run.lead()
    system = [e for e in run.events() if e["type"] == "session.prompt" and e.get("to") == "lead" and e["data"].get("channel") == "collaboration"]
    brief = json.dumps(system[:1], ensure_ascii=False)
    c(("你是 Janus 团队的负责人" in brief or "You are the lead of the Janus team" in brief) and "janus.orchestrate" not in brief,
      "负责人说明在系统层注入，先于 /goal；说明里不列工具，工具由看板服务器的 instructions 列出")
    c("[Image 1]" in brief and re.search(r"[/\\]attachments[/\\]", brief), "随目标粘贴的图片以路径写进负责人说明")
    c(lead.tools() == ["board", "orchestrate", "wait", "reply", "retry", "amend", "cancel", "issues", "merge", "ask_user",
                       "settle_questions", "recall", "remember", "publish_artifact", "read_artifact"],
      "负责人有 11 个看板工具（含写明哪些问题不改的 issues、撤回已答问题的 settle_questions、按用户的要求合并的 merge）、项目记忆的读写和 Artifacts 的 2 个工具")

    # Validation first: every problem at once, and nothing starts.
    text, err = lead.call("orchestrate", {"subtasks": [
        {"id": "T1", "title": "写笔记", "description": "写", "member": "nobody"},
        {"id": "T2", "title": "定名", "description": "定", "member": m2, "deps": ["T9"]}]})
    c(err and "nobody" in text and "T9" in text and "accept" in text, "不合格的编排一次列出全部问题")
    c(run.has("orchestration.rejected") and not run.has("subtask.assigned"), "被拒绝的编排一个任务都不启动")
    text, err = lead.call("orchestrate", {"subtasks": [subtask("T1", m1), subtask("T2", m2, dependsOn=["T1"])]})
    c(err and "子任务 T2：不认识的字段 `dependsOn`" in text and "`deps`" in text and not run.has("subtask.assigned"),
      f"编排里有不认识的字段时整份不通过，写明是哪个子任务的哪个字段和可用的字段（{text[:120]}）")
    run.orchestrate(subtask("T1", m1, description="在 notes.md 写笔记", owns=["notes.md"]),
                    subtask("T2", m2, deps=["T1"], description="给笔记定个名字"))
    text, err = lead.call("orchestrate", {"subtasks": [subtask("T1", m1)]})
    c(err and "重复" in text, "任务 id 在多次编排之间不能重复")

    # Each session's board URL is bound to its owner.
    t1 = t.fake.board(run.id, "T1")
    c(t1.tools() == ["board_post", "board", "submit", "ask", "recall", "remember"],
      "协作者只有自己的 4 个工具（含交结果的 submit 和提问的 ask）和项目记忆的读写，没有 Artifacts 的工具")
    text, err = t1.call("board_post", {"kind": "progress", "text": "笔记写了一半"})
    c(not err, "协作者写回进展")
    c(Mcp(t1.url.rsplit("/", 1)[0] + "/lead").post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})[0] == 403,
      "协作者把 URL 改成 lead 被拒绝（403）")
    c(Mcp(t1.url.rsplit("/", 1)[0] + "/T2").post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})[0] == 403,
      "协作者冒充其他任务被拒绝（403）")
    c(Mcp(lead.url.replace(lead.url.split("/")[-2], "0" * 32)).post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})[0] == 403,
      "错误的令牌被拒绝（403）")
    status, _ = Mcp(lead.url).post({"jsonrpc": "2.0", "method": "notifications/initialized"})
    c(status == 202, "MCP 通知返回 202")

    answered = []
    def answer(board):
        if not answered and "[提问] T2" in board:
            text, err = lead.call("reply", {"subtask": "T2", "text": "alpha"})
            answered.append(not err and "已回答" in text)
    board = run.read_board(lambda b: "[完成] T2" in b, on=answer)
    c(answered == [True], "负责人在看板上回答协作者的提问")
    c("[进展] T1" in board and "[完成] T1" in board and "按回答 alpha 完成" in board, "回答回到 T2 的会话，T2 按回答完成")
    c(not run.has("question.escalated"), "协作者的提问先到负责人，不打扰用户")
    detail, err = lead.call("board", {"subtask": "T1"})
    c(not err and "notes.md" in detail, "janus.board 传 subtask 列出 T1 改过的文件")

    delivered = run.finish("目标已完成：笔记写好了")
    c("笔记写好了" in delivered["data"]["summary"], "交付摘要来自负责人的最后回复")

    # What the run left: outputs, the readable diff, the export and the live stream.
    arts = run.has("output.created", subtask="T1")
    diff = next((a for a in arts if a["data"]["kind"] == "subtask_changes"), None)
    c(diff, "T1 保存了 diff 输出")
    if diff:
        status, body, _ = ctx.api("GET", f"{ctx.at(run.id)}/doc?path={quote(diff['data']['path'])}", raw=True)
        c(status == 200 and b"notes.md" in body, "输出可以经这个任务的文档接口读取")
    code, _ = ctx.api_error("GET", f"{ctx.at(run.id)}/doc?path={quote(ctx.home + '/data/janus.db')}")
    c(code == 403, "任务的文档接口不能读 Janus home 中这个任务以外的文件")
    before = [e["seq"] for e in run.events()]
    status, body, headers = ctx.api("GET", f"{ctx.at(run.id)}/export", raw=True)
    seqs = [e["seq"] for e in jsonl(body.decode())]
    c(seqs[:len(before)] == before and "ndjson" in {k.lower(): v for k, v in headers.items()}.get("content-type", ""), f"导出的 NDJSON 与 Run 详情的事件一致（{len(seqs)} 条）")
    c(_sse(ctx, run.id), "SSE 事件流先发送历史事件")

    code, _ = run.act_error("rename", title="改过名的任务", expectedSequence=1)
    c(code == 409, "带过期 expectedSequence 的操作返回 409")
    run.act("rename", title="改过名的任务", commandId="rename-1")
    dup = run.act("rename", title="改过名的任务", commandId="rename-1")
    c(dup.get("duplicate") is True, "同一个 commandId 只执行一次")
    c(run.status() == "delivered", "交付就是结束，任务停在已交付")
    code, _ = ctx.api_error("DELETE", f"{ctx.at(run.id)}x")
    c(code == 404, "删除不存在的 Run 返回 404")
    if ctx.app:
        # The documents the round changed are deliverables too: the side panel lists notes.md under 交付物.
        st = ctx.ui(c, run.id, lambda r, s: any(p.endswith("/notes.md") for p in r["deliverables"]), "右栏「文件」的交付物列出这一轮改的文档")
        # In Git the 文件 page shows changes as diffs, not each file an agent wrote or read.
        c(st["run"]["written"] == [], f"Git 仓库里右栏「文件」不逐个列 Agent 写或读过的文件（{st['run']['written']}）")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["status"] for x in r["subtasks"]} == {"T1": "succeeded", "T2": "succeeded", "C1": "succeeded"}
           and r["delivered"], "T1、T2 和交付前的挑错 C1 已完成，Run 已交付",
           pages=("talk", "audit", "subtask:T2", "member:lead"))


def _sse(ctx, run):
    """The first message of the stream is the run's first event, asked for as the app asks: with
    the local token of the server's Janus home."""
    host, port = ctx.addr.split(":")
    token = local_token(HOMES[ctx.addr])
    s = socket.create_connection((host, int(port)), timeout=10)
    s.sendall(f"GET /api/runs/{run}/stream?after=0 HTTP/1.1\r\nHost: {ctx.addr}\r\nAccept: text/event-stream\r\n"
              f"Authorization: Bearer {token}\r\n\r\n".encode())
    buf = b""
    while not (b"data:" in buf and b"\n\n" in buf.split(b"data:", 1)[1]):
        chunk = s.recv(65536)
        if not chunk:
            break
        buf += chunk
    s.close()
    data = buf.split(b"data:", 1)[-1].split(b"\n", 1)[0].strip()
    try:
        return json.loads(data)["seq"] == 1
    except (ValueError, KeyError):
        return False


@scenario("goal-claude")
def goal_claude(ctx, c):
    """Claude Code 负责人：看板消息推送进会话、交付后新的 /goal（期间提问仍归负责人）、随目标和消息粘贴的图片、看过的交付离开收件箱、在收件箱忽略和推迟它"""
    t = ctx.team("goal-claude", lead="claude", members=("m1",), script={"T1": ["ask", "ok"], "T2": ["ask", "ok"]}, fake_files=("steer",))
    m1 = t.member("m1")
    run = t.run("按截图修好页面", images=[{"data": PNG, "name": "截图.png", "mimeType": "image/png"}])
    lead = run.lead()
    created = run.wait_event("run.created")
    c(len(created["data"]["images"]) == 1 and created["data"]["images"][0]["path"].startswith(ctx.home), "目标的图片保存在 Janus home 中这个 Run 的目录")
    if ctx.app:
        # The goal's picture opens large in the app, from its thumbnail in the goal's bubble at the top of
        # the conversation, as a steward message's does; the menu's zoom commands come on with it.
        stored = created["data"]["images"][0]["path"]
        label = f"图片 {stored.rsplit('/', 1)[-1]}"
        ctx.app.until(lambda s: label in s["clickable"], "对话开头目标的气泡里有图片的缩略图", f"open {ctx.owner(run.id)}:{run.id}", "page talk")
        ctx.app.do(f"click {label}")
        st = ctx.app.until(lambda s: s["largeImage"], "目标的图片点开了")
        served = (st["largeImageOf"] or {}).get("served", "")
        c(served.startswith(f"{ctx.at(run.id)}/image?path=") and st["largeImage"]["fit"] == 1,
          f"应用：点任务里目标图片的缩略图，在应用里看大图，不再跳到「预览」（{served}）")
        st = ctx.app.do("large-image close")
        c(st["largeImage"] is None, "应用：关上任务里的大图")
    run.orchestrate(subtask("T1", m1))
    t.fake.wait_call("steer ", 30)
    c("[提问] T1" in t.fake.calls().split("steer ", 1)[1], "协作者的提问推送进支持插话的负责人会话（_session/steering）")
    run.wait_event("message.delivered", data__applied=True)
    c(True, "插话被读到后记为送达")
    text, _ = lead.call("wait", {"timeout_sec": 1})
    c("[提问] T1" not in text, "推送过的消息不再由 wait 返回")
    lead.call("reply", {"subtask": "T1", "text": "beta"})
    run.wait_event("subtask.succeeded", subtask="T1")
    run.finish("页面修好了")
    c(run.status() == "delivered", "第一个目标交付")

    t.fake.remove("lead-go")
    run.act("message", text="/goal 再加一个页脚", member="lead")
    t.fake.wait_call("goal 再加一个页脚")
    c(True, "交付后负责人会话接受新的 /goal")
    run.orchestrate(subtask("T2", m1))
    t.fake.wait_call("[提问] T2", 30)
    c(not run.has("question.escalated"), "交付后负责人推进新目标时，协作者的提问推送给负责人，不转给用户")
    lead.call("reply", {"subtask": "T2", "text": "alpha"})
    run.wait_event("subtask.succeeded", subtask="T2")
    run.act("message", text="页脚参考这张图", member="lead", images=[{"data": PNG, "name": "页脚.png", "mimeType": "image/png"}])
    t.fake.wait_call("steer 页脚参考这张图")
    c("[Image 1]" in t.fake.calls().split("steer 页脚参考这张图", 1)[1].split("\n", 1)[0], "消息里粘贴的图片随插话进入进行中的目标")
    t.fake.finish_lead("页脚也加好了")
    wait(lambda: len(run.has("run.delivered")) >= 2, "第二次交付")
    c(True, "新的目标完成后再次交付")
    code, text = ctx.api_error("POST", "/api/start", {"text": "x", "project": t.project["id"], "who": {"preset": t.preset["id"]}, "images": [{"data": "bm90IGFuIGltYWdl", "name": "a.png"}]})
    c(code == 400, f"不是图片的附件被拒绝（{text.strip()[:60]}）")
    ctx.ui(c, run.id, lambda r, s: r["status"] == "delivered" and {x["id"] for x in r["subtasks"]} == {"T1", "T2"},
           "两个目标的任务都在，Run 已交付", pages=("talk", "member:lead"))
    if ctx.app:
        key = f"{run.id}/delivered-{len(run.has('run.delivered'))}"
        # The page above showed it, so it has been seen: gone here and on the server. Brought back to
        # go on with, with the inbox open, not its page.
        ctx.app.until(lambda s: not [e for e in s["pending"] + s["later"] if e["run"] == run.id], "看过的交付离开收件箱", "open inbox")
        c(not [e for e in ctx.api("GET", "/api/inbox")["pending"] if e["run"] == run.id], "应用显示过任务页，这次交付就从收件箱消失，服务端也没有")
        ctx.api("POST", "/api/inbox/marks", {"key": key})
        st = ctx.app.until(lambda s: any(e["key"] == key for e in s.get("pending", [])), "拿回来的交付又在收件箱里")
        mine = [e["kind"] for e in st["pending"] if e["run"] == run.id]
        c(mine == ["delivered"], f"应用：交付后这个 Run 在收件箱只有「已交付」一条，负责人这一轮结束不再另算一条（{mine}）")
        st = ctx.app.do("shot inbox-waiting", f"ignore {key}", "shot inbox-ignored")
        c(all(e["key"] != key for e in st.get("pending", []) + st.get("later", [])), "应用：忽略后，已交付的这一项离开收件箱（inbox-ignored.png）")
        c(run.status() == "delivered", "忽略只是不再提醒，Run 仍是已交付")
        server = ctx.api("GET", "/api/inbox")
        c(all(e["key"] != key for e in server["pending"] + server["later"]), "服务端：忽略记在服务端，别的客户端读收件箱也没有这一项")
        # Another client brings it back: the app follows the global stream's `inbox`, no reload.
        ctx.api("POST", "/api/inbox/marks", {"key": key})
        st = ctx.app.until(lambda s: any(e["key"] == key for e in s.get("pending", [])), "另一个客户端拿回后，应用不刷新就重新列出")
        server = ctx.api("GET", "/api/inbox")
        mine = lambda es: [(e["key"], e["title"], e["sub"]) for e in es if e["run"] == run.id]
        c(mine(st["pending"]) == mine(server["pending"]), f"应用收件箱里这个 Run 的条目和服务端逐项一致（{mine(st['pending'])}）")
        keys = lambda es: [e["key"] for e in es]  # noqa: E731
        # Snoozed in the app (「1 小时后」): it waits under 稍后, as the server's `later` has it.
        st = ctx.app.do(f"snooze {key}")
        server = ctx.api("GET", "/api/inbox")
        c(key in keys(st["later"]) and key not in keys(st["pending"]) and key in keys(server["later"]) and key not in keys(server["pending"])
          and mine(st["later"]) == mine(server["later"]), f"应用：推迟后这一项在稍后、不在待处理，和服务端一致（{mine(st['later'])}）")
        st = ctx.app.do(f"wake {key}")
        server = ctx.api("GET", "/api/inbox")
        c(key in keys(st["pending"]) and key not in keys(st["later"]) and key in keys(server["pending"]) and key not in keys(server["later"]),
          "应用：点「现在处理」，它回到待处理，服务端也是")
        # Snoozed for a few seconds by another client: the app lists it under 稍后, then, when the
        # time comes, back in pending on its own (the inbox's `nextWake`), nothing read again by hand.
        back = int(time.time() * 1000) + 5000
        ctx.api("POST", "/api/inbox/marks", {"key": key, "snoozedUntil": back})
        ctx.app.until(lambda s: key in keys(s["later"]), "另一个客户端推迟后，应用不刷新就列在稍后", timeout=5)
        st = ctx.app.until(lambda s: key in keys(s["pending"]), "推迟的时刻到了，应用不刷新就把它放回待处理", timeout=20)
        c(time.time() * 1000 >= back and key in keys(ctx.api("GET", "/api/inbox")["pending"]),
          "应用：另一个客户端推迟几秒，应用先列在稍后，时刻到了自己放回待处理，和服务端一致")
        code, _ = ctx.api_error("POST", "/api/inbox/marks", {"key": key, "snoozedUntil": back, "ignored": True})
        c(code == 400, f"推迟和忽略同时给被拒绝（{code}）")
        code, _ = ctx.api_error("POST", "/api/inbox/marks", {"key": f"{run.id}/nothing-here", "snoozedUntil": back})
        c(code == 404, f"收件箱里没有的条目不能推迟（{code}）")


@scenario("usage")
def usage(ctx, c):
    """用量账本：按模型上报、只报上下文、多轮相加、子任务用时按执行验证返工拆开；接口、时间段用量与应用的数字一致"""
    t = ctx.team("usage", members=("m1", "m2", "m3"), script={"T1": ["usage"], "T2": ["usage-quiet"], "T3": ["usage-turns"]})
    run = t.run("统计用量")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")), subtask("T3", t.member("m3")))
    lead = run.lead()
    def answer(board):
        if "[提问] T3" in board and not run.has("question.answered", subtask="T3"):
            lead.call("reply", {"subtask": "T3", "text": "alpha"})
    run.read_board(lambda b: all(f"[完成] {x}" in b for x in ("T1", "T2", "T3")), on=answer)
    run.finish("用量都记下了")
    ledger = ctx.api("GET", f"{ctx.at(run.id)}/usage")
    by_subtask = {x.get("id") or x.get("subtask"): x for x in ledger["subtasks"]}
    total = lambda x: (x.get("tokens") or {}).get("total")
    c(total(by_subtask.get("T1", {})) == 2000, f"T1 按模型上报：主模型 1500 加子 Agent 500（{total(by_subtask.get('T1', {}))}）")
    c(total(by_subtask.get("T2", {})) is None, f"T2 只报上下文，token 记为未上报（{total(by_subtask.get('T2', {}))}）")
    c(total(by_subtask.get("T3", {})) == 3500, f"T3 两轮相加 1000 + 2500（{total(by_subtask.get('T3', {}))}）")
    c(ledger["run"]["completeness"] == "partial", "有会话没上报时 Run 的用量标为部分上报")
    cost = ledger["run"]["cost"]["lines"]
    c(cost and cost[0]["amount"] == 0.25 and cost[0]["currency"] == "USD", f"费用取 Agent 上报的 0.25 USD：{cost}")
    usage = ctx.api("GET", "/api/usage?period=week")["usage"]
    c(usage["runs"] >= 1 and (usage["tokens"]["total"] or 0) >= 5500, f"时间段用量包括这个 Run（{usage['runs']} 个 Run，{usage['tokens']['total']} tokens）")
    want = ledger["run"]["tokens"]["total"]
    ctx.ui(c, run.id, lambda r, s: r.get("tokens") == want, f"应用算出的 Run 用量与服务一致（{want} tokens）",
           pages=("subtask:T1",))
    # Where the subtasks' time went: three first attempts, all work, no critique or rework.
    tm = ledger["time"]
    c(tm["workMs"] > 0 and tm["critiqueMs"] == 0 and tm["reworkMs"] == 0, f"账本把子任务的时间记为执行（{tm}）")
    ctx.ui(c, run.id, lambda r, s: r.get("subtaskMs") == {"work": tm["workMs"], "critique": 0, "rework": 0}
           and bool(r.get("subtaskTime")),
           "应用的用量明细写出子任务用时，数字与服务一致", pages=("talk", "plan"))
