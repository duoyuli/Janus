"""The steward's wiki: read and changed in the app, and in other editors as Windows has them."""

import os
import time
from urllib.parse import quote

from app import drawn
from lib import wait
from scenarios import fits, scenario
from stewarding import begin, call, set_up

MARKDOWN = "这一页的 Markdown"
SITE = "项目/官网改版"


class Wiki:
    """The service's side of it, and its folder."""

    def __init__(self, ctx, server):
        self.ctx, self.dir = ctx, server.view()["wiki"]["path"]

    def page(self, name):
        return self.ctx.api("GET", f"/api/steward/wiki/page?name={quote(name)}&lang=zh")

    def file(self, name):
        return os.path.join(self.dir, *f"{name}.md".split("/"))

    def read(self, name):
        with open(self.file(name), "rb") as f:
            return f.read()

    def write(self, name, data):
        """As another editor saves it, and leaves it alone since."""
        with open(self.file(name), "wb") as f:
            f.write(data)
        self.left_alone(name)

    def left_alone(self, name):
        then = time.time() - 600
        os.utime(self.file(name), (then, then))

    def leftovers(self):
        return [n for _, _, names in os.walk(self.dir) for n in names if n.endswith(".tmp")]


def items(page):
    return [(i["text"], i["mine"]) for s in page["sections"] for i in s["items"]]


def opened(st, name):
    return st["stewardTab"] == "wiki" and (st["stewardWikiPage"] or {}).get("name") == name


def organized(ctx, app, server):
    """A page the steward wrote by itself, from a folder it reads."""
    folder = ctx.path("笔记")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    # What the first look writes is not marked as new, or every page would be.
    for name, words in (("天气.txt", "今天下雨。"), ("改版.txt", "这一条值得记下：网站改版下周上线。")):
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(words)
        ctx.api("POST", "/api/steward/collect", timeout=120)
        if name == "天气.txt":
            ctx.api("POST", "/api/steward/organize")
            wait(lambda: (lambda w: "归纳过" in w["line"] and not w["busy"])(server.view()["wiki"]["status"]), "第一次归纳", 90)
    app.until(lambda s: "现在归纳" in s["clickable"], "「现在归纳」")
    app.do("click 现在归纳")
    return app.until(lambda s: any(r["title"] == "看过的新内容" for g in s["steward"]["wiki"]["groups"] for r in g["top"]) and not s["steward"]["wiki"]["status"]["busy"], "归纳写了一页", timeout=120)


@scenario("wiki")
def wiki(ctx, c):
    """管家的 Wiki：新建页、改 Markdown、点链接和反向链接、按名字找；管家写的页标着没看，打开后去掉，出处能点开；历史里撤销；管家对你写的话提建议，采纳和不用；从对话、跟进里点开提到的页；用 Obsidian 打开、在文件夹里看；删除前先问"""
    server = begin(ctx)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    app.until(lambda s: "Wiki" in s["clickable"], "管家页", "open steward")
    st = app.do("appearance light", "click Wiki")
    c(st["stewardTab"] == "wiki" and st["steward"]["wiki"]["empty"] in st["texts"], f"没有页时说明怎么来（{st['steward']['wiki']['empty']}）")
    app.do("shot steward-wiki-empty")
    pages = Wiki(ctx, server)

    # A new page: a name Windows cannot have is refused with the reason.
    app.do("click 新建页")
    st = app.until(lambda s: "页名" in [f["name"] for f in s["fields"]], "填种类和页名")
    c("创建" not in st["clickable"], "没填页名不能创建")
    app.do("shot steward-wiki-new", "fill 页名 官网:改版", "click 创建")
    st = app.until(lambda s: s["problems"], "页名里有不能用的字符")
    c("页名最多" in str(st["problems"]) and not server.view()["wiki"]["groups"], "说明哪些字符不能用，没有建出来")
    app.do("fill 页名 官网改版", "click 创建")
    st = app.until(lambda s: opened(s, SITE), "建好后打开这一页")
    c(os.path.isfile(pages.file(SITE)) and "页名" not in [f["name"] for f in st["fields"]], "它是「项目」文件夹里的一个文件，面板收起")

    # Its Markdown.
    app.do("click 修改")
    st = app.until(lambda s: s["sheet"] == "wiki-page", "打开编辑")
    c("保存" not in st["clickable"] and [f["text"].strip() for f in st["fields"] if f["name"] == MARKDOWN] == ["# 官网改版"], "编辑框里是整页的 Markdown，没改之前不能保存")
    app.do(f"fill {MARKDOWN} # 官网改版\\n\\n给客户看的新首页。\\n\\n## 进展\\n- 首页稿子好了\\n- 等 [[张三]] 确认\\n", "shot steward-wiki-edit", "click 保存")
    app.until(lambda s: s["sheet"] is None and items(s["stewardWikiPage"]) == [("首页稿子好了", True), ("等 [[张三]] 确认", True)], "存下了，两条都算我写的")
    c(b"\r" not in pages.read(SITE) and "- 首页稿子好了 ^i1\n".encode() in pages.read(SITE), "文件里是 LF 换行，条目编了号")
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "张三", "kind": "person"})
    app.until(lambda s: any(p["page"] == "人/张三" for sec in s["stewardWikiPage"]["sections"] for i in sec["items"] for p in i["parts"]) or None, "有了「张三」，链接能点了", "reload")
    app.do("link 张三")
    st = app.until(lambda s: opened(s, "人/张三"), "点链接打开「张三」")
    c("提到这一页的：" in st["texts"] and [b["name"] for b in st["stewardWikiPage"]["backlinks"]] == [SITE], "下面写着哪一页提到它")

    # One the steward wrote: marked until it is opened, its sources by number.
    st = organized(ctx, app, server)
    row = next(r for g in st["steward"]["wiki"]["groups"] for r in g["top"] if r["title"] == "看过的新内容")
    c(row["unseen"] and st["steward"]["wiki"]["status"]["line"] in st["texts"], f"管家写的这一页标着没看，下面写着什么时候归纳过（{st['steward']['wiki']['status']['line']}）")
    app.do("shot steward-wiki-list", "click 看过的新内容")
    st = app.until(lambda s: opened(s, row["name"]) and not any(r["unseen"] for g in s["steward"]["wiki"]["groups"] for r in g["top"]), "打开后不再标着")
    mine = items(st["stewardWikiPage"])
    c(mine and not any(m for _, m in mine) and "出处 1" in st["clickable"], f"这一页是管家写的，出处是编号（{mine}）")
    source = st["stewardWikiPage"]["sections"][0]["items"][0]["refs"][0]
    app.do("click 出处 1")
    app.until(lambda s: source["quote"] in s["texts"], f"点开出处是原话（{source['quote']}）")
    app.do("shot steward-wiki-source", "key escape", "appearance dark", "shot steward-wiki-dark", "appearance light")

    # Found by its name.
    st = app.do("fill 在 Wiki 里找 官网")
    c("官网改版" in st["clickable"] and "看过的新内容" not in st["clickable"], "按名字找，只列对得上的")
    st = app.do("fill 在 Wiki 里找 没有的")
    c("没有这样的页" in st["texts"], "找不到时说一声")
    app.do("fill 在 Wiki 里找 ")

    # Its history: the last change is undone, and that is a change too.
    app.do("click 官网改版")
    app.until(lambda s: opened(s, SITE), "官网改版")
    app.do("click 历史")
    st = app.until(lambda s: "撤销：你改了这一页" in s["clickable"], "历史里能撤销最近一次")
    app.do("shot steward-wiki-history", "click 撤销：你改了这一页")
    st = app.until(lambda s: s["stewardWikiPage"]["history"][0]["line"] == "撤销了一次修改" and "已撤销" in s["toasts"], "撤销了，撤销也记在历史里")
    c(not items(pages.page(SITE)) and pages.read(SITE).strip() == "# 官网改版".encode(), "文件回到改之前")
    app.do("click 撤销：撤销了一次修改")
    app.until(lambda s: len(items(s["stewardWikiPage"])) == 2, "撤销也能再撤回来")

    # What the steward would change of the person's words it suggests.
    ctx.api("POST", "/api/steward/messages", {"text": "\n".join([
        call("edit_page", {"page": "官网改版", "update": [{"id": "i1", "text": "首页稿子定了", "why": "你说客户点头了"}]}),
        call("edit_page", {"page": "官网改版", "retract": [{"id": "i2", "why": "张三已经确认"}]}),
        call("add_follow_up", {"text": "把终稿发给张三", "page": "官网改版"})])}, timeout=120)
    app.do("click 张三")
    st = app.until(lambda s: opened(s, "人/张三") and len(s["steward"]["wiki"]["suggestions"]) == 2, "两条建议")
    line = st["steward"]["wiki"]["suggestions"][0]
    c("要你看一眼的" in st["texts"] and items(pages.page(SITE))[0] == ("首页稿子好了", True), "页上列着要你看一眼的，你写的没有被直接改掉")
    app.do(f"click 官网改版：{line['line']}")
    st = app.until(lambda s: opened(s, SITE) and "采纳 官网改版" in s["clickable"], "点开就在那一页，建议在条目下面")
    c("要你看一眼的" not in st["texts"] and "你说客户点头了" in st["texts"], "打开的这一页不再重复列在上面，写着理由")
    app.do("shot steward-wiki-suggestions")
    for left in (1, 0):
        update = app.do()["stewardWikiPage"]["suggestions"][0]["action"] == "update"
        app.do("click 采纳 官网改版" if update else "click 不用 官网改版")
        app.until(lambda s, left=left: len(s["stewardWikiPage"]["suggestions"]) == left, "采纳了" if update else "不用")
    c(items(pages.page(SITE)) == [("首页稿子定了", True), ("等 [[张三]] 确认", True)], f"采纳的写进了页里，仍算我写的；不用的那条没动（{items(pages.page(SITE))}）")

    # Named elsewhere.
    app.do("steward-tab followUps")
    app.until(lambda s: "官网改版" in s["clickable"], "跟进上写着是哪一页")
    app.do("click 官网改版")
    app.until(lambda s: opened(s, SITE), "从跟进点开那一页")
    fits(app, c, "Wiki")

    # In Obsidian, in its folder.
    app.do("obsidian no", "click Obsidian")
    app.until(lambda s: any("没找到 Obsidian" in t for t in s["toasts"]), "没装 Obsidian 时说怎么办")
    st = app.do("obsidian yes", "click Obsidian")
    c(st["opened"][-1].startswith("obsidian://open") and quote("官网改版.md") in st["opened"][-1], f"装了就在 Obsidian 里打开这个文件（{st['opened'][-1]}）")
    st = app.do("click 在文件资源管理器中显示 Wiki 的文件夹")
    c(st["revealed"][-1] == pages.dir, "打开 Wiki 的文件夹")
    st = app.do("click 在设置里改")
    c(st["settings"] and st["settingsTab"] == "steward", "「在设置里改」打开管家的设置")
    app.do("open steward", "steward-tab wiki", "click 这一页的操作")
    app.do("answer no", "click 删除这一页…")
    c(app.do()["asked"]["title"] == "删除「官网改版」？" and os.path.exists(pages.file(SITE)), "删除之前先问，不同意就不删")
    app.do("click 这一页的操作", "answer yes", "click 删除这一页…")
    app.until(lambda s: s["stewardWikiPage"] is None and "在左边选一页看" in s["texts"], "删掉了")
    c(not os.path.exists(pages.file(SITE)) and SITE.split("/")[1] not in str(server.view()["wiki"]["groups"]), "文件也没有了")
    shots = ("steward-wiki-empty", "steward-wiki-new", "steward-wiki-edit", "steward-wiki-list", "steward-wiki-source", "steward-wiki-dark", "steward-wiki-history", "steward-wiki-suggestions")
    c(all(drawn(app.picture(s)) for s in shots), f"Wiki 的各个样子（{'、'.join(s + '.png' for s in shots)}）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


@scenario("wiki-files")
def wiki_files(ctx, c):
    """Wiki 的文件被别的编辑器改：CRLF 换行和 BOM 不会让整页变成我写的，私有页带 BOM 管家也读不到；只改大小写的改名留着历史；编辑时文件变了不覆盖；文件被别的程序占着时说明白，松开后能存"""
    server = begin(ctx)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    app.until(lambda s: "Wiki" in s["clickable"], "管家页", "open steward")
    app.do("appearance light", "click Wiki")
    st = organized(ctx, app, server)
    pages = Wiki(ctx, server)
    name = next(r["name"] for g in st["steward"]["wiki"]["groups"] for r in g["top"])
    app.do("click 看过的新内容")
    app.until(lambda s: opened(s, name), "管家写的一页")
    before, was = pages.read(name), pages.page(name)

    # Notepad's line endings alone are no change.
    pages.write(name, b"\xef\xbb\xbf" + before.replace(b"\n", b"\r\n"))
    wait(lambda: pages.read(name) == before, "只换了换行符、加了 BOM：文件回到原样", 120)
    c(pages.page(name)["history"] == was["history"], "历史里没有多出一次修改，仍能撤销")
    # A line added in it is the person's, the others still the steward's.
    pages.write(name, before.replace(b"\n", b"\r\n").replace("## 概述\r\n".encode(), "## 概述\r\n- 我在记事本里加的\r\n".encode()))
    st = app.until(lambda s: ("我在记事本里加的", True) in items(s["stewardWikiPage"]) and s["stewardWikiPage"]["history"][0]["who"] == "你", "记事本里加的一行进来了", timeout=120)
    c([m for _, m in items(st["stewardWikiPage"])].count(True) == 1 and b"\r" not in pages.read(name), f"只有这一行算我写的，文件还是 LF 换行（{items(st['stewardWikiPage'])}）")
    app.do("shot steward-wiki-crlf")

    # A private page with a byte order mark, as PowerShell writes one.
    pages.write("体检", b"\xef\xbb\xbf" + "---\r\nprivate: true\r\n---\r\n# 体检\r\n\r\n- 血压偏高\r\n".encode())
    app.until(lambda s: "体检" in s["clickable"], "别处建的页出现在列表里", "reload")
    ctx.api("POST", "/api/steward/messages", {"text": call("read_page", {"page": "体检"})}, timeout=120)
    said = server.view()["messages"][-1]["text"]
    c(pages.page("体检")["private"] and "私有页" in said and "血压" not in said, f"它是私有页，管家读不到（{said}）")

    # A name in other letters.
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "Rust", "kind": "topic"})
    os.rename(pages.file("主题/Rust"), pages.file("主题/rust"))
    pages.left_alone("主题/rust")
    app.until(lambda s: "rust" in s["clickable"], "改名后列表里是新名字", "reload")
    app.do("click rust")
    st = app.until(lambda s: opened(s, "主题/rust") and "改名" in s["stewardWikiPage"]["history"][0]["line"], "历史里记着改名", timeout=120)
    code, why = ctx.api_error("PUT", "/api/steward/wiki/page", {"name": "RUST", "kind": "topic"})
    c(code >= 400 and "rust" in str(why), f"只差大小写的页不能再建一个（{why}）")

    # Changed elsewhere while it is edited here.
    app.do("click 修改")
    app.until(lambda s: s["sheet"] == "wiki-page", "编辑")
    pages.write("主题/rust", "# rust\n\n别处写的。\n".encode())
    app.do(f"fill {MARKDOWN} # rust\\n\\n这里写的。\\n", "click 保存")
    st = app.until(lambda s: s["sheetProblems"], "没存上")
    c("又改过" in str(st["sheetProblems"]) and st["sheet"] == "wiki-page" and any("这里写的" in f["text"] for f in st["fields"]), "说明这一页又改过，写的还在")
    c("别处写的".encode() in pages.read("主题/rust"), "没有盖掉别处写的")
    app.do("shot steward-wiki-conflict", "answer yes", "click 取消")
    app.until(lambda s: s["sheet"] is None and "别处写的。" in str(s["stewardWikiPage"]["summary"]), "关掉后是别处写的", "reload")

    # Another program has it open, and lets nobody replace it.
    app.do("click 修改")
    app.until(lambda s: s["sheet"] == "wiki-page", "再编辑")
    app.do(f"fill {MARKDOWN} # rust\\n\\n两边都要的。\\n")
    with open(pages.file("主题/rust"), "rb"):
        app.do("click 保存")
        st = app.until(lambda s: s["sheetProblems"], "文件被占着", timeout=90)
        c("使用" in str(st["sheetProblems"]), f"说明是被别的程序占着（{st['sheetProblems']}）")
        c(st["sheet"] == "wiki-page" and any("两边都要的" in f["text"] for f in st["fields"]) and not pages.leftovers(), "写的还在，没有留下临时文件")
        app.do("shot steward-wiki-in-use")
    app.do("click 保存")
    app.until(lambda s: s["sheet"] is None and "两边都要的。" in str(s["stewardWikiPage"]["summary"]), "松开后存上了", timeout=90)
    shots = ("steward-wiki-crlf", "steward-wiki-conflict", "steward-wiki-in-use")
    c(all(drawn(app.picture(s)) for s in shots), f"{'、'.join(s + '.png' for s in shots)}")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
