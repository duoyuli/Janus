"""What the steward reads when the person asks: any chat or run by its id, whoever started it, and one
project as a whole, straight from Janus's own records. What it dispatches is in steward_teams.py."""

from lib import wait
from scenarios import scenario
from scenarios.hub_asks import desk_team, handed_out
from scenarios.steward import ask, call
from stand_in_steward import stand_in_sidecar


@scenario("steward_reads", own=True, budget=90)
def steward_reads(ctx, c):
    """用户问起时，管家按 id 看任何一个对话或任务，不用加「Agent 会话」信息源：用户自己和接口人的对话列出说过的话、每轮的结论和派出去的活，能接着看进那个团队任务；单个 Agent 的对话能按编号展开某一条的全文；问一个项目怎样，一次列出接口人、团队任务和单人对话，不混进别的项目；用户自己开的对话只能看，管家替用户说话被拒"""
    with ctx.private("steward-reads") as ctx:
        stand_in_sidecar(ctx.home, ctx.python)
        ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-steward-reads-0123"})
        ctx.api("POST", "/api/steward/consent", {"agree": True})
        view = lambda: ctx.api("GET", "/api/steward?lang=zh")

        def said(words, tool, args):
            reply = ask(ctx, words, call(tool, args))
            return next(m["text"] for m in view()["messages"] if m["id"] == reply["id"])

        t, desk, pid = desk_team(ctx, "steward-reads")
        c(not [s for s in view()["sources"] if s["kind"] == "sessions"], "没有加「Agent 会话」信息源")

        def start(who, text, project=pid):
            chat = ctx.run(ctx.api("POST", "/api/start", {"who": who, "project": project, "text": text})["id"])
            wait(lambda: ctx.replied(chat.id, text), f"{text}：有回复", 60)
            return chat

        hub = start({"employee": desk}, "把对账理一理")
        ending = "密钥在第二页，" + "细节" * 1500 + "尾巴在这里"
        alone = start({"agent": t.agent()}, "汇率怎么取的，" + ending)
        other = ctx.api("POST", "/api/start", {"who": {"agent": t.agent()}, "project": t.project["id"], "text": "别的项目的事"})["id"]
        work = handed_out(ctx, t, hub, goal="把对账拆开做", title="拆开对账", to=t.preset["id"])
        work.finish("结论：对账拆成了三步。")
        wait(lambda: [e for e in hub.has("user.message") if (e["data"].get("handed") or {}).get("id") == work.id], "做完的交回接口人", 60)

        seen = said("接口人那边怎样", "run_status", {"run": hub.id})
        c("把对账理一理" in seen and work.id in seen and "拆开对账" in seen, f"接口人的对话：用户说的话、派出去的活和它的状态（{seen[:120]}）")
        seen = said("那个任务呢", "run_status", {"run": work.id})
        c("把对账拆开做" in seen and "对账拆成了三步" in seen, f"接着看进团队任务：目标和交付（{seen[:120]}）")
        seen = said("汇率那个呢", "run_status", {"run": alone.id})
        c("汇率怎么取的" in seen and ending not in seen and len(seen) < 5000, f"单个 Agent 的对话先给骨架，长的截短（一共 {len(seen)} 字，{seen[:120]}）")
        whole = said("第一条说了什么", "run_status", {"run": alone.id, "entry": 1})
        c(ending in whole, "按编号展开，是那一条的全文")

        seen = said("账本这个项目怎样", "overview", {"project": pid})
        c(all(x in seen for x in (hub.id, work.id, alone.id)) and other not in seen, f"一次看清一个项目：接口人、团队任务和单人对话都在，别的项目不在（{seen[:200]}）")
        before = len(alone.events())
        refused = said("让他快点", "tell_run", {"run": alone.id, "text": "快点"})
        c("快点" not in "".join(e["text"] for e in alone.events()[before:]) and not alone.has("user.message", actor="steward"), f"用户自己开的对话，管家说不了话（{refused[:80]}）")
