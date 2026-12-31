"""Pages an agent publishes for the person."""

import json

from app import drawn
from lib import ApiError, http, local_token, subtask, wait
from scenarios import scenario


def opened(st, record):
    """The Artifact pages of `record` the app opened in the browser, oldest first, out of every link it
    opened (`opened`, kept by the driver's effects): an app goes from one scenario to the next, and opens
    what is published in the others that run meanwhile too."""
    return [u for u in st.get("opened", []) if "/artifact/" in u and f"/{record}/" in u]


def token_of(link):
    """The key in the address of a page's frame."""
    return link.rstrip("/").rsplit("/", 1)[1]


def page_html(ctx, run, card):
    """Where the page of `card` opens in the browser, at its newest version, and what it says."""
    link = ctx.api("GET", f"{ctx.at(run)}/artifacts/{card['artifact']}/link")["path"]
    return link, http(ctx.addr, "GET", f"{link}index.html", raw=True, local=False)[1].decode()


def other_devices(ctx, c, chat, link, newest):
    """Another device: the pages by their links and nothing else, for as long as the switch is on; nothing at all
    where the system has no such feature. The listener for it is kept off the network in tests (`Server`), at the
    server's own port."""
    base = f"{ctx.at(chat)}/artifacts/{newest.split('/')[4]}"
    elsewhere = f"[::1]:{ctx.addr.rsplit(':', 1)[1]}"

    def there(method, path, body=None, **headers):
        try:
            return http(elsewhere, method, path, body, raw=True, headers=headers)[0]
        except ApiError as e:
            return e.code
        except OSError:
            return None
    if not ctx.api("GET", "/api/meta")["system"]["features"]["otherDevices"]:
        off = ctx.api("GET", f"{base}/devices?lang=zh")
        c(there("GET", newest) is None and off["list"] == [] and "还不能让别的设备打开" in off["about"], f"这个系统上还没有这项：别的设备连不上，也没有链接（{off}）")
        return
    c(there("GET", newest) == 200 and there("GET", f"{link}index.html") == 200, "别的设备有链接就打得开，新旧版本都行，不用令牌")
    c(there("GET", f"{newest}_lib/chart.js") == 200 and there("GET", f"{newest}_lib/none.js") == 404, "别的设备上页面也能加载 Janus 自带的库")
    token = {"Authorization": f"Bearer {local_token(ctx.home)}"}
    got = {p: there("GET", p, **token) for p in ("/api/meta", f"{ctx.at(chat)}", f"{base}/link", f"/mcp/solo/{chat}/x/lead", "/oauth/steward/callback?code=c&state=s", f"{link}.devices", link.replace(token_of(link), "0" * 32))}
    c(set(got.values()) == {404}, f"别的设备够不到接口、看板和登录回来的地址，钥匙不对也打不开，带着本机令牌也一样（{got}）")
    c(there("POST", link, {"comments": [{"kind": "comment", "text": "别的设备写的"}]}, Origin=f"http://{elsewhere}") == 403, "别的设备发不了评论")
    links = ctx.api("GET", f"{base}/devices?lang=zh")
    c(links["about"] and all(x["url"] == f"http://{x['host']}:{ctx.addr.rsplit(':', 1)[1]}{newest}" for x in links["list"]),
      f"给别的设备用的链接写明是哪个网络，打开最新一版（{links}）")
    if ctx.app:
        st = ctx.app.until(lambda s: s.get("artifactLinks"), "点卡片上的手机图标列出链接", f"open {ctx.owner(chat)}:{chat}", "artifact-links 2")
        c(st["artifactLinks"] == links, f"应用：卡片列出的链接和服务端一致（{st['artifactLinks']}）")
        ctx.app.do(f"shot {chat}-links")
        c(drawn(ctx.app.picture(f"{chat}-links")), f"应用：拿链接的弹层画出来了（{chat}-links.png）")
        if links["list"]:
            st = ctx.app.do("artifact-link-copy 0")
            c(st["feedback"]["clipboard"] == links["list"][0]["url"] and not st["artifactLinks"], "应用：点「复制链接」后链接在剪贴板上，弹层收起")
        st = ctx.app.until(lambda s: (s.get("otherDevices") or {}).get("enabled") is True, "设置里读到开关", "open settings:general")
        c(st["otherDevices"] == ctx.api("GET", "/api/other-devices?lang=zh"), f"应用：「在别的设备上看 Artifact」默认打开，说明和服务端一致（{st['otherDevices']}）")
        ctx.app.do("shot other-devices")
        c(drawn(ctx.app.picture("other-devices")), "应用：设置 › 通用里的这一行画出来了（other-devices.png）")
        st = ctx.app.do("other-devices off")
        c(st["otherDevices"]["enabled"] is False, "应用：关掉开关")
    else:
        ctx.api("PUT", "/api/other-devices", {"enabled": False})
    c(there("GET", newest) is None and http(ctx.addr, "GET", newest, raw=True, local=False)[0] == 200, "关掉后别的设备连不上，这台 Mac 照常打开")
    off = ctx.api("GET", f"{base}/devices?lang=zh")
    c(off["list"] == [] and "设置 › 通用" in off["about"], f"关掉后没有链接，写明在哪里打开（{off}）")
    if ctx.app:
        ctx.app.do("other-devices on", "close-sheet", f"open {ctx.owner(chat)}:{chat}")
    else:
        ctx.api("PUT", "/api/other-devices", {"enabled": True})
    c(there("GET", newest) == 200, "再打开就又能看")


@scenario("artifacts")
def artifacts(ctx, c):
    """Artifacts：对话里的 Agent 用 janus.publish_artifact 发布一页 HTML，应用随即在浏览器里打开它，对话里在发布处有一张卡片，写着标题、版本、文件数；地址打开的是 Janus 的外壳，页面在外壳里的沙箱 iframe 中，带着 Janus 放进去的脚本；地址不带本机令牌也能打开，换个版本号打不开；卡片只有「打开」，在浏览器里打开；在 v1 基础上再发布一次得到 v2，也自动打开，旧卡片写着最新的是 v2，点「打开」打开的也是 v2，外壳列出两版各自的地址，旧版的写着正在看第几版；外壳发出的一批评论和表单作为一条消息发给发布它的 Agent，页面自己的脚本和别的网站发不了；别的设备有链接就能看，够不到别的接口、发不了评论，卡片上能复制给它的链接，在设置里关掉后连不上；团队任务的负责人把报告发布成 Artifact，交付卡片列出它、点「打开」在浏览器里打开；还有子任务时卡片照常显示负责人的结论；页面引用的自带库从 Janus 加载，发布的回答带着自检发现的问题（浏览器里的评论和表单见 Artifact 页面测试）"""
    t = ctx.team("artifacts", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat = h.id

    def published():
        return h.has("artifact.published")

    def cards():
        view = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")
        rows = view["sessions"]["member:lead"]["rows"]
        return [view["lines"][str(r["seq"])] for r in rows if r["kind"] == "item" and view["lines"].get(str(r["seq"]), {}).get("kind") == "artifact"]

    h.act("message", member="lead", text="[artifact] 做一份季度报告")
    wait(lambda: ctx.replied(chat, "[artifact] 做一份季度报告"), "Agent 发布后回复", 60)
    first = published()
    c(len(first) == 1 and first[0]["data"]["version"] == 1 and first[0]["data"]["files"] == 2,
      f"Agent 经工具发布了 v1，两个文件（{[e['data'] for e in first]}）")
    artifact = first[0]["data"]["artifact"]
    served = cards()
    c(len(served) == 1 and served[0]["title"] == "季度报告" and served[0]["meta"].startswith("v1 · 2 个文件")
      and "status" not in served[0], f"服务端：对话里在发布处有一张卡片（{served}）")

    # Only the app gets the artifact's address; whoever holds it opens the version it names.
    base = f"{ctx.at(chat)}/artifacts/{artifact}"
    link = ctx.api("GET", f"{base}/link")["path"]
    c(link.startswith(f"/artifact/solo/{chat}/{artifact}/1/") and link.endswith("/"), f"应用拿到 v1 外壳的地址（{link}）")
    status, body, headers = http(ctx.addr, "GET", link, raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    shell = body.decode()
    c(status == 200 and "<title>季度报告 · v1</title>" in shell and "发给 Agent" in shell
      and lower.get("content-security-policy", "").startswith("default-src 'none'; script-src 'nonce-")
      and "frame-ancestors 'none'" in lower.get("content-security-policy", ""), "浏览器不带令牌打开地址读到 Janus 的外壳，只运行自己带 nonce 的脚本，不能被别的页面嵌入")
    status, body, headers = http(ctx.addr, "GET", f"{link}index.html", raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    page = body.decode()
    c(status == 200 and "季度报告 v1" in page and "window.janus" in page and page.index("window.janus") < page.index("<h1")
      and lower.get("content-security-policy", "").startswith("sandbox allow-scripts") and lower.get("referrer-policy") == "no-referrer",
      "外壳里的页面带着沙箱的 CSP，Janus 的脚本在页面自己的脚本之前，不把地址传给别的网站")
    status, lib, headers = http(ctx.addr, "GET", f"{link}_lib/chart.js", raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    c(status == 200 and b"Chart" in lib and lower.get("content-type", "").startswith("text/javascript") and lower.get("access-control-allow-origin") == "*",
      f"页面引用的图表库由 Janus 提供，不联网也有（{len(lib)} 字节）")
    checked = [json.loads(line.split(" ", 2)[2]) for line in t.fake.calls().splitlines() if line.startswith("artifact checked ")]
    c(any(len(found) == 1 and "viewport" in found[0] and "_lib" not in found[0] for found in checked), f"发布的回答告诉 Agent 自检发现页面没有 viewport，没有别的问题（{checked}）")
    folder = link
    token = token_of(folder)
    for path, local, code, what in ((f"{base}/link", False, 401, "不带本机令牌要地址"), (f"{folder}..%2F..%2Fsecret", False, 404, "跳出版本目录"),
                                    (f"{folder}.version.json", False, 404, "版本的记录"), (link.replace(token, "0" * len(token)), False, 404, "编造的地址"),
                                    (link.replace("/1/", "/2/"), False, 404, "拿 v1 的地址开别的版本"),
                                    (f"{link.replace('/1/', '/2/')}index.html", False, 404, "拿 v1 的地址开别的版本的页面")):
        try:
            http(ctx.addr, "GET", path, raw=True, local=local)
            got = 200
        except ApiError as e:
            got = e.code
        c(got == code, f"{what}不行（{got}）")

    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [(a["title"], a["meta"], a["status"]) for a in r["artifacts"]] == [(a["title"], a["meta"], "") for a in served],
               "对话里的卡片和服务端一致")
        st = ctx.app.until(lambda s: any(u.endswith(link) for u in opened(s, chat)), "发布后应用在浏览器里打开 v1")
        c(opened(st, chat)[0].endswith(link), f"应用：发布后自动在浏览器里打开 v1（{opened(st, chat)}）")
        st = ctx.app.until(lambda s: len(opened(s, chat)) == 2, "点「打开」再在浏览器里打开", f"open {ctx.owner(chat)}:{chat}", "artifact-open")
        c(opened(st, chat)[1].endswith(link), "应用：卡片的「打开」在浏览器里打开它")

    h.act("message", member="lead", text="[artifact] 改一下")
    wait(lambda: len(published()) == 2, "Agent 发布 v2", 60)
    second = published()[1]["data"]
    c(second["artifact"] == artifact and second["version"] == 2, f"在 v1 上再发布得到同一个 Artifact 的 v2（{second['version']}）")
    newest = ctx.api("GET", f"{base}/link")["path"]
    now = json.loads(http(ctx.addr, "GET", f"{link}.versions", raw=True, local=False)[1])
    c("正在看 v1，最新的是 v2" in http(ctx.addr, "GET", link, raw=True, local=False)[1].decode() and now["older"] == "正在看 v1，最新的是 v2",
      "v1 的外壳写着正在看 v1，最新的是 v2")
    c([(v["version"], v["path"], v["description"]) for v in now["list"]] == [(2, newest, "第 2 版"), (1, link, "第 1 版")] and "/2/" in newest,
      f"外壳列出两版，新的在上，各有自己的地址；应用拿到的是最新一版的（{now['list']}）")
    try:
        http(ctx.addr, "GET", f"{link}.versions", raw=True, local=False, headers={"Origin": "null"})
        got = 200
    except ApiError as e:
        got = e.code
    c(got == 403, f"页面自己的脚本读不到别的版本的地址（{got}）")
    if ctx.app:
        st = ctx.app.until(lambda s: any("/2/" in u for u in opened(s, chat)), "发布 v2 后应用在浏览器里打开它")
        c(opened(st, chat)[-1].endswith(newest), "应用：v2 发布后也自动在浏览器里打开")
    served = cards()
    c([a.get("status", "") for a in served] == ["最新的是 v2，打开看最新版", ""] and all(a["newest"] == 2 for a in served),
      f"服务端：v1 的卡片写着最新的是 v2（{[a.get('status') for a in served]}）")

    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [a["status"] for a in r["artifacts"]] == ["最新的是 v2，打开看最新版", ""], "v1 的卡片写着最新的是 v2，和服务端一致")
        before = len(opened(ctx.app.do(f"open {ctx.owner(chat)}:{chat}"), chat))
        st = ctx.app.until(lambda s: len(opened(s, chat)) > before, "点 v1 卡片的「打开」", "artifact-open 1")
        c(opened(st, chat)[-1].endswith(newest), f"应用：v1 的旧卡片打开的也是最新的 v2（{opened(st, chat)[-1]}）")
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-cards")
        c(drawn(ctx.app.picture(f"{chat}-cards")), f"应用：对话里的两张卡片画出来了（{chat}-cards.png）")

    other_devices(ctx, c, chat, link, newest)

    # What the person leaves on v1's page goes from its frame, as one message to the agent.
    comments = {"comments": [{"kind": "comment", "text": "标题再大一点", "anchor": {"selector": "#t", "quote": "", "html": '<h1 id="t">季度报告 v1</h1>'}},
                       {"kind": "form", "label": "确认", "data": {"owner": "王五"}}]}
    own = f"http://{ctx.addr}"
    for origin, what in (("null", "页面自己的脚本（不透明的源）"), ("https://evil.example", "别的网站")):
        try:
            http(ctx.addr, "POST", link, comments, local=False, headers={"Origin": origin})
            got = 200
        except ApiError as e:
            got = e.code
        c(got == 403, f"{what}发不了评论（{got}）")
    http(ctx.addr, "POST", link, comments, local=False, headers={"Origin": own})
    said = (f"用户在你发布的 Artifact「季度报告」（{artifact} v1，最新的是 v2）的页面上发来 1 条评论和 1 份表单：\n\n"
            f"评论 1 · 在 `#t` 上\n元素：`<h1 id=\"t\">季度报告 v1</h1>`\n标题再大一点\n\n表单「确认」\n```json\n{{\n  \"owner\": \"王五\"\n}}\n```")
    wait(lambda: ctx.replied(chat, said.split("\n")[0]), "Agent 收到评论并回复", 60)
    c(any(e["data"].get("text") == said for e in h.has("user.message")), "外壳发来的评论和表单作为一条用户消息发给发布它的 Agent，写明是哪一页的哪一版、评论在哪里")
    ctx.api("DELETE", ctx.at(chat))

    # A team's lead whose delivery is a report publishes it: the delivery card is the conclusion and the page's card.
    run = t.run("写一份季度报告")
    run.lead()
    delivered = run.finish("## 结论\n季度报告写好了，见报告「季度报告」。 [artifact]")["data"]
    report = next(e for e in run.has("artifact.published"))["data"]
    c(report["version"] == 1 and "季度报告" in delivered["headline"], f"负责人把报告发布成 Artifact，回复只写结论（{delivered['headline']}）")
    changes = ctx.api("GET", f"{ctx.at(run.id)}/view")["page"]["changes"]
    served = changes["reports"]
    c([(x["artifact"], x["version"], x["title"]) for x in served] == [(report["artifact"], 1, "季度报告")] and served[0]["meta"].startswith("v1 · "),
      f"服务端：交付列出负责人这一轮发布的报告，和对话里的卡片一样（{served}）")

    def shown(cards):
        return [{k: x[k] for k in ("artifact", "version", "title")} for x in cards]
    if ctx.app:
        link = ctx.api("GET", f"{ctx.at(run.id)}/artifacts/{report['artifact']}/link")["path"]
        ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("reports") == shown(served) and r["review"]["headline"] == delivered["headline"], "交付卡片是结论加报告的卡片，和服务端一致", pages=("page talk",))
        st = ctx.app.until(lambda s: any(u.endswith(link) for u in opened(s, run.id)), "负责人发布报告后应用在浏览器里打开它")
        c(True, "应用：负责人发布的报告也自动在浏览器里打开")
        before = len(opened(st, run.id))
        st = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "report-open")
        st = ctx.app.until(lambda s: len(opened(s, run.id)) > before, "点交付卡片上报告的「打开」")
        c(opened(st, run.id)[-1].endswith(link), "应用：交付卡片上报告的「打开」在浏览器里打开它")
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk", f"shot {run.id}-report")
        c(drawn(ctx.app.picture(f"{run.id}-report")), f"应用：带报告的交付卡片画出来了（{run.id}-report.png）")

    # Beside other work: the same card. A small code change with no page is as good a delivery.
    t = ctx.team("artifacts-beside", members=("m1",))
    run = t.run("做一个原型")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    delivered = run.finish("## 结论\n原型做好了，支付还没接。 [artifact]")["data"]
    changes = ctx.api("GET", f"{ctx.at(run.id)}/view")["page"]["changes"]
    c(len(changes["reports"]) == 1, "服务端：有子任务的一轮也列出负责人发布的页面")
    if ctx.app:
        ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("reports") == shown(changes["reports"])
               and r["review"]["headline"] == delivered["headline"], "有子任务时交付卡片也是结论加页面的卡片", pages=("page talk",))
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk", f"shot {run.id}-beside")
        c(drawn(ctx.app.picture(f"{run.id}-beside")), f"应用：结论和页面都在的交付卡片画出来了（{run.id}-beside.png）")

    t = ctx.team("artifacts-none", members=("m1",), script={"T1": ["write:notes.md"]})
    run = t.run("改一处代码")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    delivered = run.finish("## 结论\n改好了。")["data"]
    page = ctx.api("GET", f"{ctx.at(run.id)}/view")["page"]
    c(page["changes"]["reports"] == [] and page["issuesPage"] is None and page["changes"]["diff"] and not run.has("artifact.published"),
      "只改了代码的交付没有页面，也没有要列的问题")
    if ctx.app:
        ctx.ui(c, run.id, lambda r, s: r.get("review") and r["review"]["reports"] == [] and r["review"]["issuesPage"] is None
               and r["review"]["headline"] == delivered["headline"] and r["review"]["files"] == page["changes"]["files"] != "",
               "只改了代码的交付卡片是结论加看改动", pages=("page talk",))
