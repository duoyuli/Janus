"""Pages an agent publishes for the person."""

import base64
import http.client
import io
import json
import os
import re
import threading
import zipfile

from app import drawn
from lib import ApiError, http as ask, local_token, subtask, wait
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
    return link, ask(ctx.addr, "GET", f"{link}index.html", raw=True, local=False)[1].decode()


def refusal(call):
    """The status `call` was answered with: 200 when it was not refused."""
    try:
        call()
        return 200
    except ApiError as e:
        return e.code


def told_to(html):
    """What a frame was served with, for its script to draw."""
    return json.loads(re.search(r'id="janus-page"[^>]*>(.*?)</script>', html, re.S).group(1))


class Frame:
    """A page's frame as the browser opened it at `link`: what it was served with, and what it asks for with its key."""

    def __init__(self, ctx, link):
        self.addr, self.link = ctx.addr, link
        self.data = told_to(ask(ctx.addr, "GET", link, raw=True, local=False)[1].decode())
        self.key = {"x-janus-frame": self.data["key"]}
        self.threads = {}

    def get(self, name):
        return ask(self.addr, "GET", self.link + name, raw=True, local=False, headers=self.key)[1]

    def act(self, what, **headers):
        """What the person did; the comments after it are in `threads`."""
        sent = {**self.key, "Origin": f"http://{self.addr}", **headers}
        now = json.loads(ask(self.addr, "POST", f"{self.link}.comments", what, raw=True, local=False, headers=sent)[1])
        self.take(now)
        return now["done"]

    def take(self, now):
        self.threads, self.unsent = {t["id"]: t for t in now["comments"]["threads"]}, now["comments"]["unsent"]

    def follow(self):
        """Listen as the frame does while it is in front of the person and shows the newest version; what it was told
        comes in `told`, until `close`."""
        self.told = []
        self.live = http.client.HTTPConnection(self.addr, timeout=120)
        self.live.request("GET", f"{self.link}.live?follows=true", headers=self.key)
        stream = self.live.getresponse()
        assert stream.status == 200, stream.status

        def read():
            try:
                for line in stream:
                    if line.startswith(b"data:"):
                        self.told.append(json.loads(line[5:]))
            except (OSError, ValueError, AttributeError, http.client.HTTPException):
                pass  # closed
        threading.Thread(target=read, daemon=True).start()
        wait(lambda: self.told, "外壳收到页面上的评论", 10)

    def close(self):
        self.live.sock.shutdown(2)
        self.live.close()


def stages(frame):
    return {n: (t["stage"] or {}).get("kind") for n, t in frame.threads.items()}


def comments(ctx, c, fake, h, artifact, link):
    """What the person writes on v1's page, sent all at once and one alone, and what the agent answers there."""
    chat = h.id
    first = Frame(ctx, link)
    spot = {"path": "#t", "label": "h1", "quote": "季度报告 v1", "html": '<h1 id="t">', "x": 0.5, "y": 0.5}
    start = {"do": "start", "anchor": spot, "text": "标题再大一点"}
    own = f"http://{ctx.addr}"
    # Whoever is not the frame writes and reads nothing: the page's own scripts, another site with the right key, one
    # that says nothing of where it comes from, and the frame's address with a wrong key or none.
    for headers, what in (({"Origin": "null"}, "页面自己的脚本（不透明的源）"), ({"Origin": "https://evil.example"}, "别的网站"),
                          ({"Origin": own, "x-janus-frame": "0" * 32}, "钥匙不对的"), ({"Origin": own, "x-janus-frame": ""}, "没有钥匙的")):
        got = refusal(lambda h=headers: first.act(start, **h))
        c(got == 403, f"{what}写不了评论（{got}）")
    got = refusal(lambda: ask(ctx.addr, "POST", f"{link}.comments", start, local=False, headers=first.key))
    c(got == 403, f"不写明来自哪里的请求写不了评论（{got}）")
    for name in (".live", ".source", ".changes?from=1&to=2", ".export?as=zip"):
        got = refusal(lambda n=name: ask(ctx.addr, "GET", link + n, raw=True, local=False))
        c(got == 403, f"没有钥匙读不到 {name}（{got}）")
    c(not h.has("user.message", text="标题再大一点"), "被拒绝的一条都没有存下或发出")

    # Written on a spot, on an area and on the whole page, and kept; then all of it at once, with a form.
    said = len(h.has("user.message"))
    c(first.act(start) == {"thread": 1}, "在标题上写一条评论，编号是 1")
    first.act({"do": "start", "anchor": {**spot, "path": "#summary", "label": "p", "quote": "", "html": "", "w": 0.5, "h": 1}, "text": "这一块换成图"})
    first.act({"do": "start", "text": "整体再短一些"})
    first.act({"do": "edit", "thread": 3, "entry": 3, "text": "整体短一半"})
    again = Frame(ctx, link)
    again.act({"do": "resolve", "thread": 2, "resolved": True})
    c(again.unsent == 2 and [t["entries"][0]["text"] for t in again.threads.values()] == ["标题再大一点", "这一块换成图", "整体短一半"]
      and again.threads[3]["entries"][0]["edited"] and len(h.has("user.message")) == said,
      f"评论存在服务端，换个窗口也在；解决了的不算要发的，都还没发给 Agent（{again.threads}）")
    first.act({"do": "resolve", "thread": 2, "resolved": False})
    first.act({"do": "send", "forms": [{"label": "确认", "data": {"owner": "王五"}}]})
    message = (f"用户在你发布的 Artifact「季度报告」（{artifact} v1，最新的是 v2）的页面上发来 3 条评论和 1 份表单：\n\n"
               "评论 #1 · 在 `#t` 上，那里写着「季度报告 v1」\n元素：`<h1 id=\"t\">`\n标题再大一点\n\n"
               "评论 #2 · 在 `#summary` 里框出的一块\n这一块换成图\n\n评论 #3 · 整个页面\n整体短一半\n\n"
               "表单 #4「确认」\n```json\n{\n  \"owner\": \"王五\"\n}\n```\n\n"
               "处理完用 publish_artifact 的 replies 按编号逐条回答，可以和新版本一起发，不用改页面时只给 replies。")
    wait(lambda: ctx.replied(chat, message.split("\n")[0]), "Agent 收到评论并回复", 60)
    got = [e["data"].get("text") for e in h.has("user.message")][said:]
    c(got == [message], f"三条评论和一份表单作为一条消息发给发布它的 Agent，写明是哪一版、每条的编号和位置（{got}）")
    first.act({"do": "resolve", "thread": 2, "resolved": True})
    c(stages(first) == {1: "unanswered", 2: None, 3: "unanswered", 4: "unanswered"} and first.unsent == 0
      and first.threads[1]["stage"]["again"] and "没有在这里回答" in first.threads[1]["stage"]["text"],
      f"Agent 处理完没有回答的写明，可以再发一次（{first.threads[1]['stage']}）")

    # With the newest in front of the person: a comment sent at once, answered with a new version, which shows there.
    newest = Frame(ctx, ctx.api("GET", f"{ctx.at(chat)}/artifacts/{artifact}/link")["path"])
    newest.follow()
    now = ctx.api("GET", f"{ctx.at(chat)}/artifacts/{artifact}/link")
    c(now["shown"] is True, "服务端：最新一版正开在用户面前")
    before = opened(ctx.app.do(), chat) if ctx.app else []
    newest.act({"do": "start", "text": "[hold] [artifact] [answer] [done] 换个配色", "send": True})
    wait(lambda: (newest.take(newest.told[-1]), stages(newest).get(5) == "working")[1], "外壳里写着正在处理", 30)
    c(newest.threads[5]["stage"]["text"].endswith("正在处理"), f"开着的页面上写明谁正在处理（{newest.threads[5]['stage']}）")
    with open(f"{fake.dir}/chat-go", "w"):
        pass
    wait(lambda: newest.told[-1]["versions"]["list"][0]["version"] == 3 and {t["id"]: t for t in newest.told[-1]["comments"]["threads"]}[5]["resolved"],
         "外壳收到新版本和回答", 60)
    newest.take(newest.told[-1])
    entries = [(e["by"], e["text"]) for e in newest.threads[5]["entries"]]
    c(entries == [("person", "[hold] [artifact] [answer] [done] 换个配色"), ("agent", "改好了：#5")],
      f"Agent 随 v3 回答了这一条、标为已解决，开着的页面不用刷新就收到（{entries}）")
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: len(r["artifacts"]) == 3, "v3 的卡片出现在对话里")
        c(opened(ctx.app.do(), chat) == before, "应用：最新一版正开着时，v3 不再多开一个标签页")
    newest.close()
    wait(lambda: not ctx.api("GET", f"{ctx.at(chat)}/artifacts/{artifact}/link")["shown"], "页面关掉后服务端知道", 20)

    # Answered with no new version; and one the agent broke off on.
    third = Frame(ctx, ctx.api("GET", f"{ctx.at(chat)}/artifacts/{artifact}/link")["path"])
    look = {"do": "resolve", "thread": 1, "resolved": True}
    third.act({"do": "reply", "thread": 5, "text": "[hold] [answer] [done] [stay] 再深一点", "send": True})
    c(not third.threads[5]["resolved"], "用户接着写，已解决的又打开")
    wait(lambda: (third.act(look), stages(third).get(5) == "working")[1], "Agent 正在处理接着写的那句", 60)
    # Sent while it works: it reads that once this turn is over, so what it answers and resolves until then is not that.
    third.act({"do": "reply", "thread": 5, "text": "[answer] 注明示例数据", "send": True})
    said = ["[hold] [answer] [done] [stay] 再深一点", "改好了：#5", "[answer] 注明示例数据", "收到：#5"]
    talk = lambda: [e["text"] for e in third.threads[5]["entries"]][2:]
    with open(f"{fake.dir}/chat-go", "w"):
        pass
    wait(lambda: (third.act(look), len(talk()) == 3)[1], "Agent 回答前一句", 60)
    t = third.threads[5]
    c(talk() == said[:3] and not t["resolved"] and t["unsent"] == 0 and stages(third)[5] == "waiting" and not t["stage"]["again"],
      f"排队中的那句还没被回答：Agent 标了已解决也不收起，仍写着等它处理（{talk()}，{t['stage']}）")
    with open(f"{fake.dir}/chat-go", "w"):
        pass
    wait(lambda: (third.act(look), len(talk()) == 4 and stages(third)[5] is None)[1], "Agent 读到后回答那一句", 60)
    c(talk() == said, f"每个回答紧跟着它答的那句（{talk()}）")
    c(not third.threads[5]["resolved"] and len(h.has("artifact.published")) == 3, "Agent 只回答、不出新版本")
    c([third.threads[n]["here"] for n in (1, 3, 5)] == [False, True, True] and third.threads[1]["home"] == 1,
      f"旧版上的评论：还等着回答的在最新一版上也显示，解决了的留在 v1（{[(n, t['here'], t['home']) for n, t in third.threads.items()]}）")
    third.act({"do": "start", "text": "[fail] 再加一张图", "send": True})
    wait(lambda: (third.act({"do": "resolve", "thread": 1, "resolved": True}), stages(third).get(6) == "failed")[1], "没处理成", 60)
    c("没处理成" in third.threads[6]["stage"]["text"] and third.threads[6]["stage"]["again"], f"没处理成的写明，可以再发一次（{third.threads[6]['stage']}）")

    # The looks into its versions, and a version kept as a file.
    files = {f["path"]: f["text"] for f in json.loads(third.get(".source"))["files"]}
    c(list(files) == ["index.html", "site.css"] and "季度报告 v3" in files["index.html"] and "window.janus" not in files["index.html"],
      f"查看源代码：发布时的原文，没有 Janus 加的脚本（{list(files)}）")
    rows = [(r["kind"], r["text"]) for f in json.loads(third.get(".changes?from=1&to=3"))["files"] for r in f["rows"]]
    c(any(k == "removed" and "季度报告 v1" in t for k, t in rows) and any(k == "added" and "季度报告 v3" in t for k, t in rows), "对比 v1 和 v3，列出改了哪些行")
    one = third.get(".export?as=html").decode()
    with zipfile.ZipFile(io.BytesIO(third.get(".export?as=zip"))) as z:
        c(sorted(z.namelist()) == ["_lib/LICENSES.txt", "_lib/chart.js", "index.html", "site.css"] and base64.b64encode(z.read("_lib/chart.js")).decode() in one,
          f"导出的 ZIP 有全部文件和用到的自带库，导出的 HTML 把图表库放在里面（{z.namelist()}）")
    c(base64.b64encode(b"h1 { color: #11845a }").decode() in one and "site.css" not in one and '="_lib/' not in one and "window.janus" in one, "导出的 HTML 不再引用旁边的文件，页面里调用 janus 的脚本照样往下跑")


def other_devices(ctx, c, chat, link, newest):
    """Another device: the pages by their links and nothing else, for as long as the switch is on; nothing at all
    where the system has no such feature. The listener for it is kept off the network in tests (`Server`), at the
    server's own port."""
    base = f"{ctx.at(chat)}/artifacts/{newest.split('/')[4]}"
    elsewhere = f"[::1]:{ctx.addr.rsplit(':', 1)[1]}"

    def there(method, path, body=None, **headers):
        try:
            return ask(elsewhere, method, path, body, raw=True, headers=headers)[0]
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
    key = {"x-janus-frame": Frame(ctx, link).data["key"], "Origin": f"http://{elsewhere}"}
    got = [there("POST", f"{link}.comments", {"do": "start", "text": "别的设备写的"}, **key), *(there("GET", link + n, **key) for n in (".live", ".source", ".export?as=zip", ".devices"))]
    c(got == [405, 404, 404, 404, 404], f"别的设备写不了、也读不到评论，拿着这台电脑外壳的钥匙也一样（{got}）")
    seen = told_to(ask(elsewhere, "GET", link, raw=True)[1].decode())
    c("key" not in seen and "devices" not in seen and seen["text"]["agent"] == "Agent", f"给别的设备的外壳里没有钥匙，也不说 Agent 叫什么（{list(seen)}）")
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
    c(there("GET", newest) is None and ask(ctx.addr, "GET", newest, raw=True, local=False)[0] == 200, "关掉后别的设备连不上，这台 Mac 照常打开")
    off = ctx.api("GET", f"{base}/devices?lang=zh")
    c(off["list"] == [] and "设置 › 通用" in off["about"], f"关掉后没有链接，写明在哪里打开（{off}）")
    if ctx.app:
        ctx.app.do("other-devices on", "close-sheet", f"open {ctx.owner(chat)}:{chat}")
    else:
        ctx.api("PUT", "/api/other-devices", {"enabled": True})
    c(there("GET", newest) == 200, "再打开就又能看")


@scenario("artifacts")
def artifacts(ctx, c):
    """Artifacts：对话里的 Agent 用 janus.publish_artifact 发布一页 HTML，应用随即在浏览器里打开它，对话里在发布处有一张卡片，写着标题、版本、文件数；地址打开的是 Janus 的外壳，页面在外壳里的沙箱 iframe 中，带着 Janus 放进去的脚本；地址不带本机令牌也能打开，换个版本号打不开；卡片只有「打开」，在浏览器里打开；在 v1 基础上再发布一次得到 v2，也自动打开，旧卡片写着最新的是 v2，点「打开」打开的也是 v2，外壳列出两版各自的地址，旧版的写着正在看第几版；在一处、框出的一块和整个页面上写的评论存在服务端，攒着的和表单一起作为一条消息发给发布它的 Agent，也能写一条发一条；Agent 逐条回答、标为已解决，可以带着新版本，也可以只回答；正在处理、没处理成、没有回答都写明；最新一版开在面前时，新版本和回答直接到那里，应用不再多开；能看源代码、对比两版、导出；页面自己的脚本、别的网站和没有钥匙的读写不了评论；别的设备有链接就能看，够不到别的接口、看不到也写不了评论，卡片上能复制给它的链接，在设置里关掉后连不上；团队任务的负责人把报告发布成 Artifact，交付卡片列出它、点「打开」在浏览器里打开；还有子任务时卡片照常显示负责人的结论；页面引用的自带库从 Janus 加载，发布的回答带着自检发现的问题（浏览器里的评论和表单见 Artifact 页面测试）"""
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
    status, body, headers = ask(ctx.addr, "GET", link, raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    shell = body.decode()
    c(status == 200 and "<title>季度报告 · v1</title>" in shell and f"发给 {Frame(ctx, link).data['text']['agent']}" in shell
      and lower.get("content-security-policy", "").startswith("default-src 'none'; script-src 'nonce-")
      and "frame-ancestors 'none'" in lower.get("content-security-policy", ""), "浏览器不带令牌打开地址读到 Janus 的外壳，只运行自己带 nonce 的脚本，不能被别的页面嵌入")
    status, body, headers = ask(ctx.addr, "GET", f"{link}index.html", raw=True, local=False)
    lower = {k.lower(): v for k, v in headers.items()}
    page = body.decode()
    c(status == 200 and "季度报告 v1" in page and "window.janus" in page and page.index("window.janus") < page.index("<h1")
      and lower.get("content-security-policy", "").startswith("sandbox allow-scripts") and lower.get("referrer-policy") == "no-referrer",
      "外壳里的页面带着沙箱的 CSP，Janus 的脚本在页面自己的脚本之前，不把地址传给别的网站")
    status, lib, headers = ask(ctx.addr, "GET", f"{link}_lib/chart.js", raw=True, local=False)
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
            ask(ctx.addr, "GET", path, raw=True, local=local)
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
    now = json.loads(ask(ctx.addr, "GET", f"{link}.versions", raw=True, local=False)[1])
    c("正在看 v1，最新的是 v2" in ask(ctx.addr, "GET", link, raw=True, local=False)[1].decode() and now["older"] == "正在看 v1，最新的是 v2",
      "v1 的外壳写着正在看 v1，最新的是 v2")
    c([(v["version"], v["path"], v["description"]) for v in now["list"]] == [(2, newest, "第 2 版"), (1, link, "第 1 版")] and "/2/" in newest,
      f"外壳列出两版，新的在上，各有自己的地址；应用拿到的是最新一版的（{now['list']}）")
    try:
        ask(ctx.addr, "GET", f"{link}.versions", raw=True, local=False, headers={"Origin": "null"})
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

    comments(ctx, c, t.fake, h, artifact, link)
    kept = f"{ctx.home}/data/chats/{chat}/artifacts/{artifact}/.comments.json"
    c(os.path.isfile(kept), "评论存在这个对话自己的数据目录里")
    ctx.api("DELETE", ctx.at(chat))
    c(refusal(lambda: ask(ctx.addr, "GET", link, raw=True, local=False)) == 404 and not os.path.exists(kept), "删除对话时，页面和上面的评论一起删")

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
