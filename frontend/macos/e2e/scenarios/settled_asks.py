"""A request that is over anywhere leaves no card behind on the open page: answered from another
client while the person writes on it, or asked by an agent that has since died."""

from app import drawn
from lib import subtask, wait
from scenarios import scenario


@scenario("settled_asks", budget=45)
def settled_asks(ctx, c):
    """任务页开着时，请求在别处答掉或 Agent 退出了，卡片自己消失，点不到没人等的卡片；写了一半的字移到输入框"""
    t = ctx.team("settled-asks", members=("m1", "m2"), script={"T1": ["elicit"], "T2": ["permission", "ok"]})
    run = t.run("先问清楚再做")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    form = run.wait_event("input.requested", subtask="T1")["data"]["key"]
    approval = run.wait_event("approval.requested", subtask="T2")["data"]["key"]

    def cards(s):
        return {x["key"] for x in (s.get("run") or {}).get("cards", [])}

    def served():
        return {x["key"] for x in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["cards"]}

    page = f"open {ctx.owner(run.id)}:{run.id}"
    if ctx.app:
        ctx.app.until(lambda s: cards(s) == {form, approval}, "任务页列出表单和审批", page)
        ctx.app.do(f"card-field {form} name \"写到一半\"")
    # From another client, as the steward or a second window answers it.
    run.act("input", key=form, subtask="T1", action="decline")
    run.wait_event("subtask.succeeded", subtask="T1")
    c(served() == {approval}, "服务端：别处答掉的表单不再等用户")
    if ctx.app:
        s = ctx.app.until(lambda s: cards(s) == {approval}, "别处答掉的表单从开着的页面上消失")
        c("写到一半" in s["run"]["drafts"].get("member:lead", ""), f"应用：写了一半的字移到输入框（{s['run']['drafts']}）")
        ctx.app.do("page talk", "shot settled-asks-kept")
        c(drawn(ctx.app.picture("settled-asks-kept")), "应用：输入框里是没发出去的字（settled-asks-kept.png）")

    t.fake.touch("ask-dies")
    run.wait_event("decision.withdrawn", data__key=approval)
    run.wait_event("attempt.failed", subtask="T2")
    c(not served(), "服务端：Agent 退出后，它的审批跟着撤回，不留下点了没用的卡片")
    late = run.act("approve", key=approval, subtask="T2", allow=True, option="a1")
    c(late.get("settled") == "withdrawn", f"再批准它，服务说已经撤回（{late}）")
    wait(lambda: not [e for e in ctx.api("GET", "/api/inbox")["pending"] if e["run"] == run.id and e["kind"] == "approval"], "收件箱里没有这个审批")
    if ctx.app:
        ctx.app.until(lambda s: not cards(s) and not [e for e in s["pending"] if e["run"] == run.id and e["kind"] == "approval"],
                      "应用：任务页和收件箱里都没有这个审批了")
        c(True, "应用：Agent 退出后，任务页和收件箱里的审批都消失")
    t.fake.finish_lead("停在这里")
