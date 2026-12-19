"""Pi as an Agent (docs/decisions/20261202-pi_runtime.md): its kind in the editor, its runtime that
Janus fixes, why it can't lead, and a collaborator and a chat on it. The stand-in Pi runtime runs
the scripted agent the way pi-acp runs Pi (`as_pi` in backend/testdata/fake_acp.py)."""

import json

from lib import FIXED_RUNTIMES, subtask, wait
from scenarios import scenario

# The startup banner the stand-in sends after `session/new`, as pi-acp does.
BANNER = "pi v0.0.0-fake"


@scenario("pi")
def pi(ctx, c):
    """Pi：编辑器里的类型说明和自定义 API（接口格式、Base URL、API Key、默认模型）；运行组件的版本由 Janus 锁定，不能手动切换；不能担任负责人（保存为负责人被拒）；做协作者时启动就拿到看板和自定义 API，交回结果；对话的回复不带启动横幅"""
    meta = ctx.api("GET", "/api/meta")
    kind = next(k for k in meta["kinds"] if k["id"] == "pi")
    auths = {a["id"]: a for a in kind["auths"]}
    fields = [f["key"] for f in auths["apikey"]["fields"]]
    c("负责人" in kind.get("note", "") and list(auths) == ["import", "apikey"] and not auths["apikey"].get("env")
      and fields == ["api", "baseUrl", "apiKey", "model"],
      f"Pi 的类型写明不能担任负责人，认证是复制本机配置和自定义 API（{list(auths)}，{fields}）")

    # The runtime is the version Janus fixes; switching to another is refused.
    version = FIXED_RUNTIMES["pi"][1]
    runtime = next(a for a in ctx.api("GET", "/api/runtimes")["runtimes"] if a["id"] == "pi")
    c(runtime["fixed"] and runtime["current"] == version and runtime["latest"] == version and not runtime["updateAvailable"],
      f"Pi 的运行组件是 Janus 锁定的 {version}，没有可升级项（{runtime['current']}/{runtime['latest']}）")
    code, text = ctx.api_error("POST", "/api/runtimes/pi/use", {"version": version})
    c(code == 400 and "锁定" in text, f"手动切换 Pi 的运行组件版本被拒绝（{code} {text.strip()[:60]}）")

    t = ctx.team("pi", members=("m1",), member_kind="pi")
    agent, member = t.member_agent["id"], t.member("m1")

    # It may not lead: the editor says why, and saving one as a lead is refused.
    draft = ctx.api("POST", "/api/employees/draft?lang=zh", {"agent": agent, "session": {}})
    c(draft["canLead"] is False and "/goal" in draft["leadNote"], f"Pi 的数字员工不能担任负责人，并写明原因（{draft['leadNote']}）")
    code, text = ctx.api_error("POST", "/api/setup/employees", {"id": "pi-lead", "name": "Pi 负责人", "duty": "x", "agent": agent, "lead": True})
    c(code == 400 and "/goal" in text, f"把 Pi 的数字员工存为负责人被拒绝（{code} {text.strip()[:60]}）")

    # A collaborator on Pi: its board comes with the launch, and it hands its result in on it.
    run = t.run("Pi 协作者交一份结果")
    run.orchestrate(subtask("T1", member))
    run.wait_event("subtask.succeeded", subtask="T1")
    calls = t.fake.calls()
    launched = [json.loads(l[len("pi launch "):]) for l in calls.splitlines() if l.startswith("pi launch ")]
    c(launched and "janus" in launched[0], f"Pi 的看板服务器随进程启动交给它，会话请求里的会被 pi-acp 忽略（{launched}）")
    c("pi provider openai-completions http://127.0.0.1:9/v1 stand-in key" in calls,
      "Pi 的自定义 API（格式、地址、默认模型和 Key）随进程启动交给 Janus 的启动器")
    c("submit T1 taken" in calls, "Pi 协作者用看板的 submit 交回结果")
    c(BANNER not in json.dumps(run.events(), ensure_ascii=False), "pi-acp 的启动横幅不出现在任务记录里")
    run.finish("Pi 交的结果收到了")

    # A chat on Pi answers with its reply alone.
    chat = ctx.open_chat(member, opened=False)
    chat.act("message", member="lead", text="你好")
    said = wait(lambda: chat.has("member.message"), "Pi 对话的回复", 60)
    c(said[0]["text"].startswith("回复：你好") and BANNER not in json.dumps(said, ensure_ascii=False),
      f"Pi 对话的第一句就是回复，没有启动横幅（{said[0]['text'][:40]}）")

    if not ctx.app:
        return
    # The editor of a new Pi on a custom API: its fields, and no environment lines brought in.
    st = ctx.app.do("reload", "agent-edit new pi apikey", "shot pi-agent-editor")
    c(st["agentEditorEnv"] == "", "应用：新建 Pi 的自定义 API 不带环境变量模板")
    ctx.app.do("close-sheet")
    # The employee on Pi in its editor: the lead switch off, with the server's reason under it.
    # On timing out: whether the editor is up (sheets) and what it holds, ahead of the cut state.
    st = ctx.app.until(lambda s: (s.get("editingEmployee") or {}).get("canLead") is not None, "数字员工编辑器读到负责人判断",
                       f"employee {member}", show=lambda s: {k: s.get(k) for k in ("screen", "sheets", "editingEmployee")})
    shown = st["editingEmployee"]
    c(shown["canLead"] is False and shown["leadNote"] == draft["leadNote"],
      f"应用：Pi 的数字员工不能担任负责人，开关下的说明和服务端一致（{shown['leadNote']}）")
    ctx.app.do("shot pi-employee-editor", "close-sheet")
    # Its runtime line: the fixed version, with no versions to switch to.
    st = ctx.app.until(lambda s: any(a["id"] == "pi" for a in s.get("runtimes", [])), "设置页读到 Pi 的运行组件",
                       "reload", "open settings:agents")
    row = next(a for a in st["runtimes"] if a["id"] == "pi")
    c(row["current"] == version and row["menuShown"] is False, f"应用：Pi 的运行组件是 {version}，没有切换版本的菜单（{row['menu']}）")
    ctx.app.do("shot pi-runtimes", "close-sheet")

    # The collaborator's session and the chat as the app shows them: no banner in either.
    def conv(s):
        return ((s.get("run") or {}).get("conversations") or {}).get("subtask:T1") or {"rows": []}

    st = ctx.app.until(lambda s: any(r.get("type") == "result.submitted" for r in conv(s)["rows"]), "Pi 协作者的会话",
                       f"open {ctx.owner(run.id)}:{run.id}", "page workbench", "session-tab T1", "shot pi-collaborator")
    c(BANNER not in json.dumps(conv(st)["rows"], ensure_ascii=False), "应用：Pi 协作者的会话里有交回的结果，没有启动横幅")
    ctx.ui(c, chat.id, lambda r, s: "回复：你好" in json.dumps(r, ensure_ascii=False) and BANNER not in json.dumps(r, ensure_ascii=False),
           "Pi 对话显示回复，没有启动横幅", pages=("member:lead",))
