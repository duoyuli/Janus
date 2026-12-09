"""Pages an agent publishes for the person (docs/domains/20261209-artifacts.md)."""

from app import drawn
from lib import ApiError, http, wait
from scenarios import scenario


@scenario("artifacts")
def artifacts(ctx, c):
    """Artifacts：对话里的 Agent 用 janus.publish_artifact 发布一页 HTML，对话里在发布处有一张卡片，写着标题、版本、文件数；应用在隔离的窗口里打开，页面的样式表和脚本都生效；再发布一次得到 v2，旧卡片写着已有新版本，窗口里能切换版本；在窗口里写的意见作为消息发给发布它的 Agent；页面的文件只给带本机令牌的应用"""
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

    # The page's files are the app's alone: without the local token, or outside the version, nothing.
    base = f"/api/runs/{chat}/artifacts/{artifact}"
    status, body, headers = http(ctx.addr, "GET", f"{base}/1/index.html", raw=True)
    c(status == 200 and "季度报告 v1" in body.decode() and {k.lower(): v for k, v in headers.items()}.get("content-security-policy", "").startswith("sandbox allow-scripts"),
      "带本机令牌的应用读到页面，响应带着沙箱的 CSP")
    for path, local, code, what in ((f"{base}/1/index.html", False, 401, "不带本机令牌"), (f"{base}/1/..%2F..%2Fsecret", True, 404, "跳出版本目录"),
                                    (f"{base}/1/.version.json", True, 404, "版本的记录")):
        try:
            http(ctx.addr, "GET", path, raw=True, local=local)
            got = 200
        except ApiError as e:
            got = e.code
        c(got == code, f"{what}读不到（{got}）")

    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [(a["title"], a["meta"], a["status"]) for a in r["artifacts"]] == [(a["title"], a["meta"], "") for a in served],
               "对话里的卡片和服务端一致")
        st = ctx.app.until(lambda s: (s.get("artifactWindow") or {}).get("page", "").find("季度报告 v1") >= 0,
                           "点「打开」后窗口里显示页面", f"open run:{chat}", "artifact-open")
        w = st["artifactWindow"]
        c(w["title"] == "季度报告" and w["version"] == 1 and "跑了" in w["page"] and not w["failed"],
          f"应用：在窗口里打开 v1，页面里的脚本运行了（{w['page'][:60]}）")
        ctx.app.do("window 季度报告", f"shot {chat}-artifact", "window ")
        c(drawn(ctx.app.picture(f"{chat}-artifact")), f"应用：Artifact 的窗口画出来了（{chat}-artifact.png）")

    h.act("message", agent="lead", text="[artifact] 改一下")
    wait(lambda: len(published()) == 2, "Agent 发布 v2", 60)
    second = published()[1]["data"]
    c(second["artifact"] == artifact and second["version"] == 2, f"再发布得到同一个 Artifact 的 v2（{second['version']}）")
    served = cards()
    c([a.get("status", "") for a in served] == ["已有新版本 v2", ""] and all(a["newest"] == 2 for a in served),
      f"服务端：v1 的卡片写着已有新版本（{[a.get('status') for a in served]}）")

    note = "标题再大一点"
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [a["status"] for a in r["artifacts"]] == ["已有新版本 v2", ""], "v1 的卡片写着已有新版本，和服务端一致")
        ctx.app.do(f"open run:{chat}", f"shot {chat}-cards")
        c(drawn(ctx.app.picture(f"{chat}-cards")), f"应用：对话里的两张卡片画出来了（{chat}-cards.png）")
        st = ctx.app.until(lambda s: "季度报告 v2" in (s.get("artifactWindow") or {}).get("page", ""), "从 v2 的卡片打开到 v2",
                           f"open run:{chat}", "artifact-open 2")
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
