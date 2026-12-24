"""First-run setup: what a person does in Settings before the first goal."""

import atexit
import base64
import json
import os
import subprocess

from app import drawn
from lib import RUNTIME_PACKAGES, Fake, ROOT, STAND_IN_VERSION, Team, git_repo, subtask, wait
from scenarios import scenario

SECRET = "secret-e2e-value-7f3a"


@scenario("setup", first=True)
def setup(ctx, c):
    """首次配置：Agent 检查、默认数字员工、负责人规则、资源库和两个路由、项目和团队预设，再用默认的团队跑通一个目标"""
    meta = ctx.api("GET", "/api/meta")
    c(meta["home"] == ctx.home, f"服务使用临时 Janus home（{meta['home']}）")
    c(meta.get("version") and isinstance(meta.get("dataVersion"), int), f"meta 带版本 {meta.get('version')} 和数据版本 {meta.get('dataVersion')}")
    c({k["id"] for k in meta["kinds"]} == {"codex", "claude", "pi", "opencode", "antigravity", "grok"},
      "Agent 类型是 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok")
    code, _ = ctx.api_error("POST", "/api/setup/agents", {"kind": "custom", "name": "x", "command": "true"})
    c(code == 400, f"不能再添加自定义命令的 Agent（{code}）")
    runtimes = {a["id"]: a for a in ctx.api("GET", "/api/runtimes")["runtimes"]}
    c(all(runtimes[i]["current"] == STAND_IN_VERSION for i in RUNTIME_PACKAGES), "Codex 和 Claude Code 的运行组件是替身版本，不联网安装")

    setup_ = ctx.api("GET", "/api/setup")
    seeded = {r["id"] for r in setup_["employees"]}
    c({"zhang-yiming", "li-yanhong", "ma-huateng", "qiu-bojun", "lei-jun", "friend", "recruiter"} <= seeded
      and "generalist" not in seeded,
      "首次启动写入 7 个默认数字员工：产品研发组的负责人和 4 个专职角色，对话组的「老友」和「招聘顾问」；没有通用数字员工")
    default_groups = {r["group"] for r in setup_["employees"] if r.get("seed")}
    c(default_groups == {"产品研发", "对话"}, f"默认数字员工只在两个组里（{sorted(default_groups)}）")

    # Agents of every built-in kind, checked the way Settings → Digital Employees does.
    fake = Fake(ctx.path("setup", "fake"))
    env = f"FAKE_DIR={fake.dir}"
    claude_env = f"{env}\nexport ANTHROPIC_AUTH_TOKEN={SECRET}\nexport ANTHROPIC_BASE_URL=https://gateway.example.com\nexport ANTHROPIC_MODEL=deepseek-v4.1-flash"
    auths = next(k["auths"] for k in meta["kinds"] if k["id"] == "claude")
    custom = auths[-1]
    template = custom.get("template", "")
    c([a["id"] for a in auths] == ["import", "account", "oauth", "apikey"] and custom["label"] == "自定义 API" and custom.get("env")
      and not custom["fields"] and "export ANTHROPIC_AUTH_TOKEN=" in template and "export ANTHROPIC_BASE_URL=" in template,
      "Claude 的自定义 API 用环境变量设置，没有单独的 API Key 字段，并带模板")
    conns = [
        {"id": "setup-codex", "kind": "codex", "name": "Codex 替身", "auth": "apikey", "apiKey": SECRET, "envText": f"{env}\nGW_KEY={SECRET}-gw"},
        {"id": "setup-claude", "kind": "claude", "name": "Claude 替身", "auth": "apikey", "envText": claude_env},
    ]
    for body in conns:
        saved = ctx.api("POST", "/api/setup/agents", body)
        c(SECRET not in json.dumps(saved), f"保存 {body['name']} 的响应隐藏凭据")
        ctx.api("POST", f"/api/agents/{body['id']}/check")
    def checked():
        cs = {x["id"]: x for x in ctx.api("GET", "/api/setup")["agents"]}
        phases = {i["id"]: cs[i["id"]].get("phase") for i in conns}
        return cs if all(p in ("ok", "error") for p in phases.values()) else None
    cs = wait(checked, "两个 Agent 的配置检查结束", 90)
    for body in conns:
        x = cs[body["id"]]
        c(x.get("phase") == "ok", f"配置检查通过：{body['name']}（{x.get('phase')} {x.get('error') or ''}）")
        controls = [o["id"] for o in (x.get("options") or {}).get("controls", [])]
        c("mode" in controls, f"{body['name']} 的会话控制项读进来了：{controls}")
        draft = ctx.api("POST", "/api/employees/draft?lang=zh", {"agent": body["id"], "session": {}})
        shown = [o["id"] for o in draft["permissions"] + draft["others"]]
        c("collaboration_mode" in controls and "collaboration_mode" not in shown and "mode" in shown,
          f"{body['name']}：去掉 Plan 后只剩 Default 的 Collaboration mode 不出现在数字员工编辑器里：{shown}")
    c(SECRET not in json.dumps(ctx.api("GET", "/api/setup")), "设置接口不返回凭据的值")
    c("unknown ok" in fake.calls(), "配置检查发出了试运行消息")

    # A lead needs an agent.
    ctx.api("POST", "/api/setup/employees", {"id": "setup-unbound-lead", "name": "没绑定的负责人", "duty": "x", "agent": "", "lead": True})
    repo = git_repo(ctx.path("setup", "repo"))
    code, text = ctx.api_error("POST", "/api/setup/presets", {
        "id": "setup-bad", "name": "bad", "lead": {"employee": "setup-unbound-lead"}, "seats": [{"employee": "setup-unbound-lead"}, {"employee": "qiu-bojun"}]})
    c(code == 400, f"没有绑定 Agent 的数字员工不能担任负责人（{code} {text.strip()[:80]}）")
    code, text = ctx.api_error("POST", "/api/setup/projects", {"id": "setup-bad", "name": "bad", "path": repo + "/missing", "who": {"agent": "setup-codex"}})
    c(code == 400 and "目录不存在" in text, f"不存在的项目文件夹被拒绝（{code} {text.strip()[:80]}）")

    # The library: a Skill and an MCP server with a secret value, both for every digital employee.
    skill = ctx.api("POST", "/api/library/skills", {"name": "e2e-skill", "description": "端到端测试用",
                                                    "content": "---\nname: e2e-skill\ndescription: 端到端测试用\n---\n先读 README。\n"})
    mcp = ctx.api("POST", "/api/library/mcp", {"name": "e2e-mcp", "description": "", "transport": "stdio", "command": "/usr/bin/true",
                                               "vars": [{"name": "E2E_TOKEN", "value": SECRET}]})
    lib = ctx.api("GET", "/api/library")
    item = next(i for i in lib["resources"] if i["id"] == mcp["id"])
    c(item["vars"] == [{"name": "E2E_TOKEN", "set": True}] and SECRET not in json.dumps(lib), "资源库只说 MCP 的值已填写，不返回值")
    env_url = "/api/agents/setup-claude/env"
    c(ctx.api("GET", env_url)["env"]["ANTHROPIC_AUTH_TOKEN"] == SECRET, "Agent 编辑器从本机读到保存的令牌")
    codex = next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == "setup-codex")
    c(codex["env"]["GW_KEY"] is None and "GW_KEY" in codex["envText"].split("\n")
      and ctx.api("GET", "/api/agents/setup-codex/env")["env"]["GW_KEY"] == f"{SECRET}-gw",
      "Codex 环境变量里的密钥也一样：设置接口只有变量名，编辑器从本机读到值")
    values = f"/api/library/mcp/{mcp['id']}/draft"
    c(ctx.api("GET", values)["draft"]["vars"] == [{"name": "E2E_TOKEN", "value": SECRET}], "MCP 编辑器从本机读到保存的值")
    for headers, why in (({"Origin": "https://evil.example"}, "网页发来的请求"), ({"Host": "evil.example"}, "改绑到本机的域名"),
                         ({"Sec-Fetch-Site": "same-origin"}, "浏览器发来的请求")):
        code, text = ctx.api_error("GET", values, headers=headers)
        c(code == 401 and SECRET not in text, f"{why}读不到 MCP 的值（{code}）")
    c(ctx.api("GET", f"/api/library/resources/{skill['id']}")["content"].startswith("---"), "Skill 保存了 SKILL.md 全文")
    c("reach" not in skill and "reach" not in mcp, "资源没有「给谁用」：每项都给所有数字员工")
    # A command server: served by each run's MCP router, not handed to sessions.
    starts = os.path.join(ctx.path("setup"), "route-starts.log")
    routed = ctx.api("POST", "/api/library/mcp", {"name": "e2e-route", "description": "路由测试", "transport": "stdio",
                                                  "command": f"{ctx.python} {os.path.join(ROOT, 'backend', 'testdata', 'fake_mcp.py')}",
                                                  "vars": [{"name": "FAKE_MCP_LOG", "value": starts}]})
    for path, body in (("reach", {"reach": "picked"}), ("employees", {"employees": ["qiu-bojun"]})):
        code, _ = ctx.api_error("POST", f"/api/library/resources/{routed['id']}/{path}", body)
        c(code in (404, 405), f"不能再把资源收口或勾给个别数字员工（{path}：{code}）")
    # A Streamable HTTP server with a credential header: Janus reaches it, the agent never sees it.
    http_log = os.path.join(ctx.path("setup"), "http-mcp.log")
    http_server = subprocess.Popen([ctx.python, os.path.join(ROOT, "backend", "testdata", "fake_mcp_http.py"), http_log],
                                   stdout=subprocess.PIPE, text=True)
    atexit.register(http_server.kill)
    http_base = f"http://127.0.0.1:{http_server.stdout.readline().strip()}"
    remote = ctx.api("POST", "/api/library/mcp", {"name": "e2e-http", "description": "HTTP 路由测试", "transport": "http",
                                                  "url": f"{http_base}/mcp", "vars": [{"name": "Authorization", "value": "Bearer good"}]})
    def prepared(item_id):
        item = next(i for i in ctx.api("GET", "/api/library")["resources"] if i["id"] == item_id)
        return item.get("warm") if (item.get("warm") or {}).get("state") in ("ready", "failed") else None
    warm = wait(lambda: prepared(routed["id"]), "新添加的 MCP 服务器预先准备完", 60)
    c(warm.get("state") == "ready" and warm.get("tools", 0) > 0, f"添加后预先启动一次并数出工具：{warm}")
    warm = wait(lambda: prepared(remote["id"]), "新添加的 HTTP 服务器预先连接完", 60)
    c(warm.get("state") == "ready" and warm.get("tools") == 2, f"HTTP 服务器添加后预先连接一次并数出工具：{warm}")
    item = next(i for i in ctx.api("GET", "/api/library")["resources"] if i["id"] == remote["id"])
    c(item["warmStatus"]["text"] == "已准备好 · 2 个工具" and item["toolsTitle"] == "2 个工具" and len(item["tools"]) == 2,
      f"服务端写好准备状态和工具列表：{item['warmStatus']} {item['tools']}")
    c("Bearer good" not in json.dumps(item), "资源库返回的服务器不带 Header 的值")

    # The default digital employees, bound to the agents: the lead on Codex, the engineer and the qa on Claude Code.
    employees = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    ctx.api("POST", "/api/setup/employees", dict(employees["zhang-yiming"], agent="setup-codex", lead=True))
    ctx.api("POST", "/api/setup/employees", dict(employees["qiu-bojun"], agent="setup-claude"))
    ctx.api("POST", "/api/setup/employees", dict(employees["lei-jun"], agent="setup-claude"))
    employees = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    c(not any("resources" in r for r in employees.values()), "数字员工不再选资源")
    # The Agent card's words are the server's: nothing under a checked one, and deleting one names
    # the digital employees it would leave without an Agent.
    cards = {x["id"]: x for x in ctx.api("GET", "/api/setup?lang=zh")["agents"]}
    claude_note = cards["setup-claude"].get("deleteNote") or ""
    c(all(cards[i]["phaseNote"] is None and cards[i]["permissionsHint"] is None
          and cards[i]["checkHint"] == {"text": "重新检查", "tone": "gray", "check": True} for i in ("setup-codex", "setup-claude"))
      and claude_note.startswith("这些数字员工正在使用它，删除后会变成未绑定")
      and all(employees[i]["name"] in claude_note for i in ("qiu-bojun", "lei-jun"))
      and employees["zhang-yiming"]["name"] in (cards["setup-codex"].get("deleteNote") or ""),
      f"服务端写好 Agent 卡片和编辑器里检查的说明、删除的后果：{claude_note}"
      f"（{[(cards[i]['phaseNote'], cards[i]['permissionsHint'], cards[i]['checkHint']) for i in ('setup-codex', 'setup-claude')]}）")
    # Who the preset editor lets be taken in: those bound to an Agent; the others say why.
    listed = {r["id"]: r for r in ctx.api("GET", "/api/setup?lang=zh")["employees"]}
    unbound = listed["setup-unbound-lead"]
    c(listed["qiu-bojun"]["memberChoice"] is True and unbound["memberChoice"] is False and unbound["unavailable"] == "还没有绑定 Agent",
      f"服务端说哪些数字员工能加进团队：绑定了 Agent 的能，没绑的不能并写明原因（{unbound['unavailable']}）")
    # Its consolidations do not read the commits: the first one would start at once (memory-commits covers that).
    preset = ctx.api("POST", "/api/setup/presets", {"id": "setup", "name": "默认团队", "lead": {"employee": "zhang-yiming"},
                                                    "seats": [{"employee": "zhang-yiming"}, {"employee": "qiu-bojun"}, {"employee": "lei-jun"}]})
    project = ctx.api("POST", "/api/setup/projects", {"id": "setup", "name": "默认项目", "path": repo, "who": {"preset": preset["id"]},
                                                      "sharedContext": "共享资料：用 Python 3。", "readCommits": False})
    c(project["path"] == repo, "项目保存规范化的绝对路径")
    code, text = ctx.api_error("POST", "/api/setup/projects", {"name": "又一个", "path": repo + "/.", "who": {"agent": "setup-codex"}})
    c(code == 400 and "已经是项目「默认项目」了" in text, f"一个文件夹只有一个项目，再选它被拒绝（{code} {text.strip()[:80]}）")
    insp = ctx.api("GET", f"/api/projects/inspect?path={repo}&lang=zh")
    c(insp.get("git") is True and insp.get("text", "").startswith("✓ Git 仓库 · 当前分支 "), f"检查目录识别出 Git 仓库，并写好一行说明：{insp}")
    gone = ctx.api("GET", "/api/projects/inspect?path=/no/such/dir&lang=en")
    c(gone.get("exists") is False and gone.get("text") == "Directory does not exist", f"不存在的目录按语言说明：{gone}")
    code, _ = ctx.api_error("DELETE", "/api/setup/employees/qiu-bojun")
    c(code == 400, "团队预设里的数字员工不能删除")
    # A preset the project and a Loop use goes; they keep its people, and the goal below starts with them.
    squad = ctx.api("POST", "/api/setup/presets", {"name": "研发小队", "lead": preset["lead"], "seats": preset["seats"]})
    ctx.api("POST", "/api/setup/projects", {"id": "setup", "who": {"preset": squad["id"]}})
    watch = ctx.api("POST", "/api/projects/setup/loops", {"name": "看 CI", "by": {"agent": "setup-codex"}, "prompt": "看看 CI",
                                                          "schedule": None, "to": {"preset": squad["id"]}})
    note = next(p for p in ctx.api("GET", "/api/setup?lang=zh")["presets"] if p["id"] == squad["id"])["deleteNote"]
    c("「默认项目」" in note and "「看 CI」" in note and "还是交给这几个人" in note, f"删除预设的确认写明谁在用它、删了以后交给谁：{note}")
    ctx.api("DELETE", f"/api/setup/presets/{squad['id']}")
    after = ctx.api("GET", "/api/setup?lang=zh")
    kept = next(p for p in after["projects"] if p["id"] == "setup")
    people = {"team": {"lead": preset["lead"], "seats": preset["seats"]}}
    c(all(p["id"] != squad["id"] for p in after["presets"]) and kept["who"] == people and kept["whoName"] == "临时队伍" and not kept["problems"],
      f"正在用的预设能删，项目改成直接记下这几个人（{kept['whoName']}：{kept['who']}）")
    watching = next(x for x in ctx.api("GET", "/api/loops?project=setup")["loops"] if x["id"] == watch["id"])
    c(watching["to"] == people, f"值班把发现交给同样的几个人（{watching['to']}）")
    ctx.api("DELETE", f"/api/loops/{watch['id']}")

    team = Team(ctx, "setup", fake, repo, project, preset, {"qiu-bojun": "qiu-bojun", "lei-jun": "lei-jun"}, cs["setup-codex"], cs["setup-claude"])
    fake.script({"T1": ["write:hello.py"], "T2": ["ok"]})
    run = team.run("写一个 hello.py", who=kept["who"])
    fake.wait_call("goal 写一个 hello.py")
    c(True, "负责人（Codex 替身）收到 /goal")
    run.orchestrate(subtask("T1", "qiu-bojun", owns=["hello.py"]), subtask("T2", "lei-jun", deps=["T1"]))
    board = run.read_board(lambda b: "[完成] T2" in b)
    c("[完成] T1" in board and "[完成] T2" in board, "研发完成，质量工程师（Claude 替身）接着做完")
    sessions = [line for line in fake.calls().splitlines() if line.startswith("mcp ") and f"/mcp/run/{run.id}/" in line and '/T1"' in line]
    servers = json.loads(sessions[-1][len("mcp "):]) if sessions else []
    c(sorted(x["name"] for x in servers) == ["janus", "janus-tools"], f"T1 的 session/new 只有看板和 janus-tools：{[x['name'] for x in servers]}")
    c(SECRET not in sessions[-1] and "Bearer good" not in sessions[-1] and http_base not in sessions[-1], "MCP 的地址和值都不进 session/new")
    router = next((x for x in servers if x["name"] == "janus-tools"), None)
    path = "/" + router["url"].split("/", 3)[3]
    def rpc(method, params, at=path):
        return ctx.api("POST", at, {"jsonrpc": "2.0", "id": 1, "method": method, "params": params})["result"]
    say = rpc("initialize", {"protocolVersion": "2025-06-18"}).get("instructions") or ""
    c("e2e-route（路由测试）" in say and "e2e-http（HTTP 路由测试）" in say and "find_tools" in say and "run_code" in say,
      f"MCP 路由的 instructions 列出每个服务器和它做什么、怎样找工具：{say[:200]}")
    tools = rpc("tools/list", {})["tools"]
    c([t["name"] for t in tools] == ["find_tools", "call_tool", "run_code"], f"会话只拿到路由自己的三个工具：{[t['name'] for t in tools]}")
    every = rpc("tools/call", {"name": "find_tools", "arguments": {}})["content"][0]["text"]
    names = [line[2:].split(":")[0] for line in every.splitlines() if line.startswith("- ")]
    c("e2e-route__cwd" in names and "e2e-http__whoami" in names and "e2e-route__hang" in names,
      f"find_tools 找得到命令和 HTTP 服务器的工具，分页的读完所有页：{names}")
    c("e2e-route__task_only" not in names, "只能以 task 方式调用的工具找不到")
    echo = rpc("tools/call", {"name": "find_tools", "arguments": {"query": "echo"}})["content"][0]["text"]
    c('"name": "e2e-route__echo"' in echo and "原样返回 text" in echo, f"find_tools 按要做的事给出工具的说明和参数：{echo[:120]}")
    started = lambda: open(starts).read().count("start")  # noqa: E731
    c(started() == 1, f"会话打开、介绍和查找工具都没有启动服务器，只有添加时预先准备的那一次（{started()} 次）")
    got = rpc("tools/call", {"name": "call_tool", "arguments": {"name": "e2e-route__cwd", "arguments": {}}})
    rpc("tools/call", {"name": "call_tool", "arguments": {"name": "e2e-route__echo", "arguments": {"text": "again"}}})
    c(started() == 2, f"第一次调用才启动，之后的调用用同一个进程（{started()} 次）")
    ran = rpc("tools/call", {"name": "run_code", "arguments": {"code": 'const a = await tools.e2e_route__echo({text: "x"}); return a + "!"'}})
    c(ran["content"][0]["text"] == "x!" and not ran.get("isError"), f"run_code 在一段脚本里调用路由的工具：{ran}")
    c(got["content"][0]["text"] == run.workdir(), "路由背后的服务器在 Run 的工作目录（worktree）里启动")
    seen = json.loads(rpc("tools/call", {"name": "call_tool", "arguments": {"name": "e2e-http__whoami"}})["content"][0]["text"])
    c(seen.get("authorization") == "Bearer good", f"Janus 带着保存的 header 调用 HTTP 服务器：{seen}")
    lead_path = path.rsplit("/", 2)[0] + "/lead/tools"
    code = ctx.api_error("POST", lead_path, {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})[0]
    c(code == 403, f"协作者的令牌不能冒充负责人使用路由（{code}）")
    calls_ = run.has("mcp.routed")
    c(calls_ and calls_[0]["data"]["tool"] == "e2e-route__cwd" and "arguments" not in calls_[0]["data"], "每次路由调用记一条 mcp.routed，不记参数")
    unknown = ctx.api("POST", path, {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "e2e-route__nope", "arguments": {}}})
    c((unknown.get("error") or {}).get("code") == -32602, f"未知工具按 MCP 返回 -32602：{unknown}")
    near = rpc("tools/call", {"name": "call_tool", "arguments": {"name": "e2e-route__ecko"}})
    c(near.get("isError") and "e2e-route__echo" in near["content"][0]["text"], f"call_tool 给错名字时列出相近的工具：{near}")
    detail = json.dumps(run.detail(), ensure_ascii=False)
    c(SECRET not in detail and SECRET not in ctx.api("GET", f"{ctx.at(run.id)}/export", raw=True)[1].decode(), "Run 记录和导出中没有 MCP 的值")
    c("共享资料：用 Python 3。" in detail, "项目的共享资料进入负责人说明")
    run.finish("hello.py 写好了")
    c(run.status() == "delivered", "负责人结束后 Run 交付")
    ctx.api("POST", "/api/setup/projects", {"id": "setup", "who": {"preset": preset["id"]}})


# The app's side of the first setup, in three parts that run side by side with everything else:
# they only picture what setup made and check it against the server.


@scenario("setup-settings", needs="setup", budget=40)
def setup_settings(ctx, c):
    """首次配置在应用里：设置的各页和自动更新的开关"""
    if not ctx.app:
        c(True, "（--no-app：跳过）")
        return
    st = ctx.app.until(lambda s: {x["id"]: x["phase"] for x in s["agents"]}.get("setup-codex") == "ok"
                       and "setup" in [p["id"] for p in s["projects"]], "应用读到 Agent、数字员工和项目", "reload", "open project:setup")
    pill = {x["id"]: x["pill"] for x in st["agents"]}.get("setup-codex")
    served = {x["id"]: x["pill"] for x in ctx.api("GET", "/api/setup")["agents"]}.get("setup-codex")
    c(pill == served == {"text": "可用", "tone": "green"}, f"应用：设置里的 Agent 状态与服务一致（检查通过，{pill}）")
    c({"zhang-yiming", "qiu-bojun"} <= {r["id"] for r in st["employees"]}, "应用：读到默认数字员工")
    # The tabs no other check pictures: 资源库, 关于 › 更新 (below), 管家 (steward)
    # and 反馈 (feedback) are pictured where their content is checked.
    for tab in ("general", "permissions", "agents", "employees", "usage", "about"):
        shot = "settings-" + tab.replace(":", "-")
        ctx.app.do(f"open settings:{tab}", f"shot {shot}")
        c(_drawn(ctx, shot), f"应用：设置 › {tab} 画出来了")
    # The way out: 返回 at the top of the settings' side, pictured with the window's own buttons in
    # both appearances, and a click on it shows the page they were opened from.
    for appearance in ("light", "dark"):
        shot = f"settings-close-{appearance}"
        st = ctx.app.do(f"appearance {appearance}", "open settings:general", f"shot-frame {shot}")
        c("返回" in st["clickable"] and _drawn(ctx, shot), f"应用：设置侧栏顶上有「返回」（{appearance}），画出来了")
    st = ctx.app.do("appearance system", "click 返回")
    c(st["settings"] is False, "应用：点「返回」离开设置，回到原来的页面")
    # The servers setup added, a server a line, in the server's order (other scenarios add theirs meanwhile).
    st = ctx.app.do("size 1280x1600", "open settings:library:mcp", "shot settings-library-mcp-servers")
    ours = ("e2e-mcp", "e2e-route", "e2e-http")
    listed = [i["name"] for i in ctx.api("GET", "/api/library")["resources"] if i["kind"] == "mcp" and i["name"] in ours]
    shown = [x["name"] for x in st["mcp"]["servers"] if x["name"] in ours]
    c(sorted(listed) == sorted(ours) and shown == listed and _drawn(ctx, "settings-library-mcp-servers"),
      f"应用：资源库 MCP 标签按服务端的顺序一行一个列出服务器，画出来了（{shown}）")
    shown = next((x for x in st["mcp"]["servers"] if x["name"] == "e2e-http"), None)
    c(shown and shown["warm"] == "已准备好 · 2 个工具" and shown["toolsTitle"] == "2 个工具" and len(shown["tools"]) == 2,
      f"应用：展开的服务器写出准备状态并列出工具：{shown}")
    # Code mode has no switch: nothing in the library says whether it is on, and the old route is gone.
    code, _ = ctx.api_error("PUT", "/api/library/code-mode", {"enabled": False})
    c("codeMode" not in ctx.api("GET", "/api/library") and code == 404, f"代码模式没有开关：资源库不再返回它，关掉它的接口也没有了（{code}）")
    # The Skill tab's switch for updating GitHub sources on their own: off by default, kept by the server.
    auto = lambda: ctx.api("GET", "/api/library")["autoUpdate"]  # noqa: E731
    st = ctx.app.do("open settings:library:skill")
    c(st["skills"]["autoUpdate"] is False and auto() is False, f"应用：GitHub 来源默认不自动更新，和服务端一致（{st['skills']['autoUpdate']}）")
    st = ctx.app.do("sources-auto-update on", "open settings:library:skill", "shot settings-library-sources-auto-update-on")
    c(st["skills"]["autoUpdate"] is True and auto() is True and _drawn(ctx, "settings-library-sources-auto-update-on"),
      "应用：打开来源的自动更新后服务端记下，页面画出来了")
    st = ctx.app.do("sources-auto-update off")
    c(st["skills"]["autoUpdate"] is False and auto() is False, "应用：再关掉来源的自动更新")
    # Settings › 关于 › 更新: automatic updates are on until turned off, and the switch keeps it.
    state = ctx.app.do("open settings:updates")
    c(state["autoUpdate"] is True, f"应用：自动更新默认开着（{state['autoUpdate']}）")
    # A tested app never replaces itself with the latest release, the switch on or not.
    c(state["update"]["enabled"] is False, "应用：测试中的应用不检查、不下载更新，也不替换自己")
    state = ctx.app.do("auto-update off", "open settings:updates", "shot settings-auto-update-off")
    c(state["autoUpdate"] is False and _drawn(ctx, "settings-auto-update-off"), "应用：关掉自动更新后状态跟着变，更新一节画出来了")
    state = ctx.app.do("auto-update on")
    c(state["autoUpdate"] is True, "应用：再打开自动更新")
    # The update channel: stable by default, RC by choice.
    c(state["updateChannel"] == "stable", f"应用：默认跟随稳定版（{state['updateChannel']}）")
    state = ctx.app.do("update-channel rc", "open settings:updates", "shot settings-update-channel-rc")
    c(state["updateChannel"] == "rc" and _drawn(ctx, "settings-update-channel-rc"), "应用：改跟随测试版（RC），更新一节画出来了")
    state = ctx.app.do("update-channel stable")
    c(state["updateChannel"] == "stable", "应用：再改回稳定版")


@scenario("setup-editors", needs="setup")
def setup_editors(ctx, c):
    """首次配置在应用里：Agent 和 MCP 的编辑器、数字员工的头像、数字员工、团队预设和共享资料的表单"""
    if not ctx.app:
        c(True, "（--no-app：跳过）")
        return
    meta = ctx.api("GET", "/api/meta")
    template = next(k["auths"] for k in meta["kinds"] if k["id"] == "claude")[-1].get("template", "")
    cs = {x["id"]: x for x in ctx.api("GET", "/api/setup")["agents"]}
    # Adding an Agent offers every kind; Pi's own editor is in the `pi` scenario.
    state = ctx.app.do("agent-edit new claude apikey template", "shot agent-editor")
    c(_drawn(ctx, "agent-editor") and state["agentEditorEnv"] == template,
      "应用：新建 Claude 的自定义 API 时，「填入模板」带入的环境变量就是服务给的模板")
    ctx.app.do("close-sheet")
    state = ctx.app.do("agent-edit setup-claude")
    lines = state["claudeEnvironments"]["setup-claude"].splitlines()
    expected = cs["setup-claude"]["env"]
    c(set(lines) == {k if v is None else f"{k}={v}" for k, v in expected.items()}
      and "ANTHROPIC_AUTH_TOKEN" in lines and SECRET not in "\n".join(lines), "应用：设置列表里的 Agent 只有私有变量的名字")
    shown = ctx.app.until(lambda s: SECRET in (s.get("agentEditorEnv") or ""), "编辑器读到保存的值", "shot claude-env-edit")
    c(f"ANTHROPIC_AUTH_TOKEN={SECRET}" in shown["agentEditorEnv"].splitlines()
      and "ANTHROPIC_MODEL=deepseek-v4.1-flash" in shown["agentEditorEnv"].splitlines(),
      "应用：编辑 Agent 时环境变量全部显示值，令牌也在（本机优先）")
    ctx.app.do("close-sheet")
    # The MCP editor: a saved server as the form and as JSON, and a new one.
    for cmd, shot in (("mcp-edit e2e-mcp", "mcp-editor"), ("mcp-edit e2e-mcp json", "mcp-editor-json"), ("mcp-edit new", "mcp-editor-new"), ("mcp-edit recommended:github", "mcp-editor-recommended")):
        ctx.app.do(cmd, f"shot {shot}", "close-sheet")
        c(_drawn(ctx, shot), f"应用：MCP 编辑器 {cmd} 画出来了")
    # Digital employees' pictures: the default ones come with theirs; one of your own, cropped
    # and scaled by the service, replaces it. Whoever is made without one is given a default face,
    # and can have another.
    defaults = {"zhang-yiming", "li-yanhong", "ma-huateng", "qiu-bojun", "lei-jun", "friend", "recruiter"}
    st = ctx.app.until(lambda s: defaults <= set(s.get("avatars") or {}), "应用读到默认数字员工的头像", "reload")
    c(all(st["avatars"][r] == 256 for r in defaults), f"应用：7 位默认数字员工都带着 256 像素的头像（{st['avatars']}）")
    code, _ = ctx.api_error("PUT", "/api/employees/qiu-bojun/avatar", {"data": base64.b64encode(b"GIF89a not a png").decode()})
    c(code == 400, f"不是 PNG 的头像被拒绝（{code}）")
    before = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}["qiu-bojun"]["avatar"]
    ctx.app.do(f"avatar qiu-bojun {os.path.join(ROOT, 'backend', 'crates', 'janus-assets', 'employees', 'friend.png')}")
    after = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}["qiu-bojun"]["avatar"]
    status, png, _ = ctx.api("GET", "/api/employees/qiu-bojun/avatar", raw=True)
    side = int.from_bytes(png[16:20], "big") if png.startswith(b"\x89PNG") else 0
    c(after and after != before and status == 200 and side == 256, f"应用：换上自己的图后，数字员工的头像是裁好的 256 像素 PNG（{side}）")
    ctx.app.do("close-sheet", "employee qiu-bojun", "shot employee-editor", "close-sheet")
    # The shared context has a sheet of its own, apart from the project settings.
    st = ctx.app.do("shared-context setup", "shot shared-context-editor")
    served = ctx.api("GET", "/api/setup")["limits"]
    c(st["setupLimits"] == served == {"clones": 8, "sharedContext": 8000},
      f"应用：分身数和共享资料长度的上限是服务端给的（{st['setupLimits']}）")
    c(st["sheet"] == "shared-context:setup" and st["sharedContext"] == "共享资料：用 Python 3。" and _drawn(ctx, "shared-context-editor"),
      "应用：共享资料在单独的表单里编辑，不打开项目设置（shared-context-editor.png）")
    ctx.app.do("close-sheet")
    c(_drawn(ctx, "employee-editor"), "应用：数字员工编辑器画出来了")
    faces = ctx.api("GET", "/api/faces")["faces"]
    made = ctx.api("POST", "/api/setup/employees", {"id": "e2e-faced", "name": "新来的"})
    st = ctx.app.until(lambda s: "e2e-faced" in (s.get("avatars") or {}), "应用读到新数字员工的头像", "reload")
    c(len(faces) == 28 and made["avatar"] in faces and st["avatars"]["e2e-faced"] == 256, f"新建的数字员工分到一张默认头像（{len(faces)} 张里的 {made['avatar']}）")
    other = next(f for f in faces if f != made["avatar"])
    _, png, _ = ctx.api("GET", f"/api/faces/{other}", raw=True)
    changed = ctx.api("PUT", "/api/employees/e2e-faced/avatar", {"data": base64.b64encode(png).decode()})
    c(changed["avatar"] == other, "可以换成另一张默认头像，原样保存")
    ctx.api("DELETE", "/api/setup/employees/e2e-faced")
    # A project's settings, and a team preset's sheet from Settings › 数字员工和团队.
    st = ctx.app.do("project setup", "shot project-editor")
    c(st["sheet"] == "project:setup" and _drawn(ctx, "project-editor"), "应用：项目的设置画出来了（project-editor.png）")
    ctx.app.do("close-sheet")
    preset = next(p for p in ctx.api("GET", "/api/setup")["presets"] if p["id"] == "setup")
    st = ctx.app.do("open settings:presets", f"preset {preset['id']}", "shot preset-editor")
    shown = next(p for p in st["presets"] if p["id"] == preset["id"])
    c(st["sheet"] == f"preset:{preset['id']}" and (shown["name"], shown["crew"]) == (preset["name"], {"lead": preset["lead"], "seats": preset["seats"]}) and _drawn(ctx, "preset-editor"),
      f"应用：团队预设「{shown['name']}」的表单画出来了，负责人和席位与服务端一致（preset-editor.png）")
    ctx.app.do("close-sheet")


@scenario("setup-run", needs="setup")
def setup_run(ctx, c):
    """首次配置在应用里：setup 跑通的那个目标的各页、侧栏和项目页列出它的记录，开始页默认交给项目的队伍"""
    if not ctx.app:
        c(True, "（--no-app：跳过）")
        return
    run_id = next(r["id"] for r in ctx.api("GET", "/api/records?project=setup")["records"] if r["goal"] == "写一个 hello.py")
    listed = ctx.api("GET", "/api/records?project=setup")["records"]
    c(listed and all(r["snapshot"]["project"]["id"] == "setup" for r in listed), "按项目读取它的记录")
    # The sidebar lists everything of the project when asked to, newest first, as its page does.
    want = [r["id"] for r in listed]
    # The app started before setup made the project: it reads the settings again first.
    ctx.app.until(lambda s: [r["id"] for r in s["sidebar"]["whole"].get("setup", [])] == want,
                  "侧栏列出它的全部记录，从新到旧", "reload", "open project:setup", "sidebar all setup")
    ctx.app.do("open project:setup", "shot project-page")
    c(_drawn(ctx, "project-page"), f"应用：侧栏列出项目的全部记录，从新到旧（{want}），项目页画出来了（project-page.png）")
    # From the page's line to the start page: the project picked, whoever it goes to by default, what it is given.
    served = next(p for p in ctx.api("GET", "/api/setup?lang=zh")["projects"] if p["id"] == "setup")
    st = ctx.app.until(lambda s: s["start"]["project"] == "setup" and s["start"]["whoName"], "开始页选好项目", "open start:setup", "shot start-setup")
    shown = next(p for p in st["projects"] if p["id"] == "setup")
    c(st["start"]["whoName"] == served["whoName"] == shown["whoName"] and shown["sharedContext"] == served["sharedContext"] and _drawn(ctx, "start-setup"),
      f"应用：开始页默认交给项目的队伍，共享资料和服务端一致（{st['start']['whoName']}，start-setup.png）")
    ctx.ui(c, run_id, lambda r, s: r["status"] == "delivered" and {t["id"]: t["status"] for t in r["subtasks"]} == {"T1": "succeeded", "T2": "succeeded", "C1": "succeeded"},
           "Run 已交付，T1、T2 和交付前的挑错 C1 已完成", pages=("talk", "audit", "subtask:T1", "subtask:C1", "member:lead"))


def _drawn(ctx, name):
    return drawn(ctx.app.picture(name))
