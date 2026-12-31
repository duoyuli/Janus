"""The steward's connected accounts: GitHub and
Notion signed in through the browser, Gmail with an app password, a server of the person's own
that is only looked into, and who the steward knows the person to be, against stand-ins
of their servers on the loopback (backend/testdata/fake_connector.py, `JANUS_CONNECTORS_URL`, `JANUS_MAIL_URL`)."""

import json
import os
import subprocess
import urllib.request

from lib import ROOT, ApiError, wait
from scenarios import scenario
from scenarios.steward import apple_apps, press, same_view, shot
from stand_in_steward import stand_in_sidecar

FAKE = os.path.join(ROOT, "backend", "testdata", "fake_connector.py")


class ConnectSheet:
    """The sheet that connects an account to the steward: the app's, told by its commands and read
    back as it is; without an app (`--no-app`), the same requests made from here, a step at a time,
    in the shape the app writes its sheet in."""

    def __init__(self, ctx):
        self.ctx, self.app, self.s = ctx, ctx.app, None

    def until(self, what, want, *lines):
        """The sheet after `lines`, once it is as `want` waits for (its step, its connection as the
        server said)."""
        if self.app:
            return self.app.until(lambda s: s.get("stewardConnect") is not None and want(s["stewardConnect"]), what, *lines)["stewardConnect"]
        self.do(*lines)

        def there():
            if self.s["flow"]:
                self.s["flow"] = self.ctx.api("GET", f"/api/steward/connect/{self.s['flow']['flow']}")
            s = self.state()
            return s if want(s) else None
        return wait(there, what)

    def do(self, *lines):
        """The sheet after `lines`; None once it closed."""
        if self.app:
            return self.app.do(*lines)["stewardConnect"]
        for line in lines:
            cmd, _, arg = line.partition(" ")
            if cmd == "steward-connect":
                presets = self.ctx.api("GET", "/api/steward?lang=zh")["setup"]["presets"]
                self.s = {"preset": next(p for p in presets if p["preset"] == arg), "at": 0, "flow": None, "preview": None, "error": None, "typed": {}}
            elif cmd == "steward-connect-set":
                field, _, value = arg.partition(" ")
                self.s["typed"][field] = value
            elif cmd == "steward-connect-login":
                # The browser: the stand-in's page approves at once and comes back to Janus.
                url = self.ask("POST", "/login")["url"]
                urllib.request.urlopen(url, timeout=30).read()
            elif cmd == "steward-connect-allow":
                self.ask("PUT", "", {"allow": True})
            elif cmd == "steward-connect-next":
                self.next()
            elif cmd == "steward-connect-cancel":
                self.ask("DELETE", "")
                self.s = None
        return self.state() if self.s else None

    def ask(self, method, path, body=None):
        """One request about this connection; what it answers of the connection is kept, a refusal
        is the sheet's error (and None)."""
        self.s["error"] = None
        try:
            r = self.ctx.api(method, f"/api/steward/connect/{self.s['flow']['flow']}{path}", body, timeout=120)
        except ApiError as e:
            self.s["error"] = e.text
            return None
        if "flow" in r:
            self.s["flow"] = r
        return r

    def step(self):
        return self.s["preset"]["steps"][self.s["at"]]["key"]

    def state(self):
        flow = self.s["flow"]
        signed = bool(flow) and flow["signed"] == "done"
        return {"step": self.step(), "flow": flow, "preview": self.s["preview"], "error": self.s["error"], "want": ((flow or {}).get("want") or {}).get("text"),
                "ready": signed if self.step() in ("login", "check", "allow", "password") else self.step() != "preview" or self.s["preview"] is not None}

    def next(self):
        """The main button: begin, give what was typed, preview on the way to the preview, save on
        the last step."""
        s, typed = self.s, self.s["typed"]
        if s["flow"] is None:
            body = {"preset": s["preset"]["preset"], **({"url": typed["url"]} if "url" in typed else {})}
            s["flow"] = self.ctx.api("POST", "/api/steward/connect", body, timeout=60)
        elif self.step() == "password" and s["flow"]["signed"] != "done":
            self.ask("PUT", "", {"address": typed["address"], "password": typed["password"]})
            if s["error"] or s["flow"]["signed"] != "done":
                return
        if s["at"] == len(s["preset"]["steps"]) - 1:
            if self.ask("POST", "/finish", {}) is not None:
                self.s = None
            return
        s["at"] += 1
        if self.step() == "preview":
            s["preview"] = self.ask("POST", "/preview", {})


@scenario("connectors", own=True, budget=60)
def connectors(ctx, c):
    """管家连账号：「管家认得的你」在设置 › 管家里存上；GitHub 先说明会收什么，授权后关上表单什么都不留，在浏览器里授权后回到本机，「想收什么」先填着默认的一段话，预览让收集的 Agent 跑一遍、写明收进几条、跳过几条，连上后卡片写今天收进的条数和每条跳过的原因，卡片上把多久收一次从每 5 分钟改成每小时，卡片和「账号」一行跟着改，「以后收这类」在想收什么后面加一句；Gmail 填邮箱和应用专用密码，密码错时表单说要用应用专用密码，填对后收进主要和发出的邮件，GitHub 的通知邮件由收集的 Agent 跳过并写明原因；Notion 在浏览器里登录后回到本机，收进页面；自己的服务器只查不收，只勾了只读工具，卡片上的「也收」开关切到也收再切回；退出 GitHub 的登录后卡片说需要登录；应用专用密码只在密钥文件里，日志、数据库和应用都看不到，邮件服务器只被读；应用显示的每一块都和服务端的视图一致"""
    d = ctx.path("connectors")
    log = os.path.join(d, "servers.log")
    proc = subprocess.Popen([ctx.python, FAKE, log], stdout=subprocess.PIPE, text=True)
    try:
        http, imap = proc.stdout.readline().split()
        base = f"http://127.0.0.1:{http}"
        with ctx.private("connectors", JANUS_CONNECTORS_URL=base, JANUS_MAIL_URL=f"imap://127.0.0.1:{imap}") as ctx:
            run(ctx, c, base, log)
    finally:
        proc.kill()


def run(ctx, c, base, log):
    stand_in_sidecar(ctx.home, ctx.python)
    app, connect = ctx.app, ConnectSheet(ctx)
    sheet = connect.until
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")

    def source(view, name):
        return next((s for s in view["sources"] if s["name"] == name), None)

    def same_card(what, name, want):
        """Source `name`'s card once the app shows it as the server does, and it is what `want` waits for."""
        st = same_view(ctx, what, lambda a: source(a, name), want=lambda card: card is not None and want(card["connector"]))
        return source(st["steward"], name)

    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-connectors-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    # Who the person is: a name of their own, saved as the settings card does.
    press(ctx, "steward-privacy " + json.dumps({"me": ["Alex Chen"]}), "PUT", "/api/steward/privacy", {"me": ["Alex Chen"]})
    privacy = same_view(ctx, "应用的隐私设置和服务端一致", lambda a: a["setup"]["privacy"], want=lambda p: p["me"])["steward"]["setup"]["privacy"]
    c([m["text"] for m in privacy["me"]] == ["Alex Chen"] and not privacy["me"][0]["auto"],
      "「管家认得的你」：自己加的名字存上了")
    shot(ctx, c, "steward-privacy", "应用：设置 › 管家里的「你是谁」画出来了（steward-privacy.png）", "open settings:privacy")

    # Closed half-way, once signed in to GitHub: no source, no token kept, the sign-in gone.
    sheet("打开连接 GitHub 的表单", lambda s: s["step"] == "about", "open steward", "steward-tab sources", "steward-connect github")
    sheet("到了 GitHub 登录的一步", lambda s: s["step"] == "login" and s["flow"] is not None, "steward-connect-next")
    flow = sheet("GitHub 授权回来", lambda s: s["flow"]["signed"] == "done", "steward-connect-login")["flow"]["flow"]
    closed = connect.do("steward-connect-cancel")
    secrets = os.path.join(ctx.home, "data", "secrets", "steward")
    tokens = [f for d, _, fs in os.walk(secrets) for f in (os.path.join(d, n) for n in fs) if "refresh_token" in open(f).read()]
    code, said = ctx.api_error("GET", f"/api/steward/connect/{flow}")
    c(closed is None and server()["sources"] == [] and tokens == [] and code == 400 and "过期" in said,
      f"授权后关上表单：应用里没有表单，服务端没有信息源，密钥目录里没有令牌，这次连接没了（{code}：{said[:40]}）")

    # GitHub in the browser with Janus's own app: what it reads first, the preview, then connected.
    presets = [p["preset"] for p in server()["setup"]["presets"]]
    apple = ["calendar", "reminders", "notes"] if apple_apps(ctx) else []
    c(presets == ["github", "gmail", "notion", *apple, "custom"],
      f"添加菜单里有 GitHub、Gmail、Notion、自己的服务器，在 Mac 上还有日历、提醒事项、备忘录（{presets}）")
    st = sheet("打开连接 GitHub 的表单", lambda s: s["step"] == "about", "open steward", "steward-tab sources", "steward-connect github")
    shot(ctx, c, "steward-connect-about", "应用：连接 GitHub 先说明会读什么（steward-connect-about.png）")
    st = sheet("到了 GitHub 登录的一步", lambda s: s["step"] == "login" and s["flow"] is not None, "steward-connect-next")
    c(st["flow"]["signed"] == "needed" and st["flow"]["login"] == "oauth" and not st["ready"], "开始连接：等在浏览器里授权，不能往下走")
    c(st["flow"]["loginLine"] == "在浏览器里登录 GitHub", "登录按钮写「在浏览器里登录 GitHub」")
    shot(ctx, c, "steward-connect-github", "应用：GitHub 登录的一步画出来了（steward-connect-github.png）")
    st = sheet("GitHub 授权回来", lambda s: s["flow"]["signed"] == "done", "steward-connect-login")
    c(st["flow"]["account"] == "@wanglei" and st["ready"], "浏览器授权后回到本机：表单写着登录的账号 @wanglei")
    shot(ctx, c, "steward-connect-login", "应用：GitHub 授权过的一步画出来了（steward-connect-login.png）")
    st = sheet("到了想收什么", lambda s: s["step"] == "want", "steward-connect-next")
    c(st["want"] and st["want"] == st["flow"]["want"]["default"], f"「想收什么」先填着 GitHub 默认的一段话（{st['want']}）")
    shot(ctx, c, "steward-connect-want", "应用：填想收什么的一步画出来了（steward-connect-want.png）")
    st = sheet("预览", lambda s: s["step"] == "preview" and s["preview"] is not None, "steward-connect-next")
    c("收进 2，跳过 3" in st["preview"]["line"], f"预览按现在的设置算：收进 2，跳过 3（{st['preview']['line']}）")
    shot(ctx, c, "steward-connect-preview", "应用：预览画出来了（steward-connect-preview.png）")
    c(connect.do("steward-connect-next") is None, "连上了：表单关上")

    gh = same_card("GitHub 的卡片收完第一遍", "GitHub", lambda k: k["status"]["kind"] == "ok" and k["today"]["line"])
    card = gh["connector"]
    c(card["today"]["line"] == "今天收进 2 条" and len(card["today"]["skipped"]) == 3 and all(r["reason"] for r in card["today"]["skipped"]),
      f"卡片写今天收进的条数，跳过的 3 条各写着原因（{card['today']['line']}）")
    c([r["title"] for r in card["recent"]] == ["Fix race in session pool", "Add the Gmail connector"]
      and [r["link"] for r in card["recent"]] == ["https://github.com/acme/shop/pull/482", "https://github.com/acme/shop/pull/490"],
      "收进来的条目：工具只给了接口的地址，链接换成了打得开的网页地址")
    shot(ctx, c, "steward-connector-card", "应用：GitHub 的卡片和跳过的条目画出来了（steward-connector-card.png）", "steward-source-open " + gh["id"], "steward-skipped " + gh["id"])
    # How often it is collected, picked on the card: Gmail's and GitHub's 5 minutes until changed,
    # the card's line and the accounts' heading saying so.
    c(card["every"]["every"] == "5m" and card["status"]["line"].endswith(" · 每 5 分钟收一次"),
      f"GitHub 的卡片上写着每 5 分钟收一次（{card['status']['line']}）")
    press(ctx, "steward-source " + gh["id"] + ' {"every": "1h"}', "PUT", "/api/steward/sources/" + gh["id"], {"every": "1h"})
    gh = same_card("GitHub 改成每小时收一次", "GitHub", lambda k: k["every"]["every"] == "1h")
    card = gh["connector"]
    c(card["status"]["line"].endswith(" · 每小时收一次"), f"改了以后卡片上写着每小时收一次（{card['status']['line']}）")
    accounts = next(p for p in server()["setup"]["parts"] if gh["id"] in p["sources"])
    c(accounts["how"] == "GitHub 每小时看一遍；只请求读的权限", f"「账号」一行按卡片上选的写（{accounts['how']}）")
    if app:
        same_view(ctx, "应用的「账号」一行和服务端一致", lambda a: a["setup"]["parts"][2]["how"])
        c(True, "应用：「账号」一行跟着改了")
    shot(ctx, c, "steward-connector-every", "应用：GitHub 卡片上的「多久收一次」画出来了（steward-connector-every.png）")
    want = card["want"]["text"]
    first = card["today"]["skipped"][0]
    press(ctx, "steward-collect-kind " + gh["id"], "POST", f"/api/steward/sources/{gh['id']}/collect-kind", {"key": first["key"]})
    gh = same_card("跳过的一条改成以后收", "GitHub", lambda k: k["want"]["text"] != want)
    added = f"像「{first['title']}」这类也要收（之前因为「{first['reason']}」跳过了）。"
    c(gh["connector"]["want"]["text"].endswith(added) and first["title"] not in [r["title"] for r in gh["connector"]["today"]["skipped"]],
      f"「以后收这类」在想收什么后面加了一句，「{first['title']}」不再列在跳过的里")

    # Gmail with an app password: a wrong one said so; as Google shows it, in groups of four.
    st = sheet("到了填应用专用密码的一步", lambda s: s["step"] == "password" and s["flow"] is not None,
               "steward-connect gmail", "steward-connect-next")
    c(st["flow"]["login"] == "password" and not st["ready"], "Gmail 开始连接：等邮箱和应用专用密码，不能往下走")
    # Whether the address is one is the server's to say: the button goes on once both are typed.
    st = sheet("邮箱地址不对", lambda s: s["error"] is not None,
               "steward-connect-set address me-at-example.com", "steward-connect-set password wrong", "steward-connect-next")
    c("邮箱地址不对" in str(st["error"]) and st["step"] == "password",
      f"邮箱地址不带 @：服务端说地址不对，停在这一步（{st['error']}）")
    st = sheet("密码不对", lambda s: s["flow"].get("problem"),
               "steward-connect-set address me@example.com", "steward-connect-next")
    refused = st["flow"]["problem"]
    c("应用专用密码" in refused["fix"] and refused["actions"][0]["to"]["kind"] == "link" and st["step"] == "password",
      f"密码错：表单说要用应用专用密码、给出生成它的链接，停在这一步（{refused}）")
    shot(ctx, c, "steward-connect-password", "应用：填应用专用密码的一步画出来了（steward-connect-password.png）")
    st = sheet("密码对了", lambda s: s["step"] == "want", "steward-connect-set password abcd efgh ijkl mnop", "steward-connect-next")
    c(st["flow"]["account"] == "me@example.com" and "me@example.com" in st["flow"]["signedLine"], "密码对了：往下走，写着连上的邮箱")
    st = sheet("Gmail 的预览", lambda s: s["step"] == "preview" and s["preview"] is not None, "steward-connect-next")
    c("收进 2，跳过 2" in st["preview"]["line"], f"Gmail 预览：收进 2，跳过 2（{st['preview']['line']}）")
    c(connect.do("steward-connect-next") is None, "Gmail 连上了：表单关上")
    gm = same_card("Gmail 的卡片收完第一遍", "Gmail", lambda k: k["status"]["kind"] == "ok" and k["today"]["line"])
    card = gm["connector"]
    c(card["today"]["line"] == "今天收进 2 条" and any("GitHub" in r["reason"] for r in card["today"]["skipped"]),
      f"Gmail 收进主要和发出的邮件，GitHub 的通知邮件跳过并写明 GitHub 那边已经收了（{card['today']['line']}）")

    # Notion: signed in through the browser, which comes back to this Mac.
    st = sheet("到了 Notion 登录的一步", lambda s: s["step"] == "login" and s["flow"] is not None,
               "steward-connect notion", "steward-connect-next")
    c(st["flow"]["signed"] == "needed", "Notion 开始连接：等浏览器登录")
    st = sheet("Notion 登录回来", lambda s: s["flow"]["signed"] == "done", "steward-connect-login")
    c(st["ready"], "浏览器登录后回到本机，表单可以往下走")
    sheet("Notion 的预览", lambda s: s["step"] == "preview" and s["preview"] is not None, "steward-connect-next", "steward-connect-next")
    c(connect.do("steward-connect-next") is None, "Notion 连上了：表单关上")
    notion = same_card("Notion 的卡片收完第一遍", "Notion", lambda k: k["status"]["kind"] == "ok" and k["recent"])
    c(all(r["link"].startswith("https://www.notion.so/p") for r in notion["connector"]["recent"]),
      f"Notion 收进了页面，带着工具返回的链接（{[r['title'] for r in notion['connector']['recent']]}）")

    # A server of the person's own: looked into only, the read-only tools only.
    st = sheet("自己的服务器：填地址", lambda s: s["step"] == "address", "steward-connect custom")
    st = sheet("自己的服务器：检测过", lambda s: s["step"] == "check" and s["flow"] and s["flow"]["signed"] == "done",
               f"steward-connect-set url {base}/custom", "steward-connect-next")
    st = sheet("自己的服务器：工具", lambda s: s["step"] == "tools", "steward-connect-next")
    tools = {t["name"]: t for t in st["flow"]["tools"]}
    locked = [n for n, t in tools.items() if not t.get("readOnly")]
    c(locked and not any(tools[n]["on"] for n in locked), f"没标只读的工具勾不上（{locked}）")
    shot(ctx, c, "steward-connect-tools", "应用：选工具的一步画出来了（steward-connect-tools.png）")
    sheet("自己的服务器：怎么用", lambda s: s["step"] == "use", "steward-connect-next")
    c(connect.do("steward-connect-next") is None, "自己的服务器连上了：表单关上")
    own = [s for s in server()["sources"] if s.get("connector") and s["connector"]["status"]["kind"] == "lookup"]
    c(len(own) == 1, "自己的服务器只查不收")
    mine = same_card("自己的服务器的卡片", own[0]["name"], lambda k: k["status"]["kind"] == "lookup")
    use = mine["connector"]["use"]
    c(use and use["collect"] is False and use["label"] == "也收" and use["line"].startswith("只查不收"),
      f"应用：自己的服务器的卡片上有「也收」开关，关着（{use}）")
    # The switch turned on, as the card's toggle does: collected from by what it wants; then off again.
    own_id = own[0]["id"]
    press(ctx, ["steward-source-open " + own_id, "steward-source " + own_id + ' {"uses": "collect"}'], "PUT", "/api/steward/sources/" + own_id, {"uses": "collect"})
    mine = same_card("自己的服务器切到也收", own[0]["name"], lambda k: k["use"]["collect"] and k["status"]["kind"] != "lookup")
    c(mine["connector"]["want"] and mine["connector"]["want"]["text"], f"切到也收后卡片上能改「想收什么」（{mine['connector']['want']}）")
    shot(ctx, c, "steward-connector-use", "应用：打开了「也收」的卡片画出来了（steward-connector-use.png）", "scroll-end")
    press(ctx, "steward-source " + own_id + ' {"uses": "lookup"}', "PUT", "/api/steward/sources/" + own_id, {"uses": "lookup"})
    mine = same_card("自己的服务器切回只查", own[0]["name"], lambda k: not k["use"]["collect"] and k["status"]["kind"] == "lookup")
    c(mine["connector"]["want"] is None, "切回只查后不再显示「想收什么」")

    # Signing GitHub out: its card says to sign in again, what it collected stays.
    press(ctx, "steward-sign-out " + gh["id"], "POST", f"/api/steward/sources/{gh['id']}/sign-out")
    gh = same_card("GitHub 退出登录", "GitHub", lambda k: k["status"]["kind"] == "login")
    c(gh["connector"]["status"]["line"].startswith("登录已失效"), f"退出后卡片说需要登录（{gh['connector']['status']['line']}）")
    c(f"点「{gh['connector']['signInAgain']}」" in gh["connector"]["status"]["problem"]["fix"], f"卡片说点哪个按钮，按钮就叫这个（{gh['connector']['status']['problem']['fix']}）")
    shot(ctx, c, "steward-connectors", "应用：四个连接的卡片画出来了（steward-connectors.png）", "open steward", "steward-tab sources")

    # The app password went nowhere but Gmail's sign-in file.
    secrets = os.path.join(ctx.home, "data", "secrets")
    # Programs only; one may have the alphabet in it.
    programs = os.path.join(ctx.home, "cache", "runtimes")
    files = [os.path.join(ctx.report, n) for n in ("janus-connectors.log", "app-connectors.log")]
    files += [os.path.join(dp, f) for dp, _, fs in os.walk(ctx.home) for f in fs if not dp.startswith((secrets, programs))]
    leaked = []
    for p in files:
        if os.path.isfile(p):
            with open(p, "rb") as fh:
                if b"abcdefghijklmnop" in fh.read():
                    leaked.append(p)
    c(not leaked, f"应用专用密码没进日志、数据库和应用读到的视图（{leaked}）")
    wait(lambda: os.path.exists(log), "连接器的请求日志", 5)
    with open(log) as f:
        calls = f.read()
    c("create_issue" not in calls and "call github list_notifications" in calls, "只调了只读的工具，写东西的一个都没调")
    c("imap examine" in calls and "imap refused" not in calls, "邮件服务器只被读：只读打开，没有改动的命令")
