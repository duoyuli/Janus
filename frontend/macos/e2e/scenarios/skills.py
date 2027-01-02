"""Library skills reach agents only through janus-skill-router: the catalog the agent loads from the bundle its
session is handed, the reads it leads to, and what the library shows of them."""

import glob
import os

from app import drawn
from lib import ROOT, read_file, subtask, wait
from scenarios import scenario


@scenario("skills")
def skills(ctx, c):
    """Skill 路由：Agent 从会话拿到的资源包加载 janus-skill-router 的目录，从目录找到 Skill 再读；读取记为 skill.used，资源库显示用过几次和描述的改进提示"""
    good = ctx.api("POST", "/api/library/skills", {
        "name": "e2e-minutes", "description": "把会议记录整理成决定、待办和负责人。在用户要整理会议记录或会议纪要时使用",
        "content": "按决定、待办、负责人三段写。\n"})
    vague = ctx.api("POST", "/api/library/skills", {"name": "e2e-docs", "description": "处理文档", "content": "看情况处理。\n"})
    t = ctx.team("skills", members=("m1",), script={"T1": ["skill:e2e-minutes"]})
    m1 = t.member("m1")
    run = t.run("把周会记录整理一下")
    run.orchestrate(subtask("T1", m1))
    run.wait_event("subtask.succeeded", subtask="T1")
    t.fake.wait_call("skill e2e-minutes read")
    c(True, "协作者从会话拿到的资源包加载 janus-skill-router 的目录，在目录里找到 e2e-minutes，再读它的 SKILL.md")

    pointers = [e for e in run.events() if e["type"] == "session.prompt" and e["data"].get("channel") == "skills"]
    c(not pointers, "系统层不再写 janus-skill-router 的位置：Agent 按自己的方式加载 Skill")
    routers = glob.glob(os.path.join(ctx.home, "data", "goals", run.id, "bundle", m1, "**", "janus-skill-router", "SKILL.md"), recursive=True)
    c(len(routers) == 1, f"协作者的资源包里有一个 janus-skill-router：{routers}")
    md = read_file(routers[0])
    desc = next(line for line in md.splitlines() if line.startswith("description: "))
    c(desc.startswith("description: 每项任务开始时，先读这份目录") and "e2e-minutes（把会议记录整理成决定" in desc,
      f"janus-skill-router 的描述先写什么时候读它，再带上各个 Skill 的描述片段：{desc[:160]}")
    c("- e2e-minutes：把会议记录整理成决定、待办和负责人。在用户要整理会议记录或会议纪要时使用" in md, "目录里每个 Skill 一行，写着完整描述")

    used = run.has("skill.used", subtask="T1")
    c(len(used) == 1 and used[0]["actor"] == m1 and used[0]["data"]["item"] == good["id"],
      f"读 Skill 的 SKILL.md 记一条 skill.used，读目录不算：{[u['data'] for u in used]}")
    lib = ctx.api("GET", "/api/library")
    items = {i["id"]: i for i in lib["resources"]}
    c(items[good["id"]]["uses"]["sessions"] == 1 and items[good["id"]]["uses"]["lastAt"], f"资源库记下 e2e-minutes 被 1 个会话读过：{items[good['id']]['uses']}")
    c(items[good["id"]]["hints"] == [], "写清了做什么和什么时候用的 Skill 没有提示")
    hints = items[vague["id"]]["hints"]
    c(items[vague["id"]]["uses"]["sessions"] == 0 and hints == [{"kind": "short"}], f"描述太短的 Skill 带着改进提示：{hints}")
    c(lib["skillRouter"]["catalog"] == "list", "Skill 不多时，目录直接列出每个 Skill")
    run.finish("整理好了")
    # `/janus:skills` reads what reached T1's session: each skill, where it came from, how often it read it.
    given = ctx.api("GET", f"{ctx.at(run.id)}/resources?key=subtask:T1&lang=zh")["skills"]["rows"]
    minutes = next((r for r in given if r["name"] == "e2e-minutes"), None)
    c(minutes and minutes["used"] == "本会话用过 1 次" and minutes["origin"] == "在 Janus 中新建" and minutes["item"] == good["id"],
      f"会话的资源列出拿到的 Skill、来源和本会话用过几次：{given}")

    if ctx.app:
        names = ("e2e-minutes", "e2e-docs")
        shown = lambda s: {i["name"]: i for i in s.get("skills", {}).get("items", []) if i["name"] in names}  # noqa: E731
        st = ctx.app.until(lambda s: shown(s).get("e2e-minutes", {}).get("sessions") == 1,
                           "应用读到 Skill 的使用次数", "reload", "open settings:library:skill")
        server = {i["name"]: i for i in ctx.api("GET", "/api/library")["resources"] if i["name"] in names}
        app = shown(st)
        for name in names:
            c(app[name]["sessions"] == server[name]["uses"]["sessions"], f"应用：{name} 被几个会话读过和服务端一致（{app[name]['sessions']}）")
            c(app[name]["hints"] == [h["kind"] for h in server[name]["hints"]] and all(app[name]["hintText"]),
              f"应用：{name} 的改进提示和服务端一致，每条都写成了界面语言的文字（{app[name]['hintText']}）")
        c("1" in app["e2e-minutes"]["usage"] and app["e2e-minutes"]["usage"] != app["e2e-docs"]["usage"],
          f"应用：e2e-minutes 显示被几个会话读过、最近一次在什么时候（{app['e2e-minutes']['usage']}）")
        c(app["e2e-docs"]["warning"] and not app["e2e-minutes"]["warning"], f"应用：有提示的 e2e-docs 在行尾标出描述可以改进（{app['e2e-docs']['warning']}）")
        order = [i["name"] for i in st["skills"]["items"]]
        c(order.index("e2e-minutes") < order.index("e2e-docs"), "应用：Skill 路由说明按目录的顺序排，读过的在前（e2e-docs 按名字本应在前）")
        c(st["skills"]["searched"] == (ctx.api("GET", "/api/library")["skillRouter"]["catalog"] == "search"), "应用：说明里的目录方式和服务端一致")
        ctx.app.do("shot library-skill-router")
        c(drawn(ctx.app.picture("library-skill-router")), "应用：资源库的 Skill 页和路由说明画出来了（library-skill-router.png）")
        created = {g["key"]: g["items"] for g in st["skills"]["groups"]}.get("created", [])
        c(set(names) <= set(created), f"应用：在 Janus 中新建的两个 Skill 挂在「在 Janus 中新建」一组下（{st['skills']['groups']}）")
        ctx.app.do("size 1280x1600", "shot library-skill-groups")
        c(drawn(ctx.app.picture("library-skill-groups")), "应用：已添加的 Skill 按来源分组，挂在组标题下画出来了（library-skill-groups.png）")

        # `/janus:skills` in the lead's composer: sending it opens the panel over the composer, and
        # nothing goes to the Agent.
        conv = lambda s: ((s.get("run") or {}).get("conversations") or {}).get("member:lead") or {}  # noqa: E731
        prompts = len(run.has("session.prompt"))
        ctx.app.until(lambda s: conv(s).get("suggestions"), "输入 /janus:skills 的建议", f"open {ctx.owner(run.id)}:{run.id}", "page talk", "draft member:lead /janus:skills")
        ctx.app.do("press return")
        st = ctx.app.until(lambda s: conv(s).get("janus") == "skills" and conv(s).get("resources"), "/janus:skills 打开会话的资源")
        served = ctx.api("GET", f"{ctx.at(run.id)}/resources?key=member:lead&lang=zh")["skills"]["rows"]
        rows = conv(st)["resources"]["rows"]
        c([(r["name"], r["used"]) for r in rows] == [(r["name"], r["used"]) for r in served] and "e2e-minutes" in [r["name"] for r in rows],
          f"应用：/janus:skills 在输入框上方列出负责人会话拿到的 Skill 和用过几次，和服务端一致：{[(r['name'], r['used']) for r in rows]}")
        panel_over_composer(ctx, c, "member:lead", "应用：输入 /janus:skills 打开")
        ctx.app.do("shot session-janus-skill-router")
        c(drawn(ctx.app.picture("session-janus-skill-router")), "应用：/janus:skills 的面板画出来了（session-janus-skill-router.png）")
        c(len(run.has("session.prompt")) == prompts and not conv(st).get("bubbles"), "Janus 命令不发给 Agent，也不进对话")
        # `/janus:mcp` beside it: the servers the router serves this session, as the server says them.
        ctx.app.do("draft member:lead ")
        ctx.app.until(lambda s: conv(s).get("suggestions"), "输入 /janus:mcp 的建议", "draft member:lead /janus:mcp")
        ctx.app.do("press return")
        st = ctx.app.until(lambda s: conv(s).get("janus") == "mcp" and conv(s).get("resources"), "/janus:mcp 打开会话的资源")
        served = ctx.api("GET", f"{ctx.at(run.id)}/resources?key=member:lead&lang=zh")["mcp"]
        shown = conv(st)["resources"]
        c(shown["title"] == served["title"] and [r["name"] for r in shown["rows"]] == [r["name"] for r in served["rows"]]
          and shown["empty"] == served["empty"], f"应用：/janus:mcp 列出这个会话经 Janus 接入的 MCP 服务器，和服务端一致：{shown['empty'] or [r['name'] for r in shown['rows']]}")
        panel_over_composer(ctx, c, "member:lead", "应用：接着输入 /janus:mcp 换成另一个面板", rows=len(served["rows"]))


def session(st, target):
    """How the app shows the conversation of `target` (`member:lead`, `subtask:T1`) of the open record."""
    return ((st.get("run") or {}).get("conversations") or {}).get(target) or {}


def panel_over_composer(ctx, c, target, what, rows=1):
    """The open resources panel of `target`, holding `rows` rows at least, lies over its composer once it stopped
    growing: its bottom not under the composer's top, its top inside the window and the screen. Returns where it is."""
    last = []

    def settled(st):
        shown = session(st, target)
        at = shown["panelLayout"]
        last.append(at if at and len((shown.get("resources") or {}).get("rows") or []) >= rows else None)
        return last[-1] and last[-3:] == [last[-1]] * 3
    at = session(ctx.app.until(settled, f"{what}：面板读完内容、不再变化"), target)["panelLayout"]
    popover, composer = at["popover"], at["composer"]
    where = f"面板 {popover['top']}–{popover['bottom']}，输入框 {composer['top']}–{composer['bottom']}，窗口顶 {at['window']['top']}，屏幕顶 {at['screen']['top']}"
    c(popover["bottom"] <= composer["top"], f"{what}：面板在输入框上方，不盖住它（{where}）")
    c(popover["top"] >= max(at["window"]["top"], at["screen"]["top"]), f"{what}：面板的顶没有超出窗口和屏幕（{where}）")
    return at


@scenario("session-resources", app=True, own=True, budget=110)
def session_resources(ctx, c):
    """/janus:mcp 和 /janus:skills 的面板始终在输入框上方：第一次打开、再次打开、内容多、展开工具列表、窗口矮、不关就换成另一个面板、开着时改窗口高度都不盖住输入框，对话页、任务页和右侧面板里的输入框都一样"""
    with ctx.private("session-resources") as ctx:
        for n in range(1, 9):
            ctx.api("POST", "/api/library/skills", {
                "name": f"e2e-long-{n}", "content": "照着做。\n",
                "description": f"第 {n} 个 Skill，把会议记录整理成决定、待办和负责人。在用户要整理会议记录、会议纪要或者周会内容时使用，也用于整理访谈和评审的记录"})
        fake = os.path.join(ROOT, "backend", "testdata", "fake_mcp.py")
        for n in (1, 2, 3):
            ctx.api("POST", "/api/library/mcp", {"name": f"e2e-tools-{n}", "description": "测试服务器", "transport": "stdio", "command": f"{ctx.python} {fake}"})
        wait(lambda: all((i.get("warm") or {}).get("state") == "ready" for i in ctx.api("GET", "/api/library")["resources"] if i["kind"] == "mcp"),
             "MCP 服务器准备好", 60)
        t = ctx.team("resources", members=("m1",), script={"T1": ["skill:e2e-long-1"]})
        run = t.run("看看拿到了什么")
        run.orchestrate(subtask("T1", t.member("m1")))
        run.wait_event("subtask.succeeded", subtask="T1")
        chat = ctx.chat(t.member("m1"), "你好")
        app = ctx.app
        # A panel set to open before its composer is there: the command was still being checked when the person left.
        early = "subtask:T1"
        app.until(lambda s: session(s, early), "任务的会话", f"open run:{run.id}", "page talk", "size 1280x860")
        app.do(f"janus-panel {early} skills", f"page {early}")
        at = panel_over_composer(ctx, c, early, "输入框出现前就已打开", rows=8)
        c(at["popover"]["bottom"] - at["popover"]["top"] > 400, f"输入框出现前就已打开：面板有足够的高度（{at['popover']}）")
        app.do(f"janus-panel {early} closed")
        places = (("对话页", chat, "talk", "member:lead", "skills"), ("任务页", run.id, "talk", "member:lead", "mcp"),
                  ("右侧面板", run.id, "subtask:T1", "subtask:T1", "skills"))
        for name, size in (("高窗口", "1280x860"), ("矮窗口", "980x640")):
            for place, id_, page, target, first in places:
                app.until(lambda s: session(s, target), f"{place}的会话", f"open {ctx.owner(id_)}:{id_}", f"page {page}", f"size {size}")
                for command in (first, "mcp" if first == "skills" else "skills"):
                    for time in ("第一次打开", "再次打开") if name == "高窗口" else ("再次打开",):
                        what = f"{name}，{place}，/janus:{command}，{time}"
                        app.do(f"janus-panel {target} {command}")
                        folded = panel_over_composer(ctx, c, target, what, rows=2)
                        if time == "第一次打开" or name == "矮窗口":
                            app.do(f"shot-frame resources-{size}-{page.replace(':', '-')}-{'chat' if id_ == chat else 'run'}-{command}")
                        if time == "再次打开" and command == "mcp":
                            app.do("click 8 个工具")
                            grown = panel_over_composer(ctx, c, target, what + "，展开工具", rows=2)
                            c(grown["popover"]["top"] < folded["popover"]["top"], f"{what}，展开工具：面板向上变高（顶 {folded['popover']['top']} → {grown['popover']['top']}）")
                            app.do(f"shot-frame resources-{size}-{page.replace(':', '-')}-{'chat' if id_ == chat else 'run'}-mcp-tools")
                        app.do(f"janus-panel {target} closed")
        # The other command's panel takes the place of the open one.
        app.do(f"open solo:{chat}", "page talk", "janus-panel member:lead mcp")
        panel_over_composer(ctx, c, "member:lead", "开着的 /janus:mcp", rows=3)
        app.do("janus-panel member:lead skills")
        panel_over_composer(ctx, c, "member:lead", "不关就换成 /janus:skills", rows=8)
        app.do("janus-panel member:lead closed", "size 1280x860", "janus-panel member:lead skills")
        for by in (200, -120):
            app.do(f"bottom-edge {by}")
            at = panel_over_composer(ctx, c, "member:lead", f"开着时把窗口底边{'上移' if by > 0 else '下移'} {abs(by)}", rows=8)
            c(at["composer"]["top"] - at["popover"]["bottom"] < 30, f"面板跟着输入框，仍紧挨着它（面板底 {at['popover']['bottom']}，输入框顶 {at['composer']['top']}）")
