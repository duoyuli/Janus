"""What the person answers and reviews in a task: an agent's requests."""

import json

from app import drawn
from lib import subtask
from scenarios import scenario, tab_to

NOTE = "补充说明，或写别的回答"


@scenario("requests")
def requests(ctx, c):
    """审批、提问、表单和负责人的决定：卡片和服务端一致，点了立刻有反馈，答复原样到 Agent；没填完不能提交，别处答过了卡片自己消失"""
    ctx.serve()
    t = ctx.team("asks", lead="claude", members=("m1", "m2", "m3"), script={"T1": ["permission"], "T2": ["elicit-choices"], "T3": ["permission-edit"]})
    run = t.run("需要用户决定的目标")
    lead = run.lead()
    run.orchestrate(*(subtask(f"T{i}", t.member(f"m{i}")) for i in (1, 2, 3)))
    text, err = lead.call("ask_user", {"question": "部署到哪个环境？", "why": "需要用户的账号", "options": ["测试", "生产"], "recommend": "测试"})
    c(not err, "负责人用 ask_user 把决定交给用户")
    first, edit = run.wait_event("approval.requested", subtask="T1"), run.wait_event("approval.requested", subtask="T3")
    form = run.wait_event("input.requested", subtask="T2")
    asked = run.wait_event("question.escalated", actor="lead")
    keys = {name: e["data"]["key"] for name, e in (("T1", first), ("T2", form), ("T3", edit), ("lead", asked))}

    app = ctx.open()
    app.ready()

    def cards(s):
        return {x["key"]: x for x in (s.get("part") or {}).get("cards", [])}

    # The edit it asks about comes with the session the view is read for.
    app.do(f"part requests run:{run.id} subtask:T3")
    st = app.until(lambda s: len(cards(s)) == 4, "四件事都有卡片")
    served = {x["key"]: x for x in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["cards"]}
    c({k: x["title"] for k, x in cards(st).items()} == {k: x["title"] for k, x in served.items()} and all(x["open"] for x in cards(st).values()),
      f"卡片的标题和服务端一致，都能答（{[x['title'] for x in cards(st).values()]}）")
    app.do("appearance light", "size 1024x768", "shot requests-light")
    c(drawn(app.picture("requests-light")), "四张卡片，浅色，1024×768（requests-light.png）")

    st = app.do("bring 拒绝", "shot requests-approval")
    c("拒绝" in st["part"]["whole"] and drawn(app.picture("requests-approval")), "审批的命令和选项（requests-approval.png）")

    # An approval: the options are the agent's, in its order.
    labels = [a["label"] for a in served[keys["T1"]]["actions"]]
    c(set(labels) <= set(st["clickable"]) and len(labels) == 3, f"审批的按钮是 Agent 给的选项（{labels}）")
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
    st = app.do(f"fill {NOTE} 先别发公告", "shot requests-note")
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
    app.do("appearance dark", "shot requests-dark", "click 提交")
    c(drawn(app.picture("requests-dark")), "深色（requests-dark.png）")
    app.until(lambda s: not cards(s), "交了的表单消失")
    c(run.wait_event("subtask.succeeded", subtask="T2")["data"]["summary"] == 'accept {"backup": true, "env": "staging", "retries": 3, "tell": ["chat"], "words": "第一版"}',
      "表单的内容原样回到 Agent，没填的不带")

    # A question in words alone, in English.
    text, err = lead.call("ask_user", {"question": "版本叫什么？", "why": "只有你能定"})
    key = run.wait_event("question.escalated", actor="lead", data__question="版本叫什么？")["data"]["key"]
    st = app.until(lambda s: key in cards(s), "没有选项的提问")
    c(not err and "回答" not in st["clickable"], "没写之前「回答」点不了")
    tab_to(app, "你的回答")
    app.do("letters 冬至版", "key enter")
    app.until(lambda s: key not in cards(s), "用文字答过的提问消失")
    c("冬至版" in json.dumps(run.wait_event("question.answered", data__key=key)["data"], ensure_ascii=False), "用键盘走到输入框，写完按回车就是回答")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"执行中没有出错（{st['unknown']} {st['problems']}）")
