"""Pages an agent publishes for the person (docs/domains/20261209-artifacts.md)."""

from app import drawn
from lib import ApiError, http, wait
from scenarios import scenario


@scenario("artifacts")
def artifacts(ctx, c):
    """Artifacts：对话里的 Agent 用 janus.publish_artifact 发布一页 HTML，应用随即在浏览器里打开它，对话里在发布处有一张卡片，写着标题、版本、文件数；页面的地址不带本机令牌也能打开，只开这一版；卡片的「打开」在浏览器里打开，「写意见」在应用的窗口里打开，页面的样式表和脚本都生效；再发布一次得到 v2，也自动打开，旧卡片写着已有新版本，窗口里能切换版本；在窗口里写的意见作为消息发给发布它的 Agent；团队任务的负责人把报告发布成 Artifact，交付卡片列出它、点「打开」在浏览器里打开"""
    t = ctx.team("artifacts", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat = h.id

    def published():
        return h.has("artifact.published")

    def cards():
        view = ctx.api("GET", f"/api/runs/{chat}/view?session=agent:lead")
        rows = view["sessions"]["agent:lead"]["rows"]
        return [view["lines"][str(r["seq"])] for r in rows if r["kind"] == "item" and view["lines"].get(str(r["seq"]), {}).get("kind") == "artifact"]

    h.act("message", agent="lead", text="[artifact] 做一份季度报告")
    wait(lambda: ctx.replied(chat, "[artifact] 做一份季度报告"), "Agent 发布后回复", 60)
    first = published()
    c(len(first) == 1 and first[0]["data"]["version"] == 1 and first[0]["data"]["files"] == 2,
      f"Agent 经工具发布了 v1，两个文件（{[e['data'] for e in first]}）")
    artifact = first[0]["data"]["artifact"]
    served = cards()
    c(len(served) == 1 and served[0]["title"] == "季度报告" and served[0]["meta"].startswith("v1 · 2 个文件")
      and "status" not in served[0], f"服务端：对话里在发布处有一张卡片（{served}）")

    # Only the app gets a version's address; whoever holds it opens that version, and nothing else.
    base = f"/api/runs/{chat}/artifacts/{artifact}"
    link = ctx.api("GET", f"{base}/1/link")["path"]
    c(link.startswith(f"/artifact/{chat}/{artifact}/1/") and link.endswith("/index.html"), f"应用拿到 v1 页面的地址（{link}）")
    status, body, headers = http(ctx.addr, "GET", link, raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    c(status == 200 and "季度报告 v1" in body.decode() and lower.get("content-security-policy", "").startswith("sandbox allow-scripts")
      and lower.get("referrer-policy") == "no-referrer", "浏览器不带令牌打开地址读到页面，响应带着沙箱的 CSP，不把地址传给别的网站")
    folder = link[: -len("index.html")]
    token = folder.rstrip("/").rsplit("/", 1)[1]
    for path, local, code, what in ((f"{base}/1/link", False, 401, "不带本机令牌要地址"), (f"{folder}..%2F..%2Fsecret", False, 404, "跳出版本目录"),
                                    (f"{folder}.version.json", False, 404, "版本的记录"), (link.replace(token, "0" * len(token)), False, 404, "编造的地址"),
                                    (link.replace("/1/", "/2/"), False, 404, "拿 v1 的地址开别的版本")):
        try:
            http(ctx.addr, "GET", path, raw=True, local=local)
            got = 200
        except ApiError as e:
            got = e.code
        c(got == code, f"{what}不行（{got}）")

    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [(a["title"], a["meta"], a["status"]) for a in r["artifacts"]] == [(a["title"], a["meta"], "") for a in served],
               "对话里的卡片和服务端一致")
        st = ctx.app.until(lambda s: any(u.endswith(link) for u in s.get("artifactsOpened", [])), "发布后应用在浏览器里打开 v1")
        c(st["artifactsOpened"][0].endswith(link), f"应用：发布后自动在浏览器里打开 v1（{st['artifactsOpened']}）")
        st = ctx.app.until(lambda s: len(s.get("artifactsOpened", [])) == 2, "点「打开」再在浏览器里打开", f"open run:{chat}", "artifact-open")
        c(st["artifactsOpened"][1].endswith(link), "应用：卡片的「打开」在浏览器里打开这一版")
        st = ctx.app.until(lambda s: (s.get("artifactWindow") or {}).get("page", "").find("季度报告 v1") >= 0,
                           "点「写意见」后窗口里显示页面", "artifact-notes")
        w = st["artifactWindow"]
        c(w["title"] == "季度报告" and w["version"] == 1 and "跑了" in w["page"] and not w["failed"],
          f"应用：在窗口里打开 v1，页面里的脚本运行了（{w['page'][:60]}）")
        ctx.app.do("window 季度报告", f"shot {chat}-artifact", "window ")
        c(drawn(ctx.app.picture(f"{chat}-artifact")), f"应用：Artifact 的窗口画出来了（{chat}-artifact.png）")

    h.act("message", agent="lead", text="[artifact] 改一下")
    wait(lambda: len(published()) == 2, "Agent 发布 v2", 60)
    second = published()[1]["data"]
    c(second["artifact"] == artifact and second["version"] == 2, f"再发布得到同一个 Artifact 的 v2（{second['version']}）")
    if ctx.app:
        st = ctx.app.until(lambda s: any("/2/" in u for u in s.get("artifactsOpened", [])), "发布 v2 后应用在浏览器里打开它")
        c(st["artifactsOpened"][-1].endswith(ctx.api("GET", f"{base}/2/link")["path"]), "应用：v2 发布后也自动在浏览器里打开")
    served = cards()
    c([a.get("status", "") for a in served] == ["已有新版本 v2", ""] and all(a["newest"] == 2 for a in served),
      f"服务端：v1 的卡片写着已有新版本（{[a.get('status') for a in served]}）")

    note = "标题再大一点"
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [a["status"] for a in r["artifacts"]] == ["已有新版本 v2", ""], "v1 的卡片写着已有新版本，和服务端一致")
        ctx.app.do(f"open run:{chat}", f"shot {chat}-cards")
        c(drawn(ctx.app.picture(f"{chat}-cards")), f"应用：对话里的两张卡片画出来了（{chat}-cards.png）")
        st = ctx.app.until(lambda s: "季度报告 v2" in (s.get("artifactWindow") or {}).get("page", ""), "从 v2 的卡片打开到 v2",
                           f"open run:{chat}", "artifact-notes 2")
        c(st["artifactWindow"]["newest"] == 2, "应用：窗口的版本选择到 v2 为止")
        st = ctx.app.until(lambda s: "季度报告 v1" in (s.get("artifactWindow") or {}).get("page", ""), "切回 v1", "artifact-version 1")
        c(True, "应用：在窗口里切回 v1，页面换成 v1")
        st = ctx.app.until(lambda s: (s.get("artifactWindow") or {}).get("sent") == "已把意见发给 Agent", "意见发出", f"artifact-note {note}")
        c(True, "应用：在窗口里写的意见发出")
    else:
        ctx.api("POST", f"{base}/feedback", {"version": 1, "text": note})
    said = f"关于你发布的 Artifact「季度报告」（{artifact} v1），用户的意见：\n{note}"
    wait(lambda: ctx.replied(chat, said), "Agent 收到意见并回复", 60)
    c(any(e["data"].get("text") == said for e in h.has("user.message")), "意见作为用户的消息发给发布它的 Agent，写明是哪一页的哪一版")
    ctx.api("DELETE", f"/api/runs/{chat}")

    # A team's lead whose delivery is a report publishes it; the delivery card lists and opens it.
    run = t.run("写一份季度报告")
    run.lead()
    delivered = run.finish("## 结论\n季度报告写好了，见报告「季度报告」。 [artifact]")["data"]
    report = next(e for e in run.has("artifact.published"))["data"]
    c(report["version"] == 1 and "季度报告" in delivered["headline"], f"负责人把报告发布成 Artifact，回复只写结论（{delivered['headline']}）")
    changes = ctx.api("GET", f"/api/runs/{run.id}/view")["page"]["changes"]
    served = changes["reports"]
    c(served == [{"artifact": report["artifact"], "version": 1, "title": "季度报告"}], f"服务端：交付列出负责人这一轮发布的报告（{served}）")
    c(changes["reportOnly"], "服务端：这一轮只交付了报告，卡片用报告呈现结果")
    if ctx.app:
        link = ctx.api("GET", f"/api/runs/{run.id}/artifacts/{report['artifact']}/1/link")["path"]
        ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("reports") == served and r["review"].get("reportOnly"), "交付卡片用报告代替结论，列出的报告和服务端一致", pages=("page board",))
        st = ctx.app.until(lambda s: any(u.endswith(link) for u in s.get("artifactsOpened", [])), "负责人发布报告后应用在浏览器里打开它")
        c(True, "应用：负责人发布的报告也自动在浏览器里打开")
        before = len(st["artifactsOpened"])
        st = ctx.app.do(f"open run:{run.id}", "report-open")
        st = ctx.app.until(lambda s: len(s.get("artifactsOpened", [])) > before, "点交付卡片上报告的「打开」")
        c(st["artifactsOpened"][-1].endswith(link), "应用：交付卡片上报告的「打开」在浏览器里打开它")
        ctx.app.do("artifact-close", f"open run:{run.id}", "page board", f"shot {run.id}-report")
        c(drawn(ctx.app.picture(f"{run.id}-report")), f"应用：带报告的交付卡片画出来了（{run.id}-report.png）")
