"""Settings: the Agents (signing in, their runtimes, the editor), what of the person's folder they see, the app's preferences, the
usage and 反馈. Every sign-in is the stand-in's (`backend/testdata/fake_login.py`) and every install comes from a stand-in registry:
no browser opens, and no maker's program or service is reached."""

import os
from urllib.parse import parse_qs, urlsplit

from app import drawn
from lib import Fake, Registry, RUNTIME_PACKAGES, STAND_IN_VERSION, wait
from scenarios import fits, leave, runs, scenario

NEW = "9.10.0"


def texts(state):
    return "\n".join(state["texts"])


def one(rows, id_):
    return next((r for r in rows if r["id"] == id_), {})


def agent(ctx, id_, kind, auth, **more):
    """An Agent on the scripted agent, whose folder the answer is."""
    fake = Fake(ctx.path(f"fake-{id_}"))
    ctx.api("POST", "/api/setup/agents", {"id": id_, "kind": kind, "name": id_, "auth": auth, "envText": f"FAKE_DIR={fake.dir}", **more})
    return fake


def served(ctx, id_):
    return one(ctx.api("GET", "/api/setup?lang=zh")["agents"], id_)


def pictures(ctx, c, app, name, what):
    app.do("appearance light", f"shot {name}-light", "appearance dark", f"shot {name}-dark", "appearance light")
    c(drawn(app.picture(f"{name}-light")) and drawn(app.picture(f"{name}-dark")), f"{what}（{name}-light.png、{name}-dark.png）")


@scenario("agent-login", beside=True)
def agent_login(ctx, c):
    """登录账号：没登录时写明，点登录后写明在浏览器里完成、最多等多久，浏览器没打开时能再打开官方页；取消、失败各有说法，都能再试；登录好后自动检查通过，同类的另一个不受影响"""
    ctx.serve()
    fake = agent(ctx, "claude-one", "claude", "account")
    fake.touch("login", "hold")
    agent(ctx, "claude-two", "claude", "account")
    app = ctx.open()
    app.ready()
    app.do("open settings:agents")

    def says(what, **said):
        """The service says `said` of the Agent, and the page writes the same."""
        a = wait(lambda: (lambda a: a if all(a.get(k) == v for k, v in said.items()) else None)(served(ctx, "claude-one")), f"{what}（{said}）", 60)
        words = [w for w in (a["pill"]["text"], a.get("phaseNote"), a.get("loginNote")) if w]
        st = app.until(lambda s: all(w in texts(s) for w in words) and one(s["logins"], "claude-one")["pill"] == a["pill"]["text"], f"页面：{what}", show=lambda s: s["texts"])
        c(True, f"{what}（{'；'.join(words)}）")
        return st

    says("还没登录", phase="logged_out", phaseNote="还没有登录 Claude 账号。")
    pictures(ctx, c, app, "agent-login-out", "没登录的 Agent 展开着，写明要登录")
    app.do("click 登录")
    st = says("登录中，写明在哪里完成、等多久", phase="logging_in", phaseNote="在浏览器里登录 Claude 账号，完成后自动检查。最多等 10 分钟。")
    child = os.path.join(fake.dir, "login-child")
    wait(lambda: os.path.exists(child), "登录程序启动了", 30)
    with open(child, encoding="utf-8") as f:
        pid = int(f.read())
    page = one(st["logins"], "claude-one")["page"]
    c(page is None or page.startswith("https://"), f"只给官方登录页的链接（{page}）")
    app.do("shot agent-login-waiting")
    c(drawn(app.picture("agent-login-waiting")), "登录中（agent-login-waiting.png）")
    app.do("click 取消登录")
    says("取消后说已取消", phase="logged_out", phaseNote="已取消登录 Claude 账号，需要时再登录。")
    wait(lambda: not runs(pid), "取消后登录程序连同它启动的一起停下", 15)
    c(True, "取消后登录程序连同它启动的一起停下")

    fake.touch("login", "fail")
    app.do("click 登录")
    says("失败时写明原因、可以再试", phase="logged_out", phaseNote="没能登录 Claude 账号：登录程序以退出码 1 结束。可以再试一次。")
    pictures(ctx, c, app, "agent-login-failed", "登录失败")

    fake.touch("login", "ok")
    app.do("click 登录")
    says("登录后自动检查通过", phase="ok")
    c(served(ctx, "claude-one")["loginLine"]["text"] == "已登录 Claude 账号。" and served(ctx, "claude-two")["phase"] == "logged_out", "写着已登录，同类的另一个仍没有登录")
    st = app.do("open settings:general", "open settings:agents")
    c("登录" in st["clickable"] and "claude-one" in st["clickable"], "能用的收起，还要登录的展开着")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")


@scenario("agent-editor")
def agent_editor(ctx, c):
    """添加和编辑 Agent：从 Agent 页选一种，填密钥保存后自动检查；服务端不收时写明原因，表单留着；密钥不回显；键盘留在表单里，Esc 关闭后回到原来的按钮；改过没存先问；删除先问"""
    ctx.serve()
    app = ctx.open()
    app.ready()
    st = app.do("open settings:agents")
    c("还没有接入 Agent。从下面挑一个，把你在这台电脑上用的配置和凭据带过来。" in texts(st) and {"添加 Claude", "添加 Codex"} <= set(st["clickable"]), "一个都没有时，写明从哪里开始")
    why = one(ctx.api("GET", "/api/meta?lang=zh")["kinds"], "grok")["unavailable"]
    c(why.startswith("Grok 在 Windows 上装不了") and why in texts(st) and "添加 Grok" not in st["clickable"], "Windows 上装不了的 Grok 不给选，写明为什么")
    pictures(ctx, c, app, "agents-none", "还没有 Agent")

    # By the keyboard, as someone without a mouse goes.
    for _ in range(40):
        if app.do("key tab")["focused"] == "添加 Codex":
            break
    st = app.do("key enter")
    c(st["sheet"] == "agent new" and "添加 Agent" in texts(st), "打开了添加 Agent")
    c(st["clickable"] and "通用" not in st["clickable"], "表单开着时，下面的页面点不到")
    first = st["focused"]
    seen = [first]
    for _ in range(25):
        seen.append(app.do("key tab")["focused"])
    c(first and "添加 Codex" not in seen and "通用" not in seen and "取消" in seen, f"打开时键盘在表单里，按 Tab 也不出去（{list(dict.fromkeys(seen))}）")
    st = app.do("key escape")
    c(st["sheet"] is None and st["focused"] == "添加 Codex", f"Esc 关闭，键盘回到原来的按钮（{st['focused']}）")

    app.do("agent-edit new codex apikey", "fill 名称 我的 Codex")
    st = app.until(lambda s: s["sheet"], "表单打开")
    pictures(ctx, c, app, "agent-new", "添加 Codex")
    st = app.do("answer no", "key escape")
    c(st["asked"] and st["sheet"] == "agent new", f"改过没存，先问再关（{st['asked']}）")
    app.do("click 创建")
    st = app.until(lambda s: s["problems"], "没填密钥时服务端不收")
    c(st["sheet"] == "agent new" and st["problems"][0]["title"] in texts(st) and not ctx.api("GET", "/api/setup")["agents"], f"没填密钥，表单里写明原因，没有存（{st['problems'][0]['title']}）")
    app.do("shot agent-refused")
    c(drawn(app.picture("agent-refused")), "没存上（agent-refused.png）")

    fake = Fake(ctx.path("fake-new"))
    app.do("fill API Key sk-e2e-not-a-key", "click 高级设置", f"fill 环境变量 FAKE_DIR={fake.dir}", "click 创建")
    st = app.until(lambda s: s["sheet"] is None and [a["phase"] for a in s["agents"]] == ["ok"], "存好后自动检查通过", timeout=90, show=lambda s: (s["agents"], s["problems"]))
    made = ctx.api("GET", "/api/setup")["agents"][0]
    c(made["name"] == "我的 Codex" and made["kind"] == "codex" and "我的 Codex" in texts(st), f"存好了，自动检查通过（{made['id']}）")
    c("sk-e2e-not-a-key" not in str(ctx.api("GET", "/api/setup")), "服务端不把密钥写在设置里")

    st = app.do(f"agent-edit {made['id']}")
    c("sk-e2e-not-a-key" not in texts(st) and "编辑我的 Codex" in texts(st), "再编辑时不显示密钥")
    app.do("size 1024x768")
    pictures(ctx, c, app, "agent-edit", "编辑，1024×768")
    app.do("fill 名称 改名后", "click 保存")
    app.until(lambda s: s["sheet"] is None and "改名后" in texts(s), "改好了名称")
    c(ctx.api("GET", "/api/setup")["agents"][0]["name"] == "改名后", "名称存到了服务端，密钥仍在（留空不改）")

    st = app.do("size 1100x720", "click 改名后", "click 新建一位")
    c(st["sheet"] and st["employeeEdit"]["draft"]["agent"] == made["id"], "从这一行新建数字员工，已选好这个 Agent")
    app.do("close-sheet", "open settings:agents", "click 改名后", "answer no", "click 删除…")
    st = app.until(lambda s: s["asked"], "删除先问")
    c("改名后" in st["asked"]["title"] and len(ctx.api("GET", "/api/setup")["agents"]) == 1, f"删除先问，没确认不删（{st['asked']['title']}）")
    app.do("answer yes", "click 删除…")
    app.until(lambda s: not s["agents"], "确认后删掉")
    c(not ctx.api("GET", "/api/setup")["agents"], "确认后删掉了")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("runtimes")
def runtimes(ctx, c):
    """运行组件：开着的页面自己跟上安装；切回旧版本即固定，再恢复自动更新；重新安装；安装失败写明原因、能再试、能看日志；Windows 上装不了的 Grok 写明为什么"""
    claude = RUNTIME_PACKAGES["claude"]
    reg = Registry()
    reg.latest[claude] = NEW
    # Nothing is checked for by itself while this runs; a failed download is not tried again by npm.
    ctx.serve(npm_config_registry=reg.url, npm_config_fetch_retries="0", JANUS_RUNTIME_CHECK_AFTER_MS="3600000")
    agent(ctx, "claude-1", "claude", "apikey")
    agent(ctx, "grok-1", "grok", "apikey", apiKey="e2e-not-a-key")
    app = ctx.open()
    app.ready()

    def row(what, id_, pred, *does, timeout=120):
        st = app.until(lambda s: pred(one(s["runtimes"], id_)), what, *does, timeout=timeout, show=lambda s: (s["runtimes"], s["problems"]))
        return one(st["runtimes"], id_)

    r = row("显示现在的版本", "claude", lambda r: r.get("current") == STAND_IN_VERSION, "open settings:agents")
    c(r["menu"] == [f"reinstall:{STAND_IN_VERSION}"], f"只装过一个版本，菜单里只有重新安装（{r['menu']}）")

    ctx.api("POST", "/api/runtimes/claude/install", {})
    r = row("别处开始的安装，开着的页面自己跟上", "claude", lambda r: r.get("current") == NEW and r["job"]["state"] == "ok")
    c(STAND_IN_VERSION in r["versions"] and NEW in texts(app.do()), f"装好 {NEW}，页面写着它，旧版本还在")
    pictures(ctx, c, app, "runtimes", "运行组件")

    st = app.do("click 版本")
    c({f"切回 {STAND_IN_VERSION}", f"重新安装 {NEW}"} <= set(st["clickable"]), "版本菜单里能切回旧版本、重新安装现在这个")
    app.do("key escape", "runtime-menu claude use")
    r = row("切回旧版本", "claude", lambda r: r.get("current") == STAND_IN_VERSION and r["pinned"])
    c("不会自动更新" in texts(app.do()) and r["menu"][0].startswith("resume:"), f"固定在旧版本，页面写明不会自动更新，菜单第一项是恢复（{r['menu']}）")
    app.do("runtime-menu claude install")
    row("恢复自动更新", "claude", lambda r: r.get("current") == NEW and not r["pinned"] and r["job"]["state"] == "ok")
    app.do("runtime-menu claude reinstall")
    row("重新安装", "claude", lambda r: r["job"]["action"] == "reinstall" and r["job"]["state"] == "ok")
    st = app.until(lambda s: f"已重新安装 {NEW}" in (s["toast"] or ""), "装完说一声")
    c(True, f"切回、恢复、重新安装都成了（{st['toast']}）")

    r = row("Grok 装不了", "grok", lambda r: r.get("state") == "installFailed")
    st = app.do()
    c(not r["job"] and "装不了" in texts(st) and "安装" not in st["clickable"], "Grok 在 Windows 上装不了，不用试就写明，也不给「安装」")
    st = app.do("click 装不了，查看原因", "shot-frame runtimes-grok")
    c("发布方没有给 Windows 版签名，Janus 没法确认程序的来源。换一种 Agent 来用。" in texts(st) and drawn(app.picture("runtimes-grok")), "点开就看到原因（runtimes-grok.png）")
    c(not {"安装", "重试更新"} & set(st["clickable"]), "里面也没有再装一次的按钮")
    app.do("key escape")

    reg.close()
    ctx.api("POST", "/api/runtimes/claude/install", {"version": "9.11.0"})
    r = row("安装源断开后更新失败", "claude", lambda r: r.get("state") == "failed")
    # The log's path may have any letters in it.
    c(r["current"] == NEW and "npm" not in r["reason"].partition("详见")[0].lower(), f"失败不影响现在的版本，原因用 Janus 的话说（{r['reason']}）")
    st = app.do("click 更新没成功，查看原因", "shot-frame runtimes-failed")
    c("重试更新" in st["clickable"] and drawn(app.picture("runtimes-failed")), "写明原因，能重试（runtimes-failed.png）")
    st = app.do("click 查看日志")
    c(st["sheet"] == "log claude", "能打开日志")
    app.do("shot runtimes-log", "close-sheet")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")


@scenario("computer-use")
def computer_use(ctx, c):
    """操作电脑：只有 Codex 的 Agent 有这一行；没能下载时写明会话照常、原因，能看日志、能重试"""
    ctx.serve()
    agent(ctx, "codex-1", "codex", "apikey", apiKey="e2e-not-a-key")
    agent(ctx, "claude-1", "claude", "apikey", apiKey="e2e-not-a-key")
    app = ctx.open()
    app.ready()
    line = lambda: served(ctx, "codex-1")["computerUse"]
    app.do("open settings:agents")
    ctx.api("POST", "/api/computer-use/prepare")
    said = wait(lambda: (lambda x: x if x["state"] == "failed" else None)(line()), "没能下载", 30)
    st = app.until(lambda s: said["text"] in texts(s), "页面写着没准备好")
    c(st["texts"].count("操作电脑") == 1 and said["note"] in texts(st) and not served(ctx, "claude-1").get("computerUse"), f"只有 Codex 的有这一行（{said['text']}，{said['note']}）")
    st = app.do("click 查看原因", "shot-frame computer-use-why")
    c(said["problem"]["title"] in texts(st) and "查看日志" in st["clickable"] and drawn(app.picture("computer-use-why")), f"点开看到原因（{said['problem']['title']}）")
    app.do("key escape")

    # On Windows Janus takes OpenAI's one program and no stand-in for it: the line of a program that is ready is tried by hand.
    app.do("click 重试")
    app.until(lambda s: line()["state"] == "failed" and said["text"] in texts(s), "重试过，还是没能下载", show=lambda s: line())
    c(line()["problem"]["title"] == said["problem"]["title"], "重试了一次，仍写明原因")
    pictures(ctx, c, app, "computer-use", "操作电脑")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("permissions", beside=True)
def permissions(ctx, c):
    """权限页：在通用下面，只有不带给 Agent 的路径，没有 macOS 授权；Agent 页不再有它。路径写成 Windows 的完整路径，默认的收起，加上的展开；文件夹和文件各能一次加几个；移除和恢复默认都存到服务端，服务端不收的写明原因；同一条命令用 PowerShell 在本机和 Agent 的环境里各跑一次"""
    host = ctx.path("host")
    folders = [os.path.join(host, *p) for p in ((".config", "gh"), ("AppData", "Roaming", "GitHub CLI"))]
    for folder in (*folders, os.path.join(host, "AppData", "Roaming", "other"), os.path.join(host, ".codex")):
        os.makedirs(folder, exist_ok=True)
    files = [os.path.join(host, name) for name in (".netrc", ".npmrc")]
    for file in files:
        open(file, "w").close()
    ctx.serve()
    ctx.hire()
    app = ctx.open()
    app.ready()
    env = lambda: ctx.api("GET", "/api/host-env")["hidden"]
    hidden = lambda: {h["path"] for h in env()}
    said = lambda rel: "从清单移除 " + next(h["said"] for h in env() if h["path"] == rel)
    default = hidden()
    c(default == {".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".pi"}, f"默认清单是 Windows 上能装的 Agent 的配置，没有 Grok（{sorted(default)}）")

    st = app.until(lambda s: s["settingsTab"] == "general", "打开通用", "open settings:general")
    side = [t for t in st["texts"] if t in ("应用", "通用", "权限", "关于", "谁来做", "Agent")]
    c(side[:5] == ["应用", "通用", "权限", "谁来做", "Agent"], f"侧栏的顺序（{side}）")
    st = app.until(lambda s: s["settingsTab"] == "permissions" and "Agent 自己的配置" in s["clickable"], "从侧栏打开权限页", "click 权限")
    c("不带给 Agent 的路径" in texts(st) and "macOS" not in texts(st) and "Mac" not in texts(st), "页上是不带给 Agent 的路径，不提 macOS")
    c(set(st["hostEnv"]["hidden"]) == default and said(".codex") not in st["clickable"], "默认的一组收起")
    c("~/" not in texts(st) and os.path.join(host, ".janus").lower() in texts(st).lower(), "Janus 自己的数据写的是完整路径")
    st = app.until(lambda s: said(".codex") in s["clickable"], "点开默认的一组", "click Agent 自己的配置")
    c(said(".codex").lower().endswith(os.path.join(host, ".codex").lower()) and "/" not in said(".codex"), f"路径是 Windows 的写法（{said('.codex')}）")
    app.do("click Agent 自己的配置")

    app.do("pick-folder " + "|".join(folders), "pick-file " + "|".join(files))
    app.do("click 添加文件夹")
    wait(lambda: hidden() == default | {".config/gh", "AppData/Roaming/GitHub CLI"}, "一次加两个文件夹", 10)
    app.do("click 添加文件")
    added = {".config/gh", "AppData/Roaming/GitHub CLI", ".netrc", ".npmrc"}
    wait(lambda: hidden() == default | added, "一次加两个文件", 10)
    st = app.until(lambda s: all(said(p) in s["clickable"] for p in added), "加的都列出来，「你加的」展开着", show=lambda s: (s["hostEnv"], s["problems"]))
    c(not st["hostEnv"]["defaults"] and "~/" not in texts(st), "两个文件夹、两个文件各一次加进清单，AppData 里的写成完整路径")
    pictures(ctx, c, app, "permissions", "权限页，清单展开着")

    app.do("click 试一条命令", "fill 命令 $PSVersionTable.PSEdition; echo janus-e2e", "click 试一下")
    st = app.until(lambda s: (s["hostTry"] or {}).get("agent"), "两边都跑完", timeout=60)
    c("PowerShell" in texts(st) and st["hostTry"]["host"]["code"] == st["hostTry"]["agent"]["code"] == 0 and "Desktop" in st["hostTry"]["agent"]["output"] and texts(st).count("janus-e2e") >= 2,
      f"写明用 PowerShell，两边都成功，输出都写在页面上（{st['hostTry']}）")
    app.do("bring 试一下")
    pictures(ctx, c, app, "permissions-try", "试命令的结果")

    st = app.until(lambda s: s["settingsTab"] == "agents" and "再加一个" in texts(s), "打开 Agent 页", "open settings:agents")
    c("不带给 Agent 的路径" not in texts(st) + "\n".join(st["beyond"]) and "试一条命令" not in st["clickable"], "Agent 页不再有它")
    pictures(ctx, c, app, "agents", "Agent 页")

    st = app.until(lambda s: s["settingsTab"] == "permissions" and said(".netrc") in s["clickable"], "去这一块的入口打开权限页", "open host-env")
    app.do(f"pick-folder {ctx.path('elsewhere')}")
    st = app.until(lambda s: s["problems"], "用户目录以外的不收", "click 添加文件夹")
    c(hidden() == default | added, f"用户目录以外的不收，写明原因（{st['problems'][0]['title']}）")
    app.do(f"pick-folder {os.path.join(host, '.config')}")
    st = app.until(lambda s: ".config 里面" in str(s["problems"]), "一个在另一个里面的不收", "click 添加文件夹", show=lambda s: s["problems"])
    c("~/" not in str(st["problems"]), f"原因里也是 Windows 的写法（{st['problems'][-1]['title']}）")

    app.do(f"click {said('.netrc')}")
    wait(lambda: hidden() == default | added - {".netrc"}, "移除", 10)
    app.do("click 恢复默认")
    wait(lambda: hidden() == default, "恢复默认", 10)
    c(not app.do()["unknown"], "移除和恢复默认都存到服务端，没有不认的命令，执行中没有出错")


@scenario("preferences")
def preferences(ctx, c):
    """通用和用量：上次停在「关于」的落到通用；语言当场换，时区能搜、存到服务端，外观、发送键和开机时打开各自生效，没有别的设备的开关；更新方式点开才改；「全部快捷键」点开列出菜单和页面的每个键；用量和服务端一致、能复制；反馈打开写好的 GitHub 页"""
    ctx.serve()
    ctx.hire()
    app = ctx.open(**{"janus.settingsTab": "about"})
    app.ready()
    c(app.do()["settingsTab"] == "general", "上次停在「关于」的，落到通用")
    st = app.until(lambda s: s["timeZone"], "通用页读好", "open settings:general")
    c(st["launchAtLogin"] == "off" and st["sendKey"] == "Enter" and st["timeZone"]["system"] in texts(st), "时区跟随系统，回车发送，开机不打开")
    pictures(ctx, c, app, "general", "通用")
    st = app.do("click 开机时打开", "click Ctrl+Enter 发送")
    c(st["launchAtLogin"] == "on" and st["sendKey"] == "ControlEnter" and "现在 Enter 换行。" in texts(st), "开关打开，发送键换了，下面的说明跟着变")
    st = app.do("open start:loose", 'start-who {"employee": "%s"}' % ctx.employee, "type 第一行", "press return", "type 第二行")
    c(st["start"]["text"] == "第一行\n第二行" and st["screen"].startswith("start"), "输入框里 Enter 换行，不发送")
    app.do("start-text ", "open settings:general")
    app.do("click 时区", "fill 搜索时区，比如 Shanghai、+08 tokyo", "shot-frame general-zone")
    c(drawn(app.picture("general-zone")), "搜时区（general-zone.png）")
    app.do("key enter")
    st = app.until(lambda s: s["timeZone"]["zone"] == "Asia/Tokyo" and s["appHours"] == 9, "选了东京，应用自己写的时间也用它")
    c(st["settingsTab"] == "general" and "时区" in st["clickable"], "页面按新的时区重画过，还在通用页")
    c(ctx.api("GET", "/api/time-zone")["zone"] == "Asia/Tokyo", "搜到的时区按 Enter 选中，存到服务端")
    st = app.do("open settings:general")
    c(not ctx.api("GET", "/api/meta")["system"]["features"]["otherDevices"] and "别的设备" not in texts(st) + "\n".join(st["beyond"]),
      "Windows 上还不能让别的设备看 Artifact，通用页不提它")

    c("自动更新 · 稳定版" in st["clickable"] and "测试版" not in texts(st).split("\n"), "最上面写着现在的更新方式，渠道收在里面")
    st = app.do("click 自动更新 · 稳定版", "shot-frame general-way")
    c({"稳定版", "测试版", "有新版本就下载好，没有事在做时装上"} <= set(texts(st).split("\n")) and not {"稳定版", "测试版"} & set(st["clickable"]), "点开才有自动更新和渠道，不能自己更新的改不了（general-way.png）")
    st = app.do("key escape", "size 1100x720")
    c("测试版" not in texts(st).split("\n") and st["settings"], "Esc 只关上它，设置还开着")
    c("新建临时对话" not in texts(st) + "\n".join(st["beyond"]), "快捷键收着")
    st = app.do("click 全部快捷键")
    said = texts(st).split("\n") + st["beyond"]

    def end(name, after):
        """The end of the list, in view once the keyboard is on the row after it."""
        for _ in range(30):
            if app.do("key tab")["focused"] == after:
                break
        app.do(f"shot {name}")
        c(drawn(app.picture(name)), f"快捷键的最后几行（{name}.png）")
    end("general-keys", "重看新手引导")
    c({"新建和打开", "对话和任务", "查看", "侧栏", "管家和团队"} <= set(said), "点开，按五组列出来")
    c({"新建临时对话", "暂停或继续任务", "右侧面板铺满页面", "返回、前进", "上移、下移项目", "全选跟进", "保存数字员工"} <= set(said) and not any(t.endswith("…") for t in said if t.startswith(("新建项目", "导出审计日志"))), "菜单里的和页面自己的都在")
    c("F5" in said and "Backspace" in said and "有审批或提问，并且输入框空着时" in said, "写着按哪几个键、什么时候有用")
    st = app.do("click 全部快捷键")
    c("新建临时对话" not in texts(st) + "\n".join(st["beyond"]), "再点收起")

    ctx.api("GET", "/api/usage?period=week")
    st = app.until(lambda s: s["usage"] is not None, "读到用量", "open settings:usage")
    said = ctx.api("GET", "/api/usage?period=days30&lang=zh")["summary"]
    c(said["headline"] in texts(st) and st["usage"].splitlines()[0] == said["text"].splitlines()[0], f"用量和服务端一致（{said['headline']}）")
    st = app.do("click 近 7 天", "click 复制用量")
    week = ctx.api("GET", "/api/usage?period=week&lang=zh")["summary"]["text"]
    c(st["copied"].splitlines()[0] == week.splitlines()[0], f"换成近 7 天，复制的是它（{st['copied'].splitlines()[0]}）")
    pictures(ctx, c, app, "usage", "用量")

    st = app.do("open settings:general", "shot feedback-folded")
    c("反馈问题" in st["clickable"] and "反馈问题" not in [f["name"] for f in st["fields"]] and "会附上" not in texts(st), "反馈收成一行，没点开时没有输入框（feedback-folded.png）")
    app.do("click 反馈问题", "letters 点开就能写")
    st = app.do()
    c(st["feedback"] == "点开就能写", f"点开以后键盘就在输入框里（{st['feedback']}）")
    st = app.do("open settings:permissions", "open settings:general")
    c("点开就能写" in [f["text"] for f in st["fields"]], "写了没发的还在时，回来还是展开的")
    st = app.do("click 反馈问题")
    c("反馈问题" not in [f["name"] for f in st["fields"]] and st["feedback"] == "点开就能写", "再点一下收起，写的不丢")
    st = app.do("open settings:permissions", "open feedback", "fill 反馈问题 ")
    c(st["settingsTab"] == "general" and "去 GitHub 提交" not in st["clickable"] and "会附上" in texts(st), "帮助菜单里的「反馈问题…」直接展开；没写时不能提交")
    app.do("fill 反馈问题 打不开 + 没反应 & 重启也一样", "shot feedback", "click 去 GitHub 提交")
    st = app.until(lambda s: s["opened"], "打开了 GitHub")
    url = urlsplit(st["opened"][-1])
    q = parse_qs(url.query)
    c(url.netloc == "github.com" and q["title"] == ["打不开 + 没反应 & 重启也一样"] and "Windows" in q["body"][0] and st["feedback"] == "", f"标题是写下的第一行，附上版本和系统，写的话清空（{q['body'][0].splitlines()[-1]}）")
    st = app.until(lambda s: "反馈问题" not in [f["name"] for f in s["fields"]], "提交后输入框收起")
    c(st["focused"] == "反馈问题" and "会附上" not in texts(st), f"键盘回到那一行（「{st['focused']}」）")
    c(drawn(app.picture("feedback")), "反馈（feedback.png）")

    app.do("open settings:general", "click 语言")
    st = app.do("shot-frame general-language", "click English")
    st = app.until(lambda s: s["language"] == "en" and "General" in s["clickable"], "界面当场换成英文")
    c(True, "选 English，界面当场换成英文")
    for page in ("general", "permissions", "agents", "usage"):
        app.do(f"open settings:{page}", f"shot english-{page}")
        c(drawn(app.picture(f"english-{page}")), f"英文（english-{page}.png）")
        if page == "agents":
            c("Grok can't be installed on Windows" in texts(app.do()), "服务端写的 Grok 的说明也换成英文")
    app.do("open settings:general", "click Automatic Updates · Stable", "shot-frame english-way", "key escape", "appearance dark", "size 960x670", "click All Shortcuts")
    end("english-keys", "Show the Guide Again")
    app.do("appearance light", "size 1100x720")
    st = app.do("open inbox")
    c({"Back", "Sidebar", "Window Menu"} <= set(st["clickable"]) and not {"返回", "切换导航"} & set(st["clickable"]), "标题栏上的按钮也是英文，不跟 Windows 的语言")
    stops = [app.do("key tab")["focused"] for _ in range(12)]
    c(all(stops), f"按 Tab 每一站都看得见，标题栏自己不占一站（{stops}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("guide")
def guide(ctx, c):
    """第一次打开：自己弹出新手引导，写着服务端那句话，能当场换语言；关上后不再自己弹，通用里能再打开；下面的首页是「开始使用 Janus」的几步，关掉清单后说先加一个项目、还缺什么；有了 Agent 和项目，首页跟着变"""
    ctx.serve()
    served = lambda lang: ctx.api("GET", f"/api/setup?lang={lang}")["byAgent"]["prompt"]
    app = ctx.open(**{"janus.guideSeen": None})
    app.ready()
    st = app.until(lambda s: s["sheet"] == "guide" and served("zh") in s["texts"], "引导自己弹出来，写着服务端那句话")
    c({"复制这句话", "自己来配", "中文", "English"} <= set(st["clickable"]) and st["focused"] == "复制这句话", f"能复制、能自己来，键盘在「复制这句话」上（{st['focused']}）")
    app.do("size 1024x768")
    pictures(ctx, c, app, "guide", "新手引导，1024×768")
    app.do("click English")
    st = app.until(lambda s: s["language"] == "en" and served("en") in s["texts"], "在引导里换成英文")
    c(st["sheet"] == "guide" and "Welcome to Janus" in st["texts"] and "Copy the Line" in st["clickable"] and served("en").startswith("Help me set up Janus."), "界面和那句话都换成英文，引导还开着")
    app.do("shot guide-english", "click 中文")
    c(drawn(app.picture("guide-english")), "英文（guide-english.png）")
    app.until(lambda s: s["language"] == "zh" and served("zh") in s["texts"], "换回中文")
    st = app.do("key enter")
    c(st["sheet"] is None and st["copied"] == served("zh"), "按 Enter 复制那句话并关上")

    c("开始使用 Janus" in st["texts"] and not {"先加一个项目", "还没有接入 Agent"} & set(st["texts"]), "下面是首页：开始使用的几步，不再说一遍先加项目、接入 Agent")
    st = app.do("click 关闭清单")
    st = app.until(lambda s: "开始使用 Janus" not in s["texts"] and "先加一个项目" in s["texts"], "关掉清单，首页换成先加一个项目")
    c({"先加一个项目", "还没有接入 Agent"} <= set(st["texts"]) and {"选一个文件夹", "先随便聊一句", "接入一个 Agent", "让 Agent 来配置"} <= set(st["clickable"]), "下面是首页：先加一个项目，还没有接入 Agent")
    pictures(ctx, c, app, "first", "首页")
    fits(app, c, "首页")
    st = app.do("click 接入一个 Agent")
    c(st["settings"] and st["settingsTab"] == "agents", "「接入一个 Agent」打开设置里的 Agent 页")
    st = app.do("back", "click 先随便聊一句")
    c(st["screen"] == "start:loose", "没有项目也能先聊一句")
    st = app.do("back", "click 选一个文件夹")
    c(st["sheet"] == "new-project", "「选一个文件夹」打开新建项目")
    app.do("key escape")
    ctx.hire()
    ctx.checked()
    st = app.until(lambda s: "已经接入的 Agent" in s["texts"] and "可用" in s["texts"], "接入的 Agent 出现在首页")
    c("设置 Claude Code" in st["clickable"] and "还没有接入 Agent" not in st["texts"], "列出接入的 Agent 和它能不能用")
    app.do("shot first-agent")
    c(drawn(app.picture("first-agent")), "接入了 Agent 的首页（first-agent.png）")
    ctx.project("ledger", "账本")
    st = app.until(lambda s: "先加一个项目" not in s["texts"] and any(b.startswith("谁来做：") for b in s["clickable"]), "有了项目，首页让位给「开始」页")
    c(st["screen"] == "start", "还在同一页，没有跳走")

    st = app.do("open settings:general", "click 重看新手引导")
    c(st["sheet"] == "guide" and not st["settings"], "通用里的「重看新手引导」再打开引导")
    st = app.do("click 自己来配")
    c(st["sheet"] is None, "「自己来配」关上它")
    st = app.do("click 窗口菜单", "click 新手引导")
    c(st["sheet"] == "guide", "窗口菜单里的「新手引导」也打开它")
    st = app.do("key escape")
    c(st["sheet"] is None, "按 Esc 关上")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")


@scenario("get-started")
def get_started(ctx, c):
    """「开始使用 Janus」清单：新装时在首页，点一步就到做它的地方；接入 Agent、打开项目、交代第一件事都自动打勾，不刷新页面；有了项目就移到侧栏底部；临时对话不算；对话回复完就算看到结果，清单消失，重启应用也不回来；窗口菜单和通用里能再打开，关掉后说明从哪找回；中英文、浅色深色都画得出来"""
    ctx.serve()
    app = ctx.open()
    app.ready()
    served = lambda: ctx.api("GET", "/api/sidebar?lang=zh")["getStarted"]
    done = lambda: [s["id"] for s in served()["steps"] if s["done"]]
    st = app.until(lambda s: "开始使用 Janus" in s["texts"], "新装的 Janus 在首页列出几步")
    c("0 / 4" in st["texts"] and {s["title"] for s in served()["steps"]} <= set(st["texts"]) and served()["steps"][0]["note"] in st["texts"], "四步都没做，第一步写着怎么回事")
    c({"接入一个 Agent", "打开一个项目"} <= set(st["clickable"]) and not {"交代第一件事", "看第一个结果"} & set(st["clickable"]), "没有项目时，后两步点不动")
    pictures(ctx, c, app, "get-started-page", "首页上的清单")
    fits(app, c, "首页上的清单")
    st = app.do("click 接入一个 Agent")
    c(st["settings"] and st["settingsTab"] == "agents", "「接入一个 Agent」打开设置里的 Agent 页")
    st = app.do("back", "click 打开一个项目")
    c(st["sheet"] == "new-project", "「打开一个项目」打开新建项目")
    app.do("key escape")

    ctx.hire()
    ctx.checked()
    app.until(lambda s: "1 / 4" in s["texts"], "Agent 检查通过，自动打上勾")
    # The scripted agent takes a session in a `chats` folder for a chat, which answers.
    ctx.project("ledger", os.path.join("chats", "账本"), name="账本")
    st = app.until(lambda s: "2 / 4" in s["texts"] and "开始使用 Janus" in s["texts"] and any(b.startswith("谁来做：") for b in s["clickable"]), "有了项目，首页让位给「开始」页，清单在侧栏")
    c(done() == ["agent", "project"] and "交代第一件事" in st["clickable"], "接着是交代第一件事")
    pictures(ctx, c, app, "get-started-sidebar", "侧栏里的清单")
    fits(app, c, "侧栏里的清单")
    who = {"employee": ctx.employee}
    ctx.api("POST", "/api/start", {"who": who, "text": "随便聊聊"})
    c(done() == ["agent", "project"], "临时对话不算交代了第一件事")
    st = app.do("open inbox", "click 交代第一件事")
    c(st["screen"] == "start:ledger", f"「交代第一件事」打开这个项目的开始页（{st['screen']}）")

    ctx.api("POST", "/api/start", {"project": "ledger", "who": who, "text": "慢慢看 [hold]"})
    st = app.until(lambda s: "3 / 4" in s["texts"], "交代了就打勾")
    c("看第一个结果" in st["clickable"] and "正在做，点开看进展。" in st["texts"], "写着正在做，能点开")
    app.do("click 看第一个结果")
    ctx.fake.touch("chat-go")
    app.until(lambda s: "开始使用 Janus" not in s["texts"] and served() is None, "回复完，清单消失", timeout=90)
    code = leave(app)
    app = ctx.open()
    st = app.ready()
    c(code == 0 and "开始使用 Janus" not in st["texts"], "重新打开应用，也不回来")

    st = app.do("click 窗口菜单", "click 开始使用清单")
    st = app.until(lambda s: "4 / 4" in s["texts"], "窗口菜单里能找回来，四步都打着勾")
    c(not {s["title"] for s in served()["steps"]} & set(st["clickable"]), "做完的步骤点不动")
    st = app.do("click 关闭清单")
    st = app.until(lambda s: "4 / 4" not in s["texts"], "关掉就没了")
    c(any("开始使用清单" in s for s in st["texts"]), "说明从哪再打开")
    st = app.do("open settings:general", "click 开始使用清单")
    st = app.until(lambda s: "4 / 4" in s["texts"] and not s["settings"], "通用里也能打开，设置跟着关上")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
