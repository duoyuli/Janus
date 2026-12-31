"""The steward's wiki: read and changed in the app, and in other editors as Windows has them."""

import os
import subprocess
import time
from contextlib import contextmanager
from urllib.parse import quote

import host_windows
from app import drawn
from lib import wait
from scenarios import fits, leave, scenario
from stewarding import begin, call, set_up

MARKDOWN = "这一页的 Markdown"
SITE = "项目/官网改版"
# The steward's minute, so the merge comes in seconds.
SHORT_WAITS = {"JANUS_STEWARD_TICK_MS": "2000"}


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

    @contextmanager
    def held(self, name):
        """Open in another program, as most open a file: nobody can replace it until they close it. `open` leaves it
        free on the test machine (backend/e2e/windows/python/sitecustomize.py)."""
        file = os.open(self.file(name), os.O_RDONLY)
        try:
            yield
        finally:
            os.close(file)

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
    """管家的 Wiki：新建页、改 Markdown、点链接和反向链接、按名字找；管家写的页标着没看，打开后去掉，出处能点开；目录按种类收起，打开着的那一页总在；历史里撤销；管家对你写的话提建议，采纳和不用；从对话、跟进里点开提到的页；用 Obsidian 打开、在文件夹里看；删除前先问"""
    server = begin(ctx)
    set_up(ctx)
    app = ctx.open()
    opened_at = time.monotonic()
    app.ready()
    app.until(lambda s: "Wiki" in s["clickable"], "管家页", "open steward")
    st = app.do("appearance light", "click Wiki")
    c(st["stewardTab"] == "wiki" and st["steward"]["wiki"]["empty"] in st["texts"], f"没有页时说明怎么来（{st['steward']['wiki']['empty']}）")
    app.do("shot steward-wiki-empty")
    pages = Wiki(ctx, server)

    # On the hosted machine (x64, Windows Server 2025) the first panel opened closes by itself 5 to 7.5
    # seconds after the window shows; opened 12 seconds after, it stays (compared side by side). Nothing
    # of the app's closes it, and in an Arm64 virtual machine (Windows 11) it never did in 11 tries. What
    # does is not known, and a real x64 Windows 11 has not been tried.
    time.sleep(max(0, opened_at + 12 - time.monotonic()))

    # A new page: a name Windows cannot have is refused with the reason.
    app.do("click 新建页")
    st = app.until(lambda s: "页名" in [f["name"] for f in s["fields"]], "填种类和页名")
    c("创建" not in st["clickable"], "没填页名不能创建")
    app.do("shot-screen steward-wiki-new", "fill 页名 官网:改版", "click 创建")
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
    kind = next(g for g in st["steward"]["wiki"]["groups"] if row in g["top"])
    c(row["unseen"] and kind["fresh"] == "1 新" and "1 新" in st["texts"], f"管家写的这一页标着没看，它那一组写着有几页新的（{kind['label']}：{kind['fresh']}）")
    c(not any(st["steward"]["wiki"]["status"]["line"] in t for t in st["texts"]) and "在设置里改" not in st["clickable"], "目录和页面下面没有别的")
    app.do("shot steward-wiki-list", "click 看过的新内容")
    st = app.until(lambda s: opened(s, row["name"]) and not any(r["unseen"] for g in s["steward"]["wiki"]["groups"] for r in g["top"]), "打开后不再标着")
    c("1 新" not in st["texts"], "那一组也不再写有新的")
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
    folds(app, c, st["steward"]["wiki"]["groups"])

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
    st = app.until(lambda s: opened(s, SITE) and "采纳「官网改版」" in s["clickable"], "点开就在那一页，建议在条目下面")
    c("要你看一眼的" not in st["texts"] and "你说客户点头了" in st["texts"], "打开的这一页不再重复列在上面，写着理由")
    app.do("shot steward-wiki-suggestions")
    for left in (1, 0):
        update = app.do()["stewardWikiPage"]["suggestions"][0]["action"] == "update"
        app.do("click 采纳「官网改版」" if update else "click 不用「官网改版」")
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
    st = app.do("click 这一页的操作", "click 在文件资源管理器中显示")
    c(st["revealed"][-1] == pages.file(SITE), "在文件夹里看这一页的文件")
    app.do("open settings:steward")
    line = server.view()["wiki"]["status"]["line"]
    st = app.until(lambda s: any(t.startswith(line) for t in s["texts"]), f"设置里「多久归纳一次」写着上次和下次（{line}）")
    app.do("bring 多久归纳一次", "shot steward-wiki-settings")
    app.do("open steward", "steward-tab wiki", "click 这一页的操作")
    app.do("answer no", "click 删除这一页…")
    c(app.do()["asked"]["title"] == "删除「官网改版」？" and os.path.exists(pages.file(SITE)), "删除之前先问，不同意就不删")
    app.do("click 这一页的操作", "answer yes", "click 删除这一页…")
    app.until(lambda s: s["stewardWikiPage"] is None and "在左边选一页看" in s["texts"], "删掉了")
    c(not os.path.exists(pages.file(SITE)) and SITE.split("/")[1] not in str(server.view()["wiki"]["groups"]), "文件也没有了")
    shots = ("steward-wiki-empty", "steward-wiki-new", "steward-wiki-edit", "steward-wiki-list", "steward-wiki-source", "steward-wiki-dark", "steward-wiki-history", "steward-wiki-suggestions", "steward-wiki-folded", "steward-wiki-settings")
    c(all(drawn(app.picture(s)) for s in shots), f"Wiki 的各个样子（{'、'.join(s + '.png' for s in shots)}）")
    app.do("click 折叠人")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
    leave(app)

    app = ctx.open(**{**host_windows.kept_settings(app.home, app.suite), "janus.language": "en"})
    app.ready("英文界面连上服务")
    app.until(lambda s: "Wiki" in s["clickable"], "管家页", "open steward")
    st = app.until(lambda s: "Expand People" in s["clickable"], "重新打开后，收起的还收着", "steward-tab wiki", "shot steward-wiki-english")
    # The conversation names 张三 too: only the list is looked at.
    st = app.do("steward-full")
    c(drawn(app.picture("steward-wiki-english")) and "Expand People" in st["clickable"] and "张三" not in st["texts"] and not st["unknown"], "英文的目录（steward-wiki-english.png）")


def folds(app, c, groups):
    """Each kind of the list folds, by a pointer and by the keyboard; the page that is open and what is looked for show all the same."""
    kind = {r["title"]: g["label"] for g in groups for r in g["top"]}
    site, person = kind["官网改版"], kind["张三"]
    app.do("click 张三")
    st = app.until(lambda s: opened(s, "人/张三"), "张三")
    # The page itself names 官网改版 once, as what mentions it, and 张三 once, as its title; each once more is its row.
    rows = lambda s: tuple(s["texts"].count(t) - 1 for t in ("官网改版", "张三"))
    c(rows(st) == (1, 1), f"两组都列着（{rows(st)}）")
    app.do("size 900x600", f"mouse-down 折叠{site}")
    st = app.until(lambda s: f"展开{site}" in s["clickable"], f"收起「{site}」", "mouse-up")
    c(rows(st) == (0, 1) and st["focused"] == f"展开{site}", f"它的页不列了，键盘还在组名上（{rows(st)}，{st['focused']}）")
    st = app.do("key enter")
    c(rows(st) == (1, 1) and st["focused"] == f"折叠{site}", f"按 Enter 又列出来（{rows(st)}，{st['focused']}）")
    st = app.do("key enter", f"click 折叠{person}", "size 1100x720", "shot steward-wiki-folded")
    c(rows(st) == (0, 1), f"收起的组里，打开着的那一页还在（{rows(st)}）")
    st = app.do("fill 在 Wiki 里找 官网")
    c(rows(st) == (1, 0) and site in st["texts"] and not {f"展开{site}", f"折叠{site}"} & set(st["clickable"]), f"找的时候收起的组也列出找到的，组名不能点（{rows(st)}）")
    st = app.do("fill 在 Wiki 里找 ")
    c(rows(st) == (0, 1) and f"展开{site}" in st["clickable"], f"不找了，还是收起的（{rows(st)}）")
    # A link leads into the folded kind.
    app.do("click 官网改版")
    st = app.until(lambda s: opened(s, SITE), "从「提到这一页的」打开收起的组里的一页")
    c(rows(st)[0] == 1 and f"展开{site}" in st["clickable"], f"目录里看得到它，那一组还收着（{rows(st)}）")
    app.do(f"click 展开{site}", f"click 展开{person}")


@scenario("wiki-files", beside=True)
def wiki_files(ctx, c):
    """Wiki 的文件被别的编辑器改：CRLF 换行和 BOM 不会让整页变成我写的，私有页带 BOM 管家也读不到；只改大小写的改名留着历史；编辑时文件变了不覆盖；文件被别的程序占着时说明白，松开后能存"""
    server = begin(ctx, **SHORT_WAITS)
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
    # It says so first and reads the page again; until it has, 取消 takes no click.
    st = app.until(lambda s: s["sheetProblems"] and "取消" in s["clickable"], "没存上")
    c("又改过" in str(st["sheetProblems"]) and st["sheet"] == "wiki-page" and any("这里写的" in f["text"] for f in st["fields"]), "说明这一页又改过，写的还在")
    c("别处写的".encode() in pages.read("主题/rust"), "没有盖掉别处写的")
    app.do("shot steward-wiki-conflict", "answer yes", "click 取消")
    app.until(lambda s: s["sheet"] is None and "别处写的。" in str(s["stewardWikiPage"]["summary"]), "关掉后是别处写的", "reload")

    # Another program has it open, and lets nobody replace it.
    app.do("click 修改")
    app.until(lambda s: s["sheet"] == "wiki-page", "再编辑")
    app.do(f"fill {MARKDOWN} # rust\\n\\n两边都要的。\\n")
    with pages.held("主题/rust"):
        app.do("click 保存")
        st = app.until(lambda s: s["sheetProblems"], "文件被占着", timeout=90)
        c("「rust」的文件改不了" in str(st["sheetProblems"]) and ".md" not in str(st["sheetProblems"]), f"说明是哪一页、被别的程序占着（{st['sheetProblems']}）")
        c(st["sheet"] == "wiki-page" and any("两边都要的" in f["text"] for f in st["fields"]) and not pages.leftovers(), "写的还在，没有留下临时文件")
        app.do("shot steward-wiki-in-use")
    app.do("click 保存")
    app.until(lambda s: s["sheet"] is None and "两边都要的。" in str(s["stewardWikiPage"]["summary"]), "松开后存上了", timeout=90)
    shots = ("steward-wiki-crlf", "steward-wiki-conflict", "steward-wiki-in-use")
    c(all(drawn(app.picture(s)) for s in shots), f"{'、'.join(s + '.png' for s in shots)}")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


def git(cwd, *args):
    return subprocess.run(["git", "-c", "core.quotePath=false", *args], cwd=cwd, check=True, capture_output=True, encoding="utf-8").stdout.strip()


class Phone:
    """Another device of the person's: a clone of the repository."""

    def __init__(self, ctx, repo):
        self.dir = ctx.path("phone")
        git(self.dir, "-c", "core.autocrlf=false", "clone", "-q", repo, ".")
        for name, value in (("user.name", "手机"), ("user.email", "me@phone.example"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")):
            git(self.dir, "config", name, value)

    def write(self, name, text):
        path = os.path.join(self.dir, *f"{name}.md".split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(text.encode())

    def read(self, name):
        with open(os.path.join(self.dir, *f"{name}.md".split("/")), "rb") as f:
            return f.read().decode()

    def pull(self):
        git(self.dir, "pull", "-q", "--ff-only")

    def push(self, what, *how):
        git(self.dir, "commit", "-qm", what, *how)
        git(self.dir, "push", "-q", "--force", "origin", "main")

    def save(self, what, *how):
        git(self.dir, "add", "-A")
        self.push(what, *how)


@scenario("wiki-sync", beside=True)
def wiki_sync(ctx, c):
    """管家的 Wiki 同步到自己的 Git 仓库：地址逐项测试，没过的写明哪一步、什么都不存；连上后推上去；别的设备的改动点「立即同步」进来，换行符不同也不算冲突；同一行两边都改了由管家合并；仓库里有 Windows 不能用的文件名、文件被别的程序占着时说明怎么办，Wiki 不动；仓库的历史被改写时问以哪边为准；断开前先问，断开后仓库里的不动"""
    server = begin(ctx, JANUS_LOCAL_REMOTES="1", **SHORT_WAITS)
    set_up(ctx)
    app = ctx.open()
    app.ready()
    page = "人/张三"
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "张三", "kind": "person"})
    pages = Wiki(ctx, server)
    save = lambda text: ctx.api("PUT", "/api/steward/wiki/page", {"name": page, "base": pages.page(page)["text"], "text": text})
    save("# 张三\n\n产品负责人。\n\n## 是谁\n- 周会在周二 ^i1\n")
    remote = lambda: server.view()["wiki"]["remote"]
    shown = lambda s: s["steward"]["wiki"]["remote"]

    # Not connected: the settings say so, and connect it.
    connect = remote()["action"]
    app.do("appearance light")
    st = app.until(lambda s: s["settingsTab"] == "steward" and connect in s["clickable"], "设置里能连接", "open settings:steward")
    c(remote()["line"] in st["texts"] and "这台电脑" in remote()["line"], f"写着它只在这台电脑上（{remote()['line']}）")
    app.do(f"click {connect}")
    st = app.until(lambda s: connect in [f["name"] for f in s["fields"]], "填地址")
    c(remote()["note"] in st["texts"] and remote()["test"] not in st["clickable"], "写明填什么样的仓库，没填时不能测试")

    # One that does not answer: which step failed, and nothing is kept.
    slashes = lambda path: path.replace("\\", "/")
    app.do(f"fill {connect} {slashes(ctx.path())}/nowhere.git", f"click {remote()['test']}")
    st = app.until(lambda s: s["stewardWikiRemote"]["checks"] and not s["stewardWikiRemote"]["testing"], "测完了", timeout=60)
    checks = st["stewardWikiRemote"]["checks"]
    c([k["tone"] for k in checks] == ["Green", "Red"] and all(k["line"] in st["texts"] for k in checks) and checks[1]["detail"] in st["texts"], f"逐项写着，第二项没过和原因（{checks}）")
    c(not remote()["connected"], "没通过时什么都不存")
    app.do("shot steward-wiki-remote-failed", "appearance dark", "shot steward-wiki-remote-dark", "appearance light")

    # An empty one: the wiki goes up with its history.
    repo = slashes(ctx.path("wiki.git"))
    git(repo, "init", "-q", "--bare", "-b", "main", ".")
    head = lambda: git(pages.dir, "rev-parse", "HEAD")
    pushed = lambda: subprocess.run(["git", "rev-parse", "-q", "--verify", "main"], cwd=repo, capture_output=True, encoding="utf-8").stdout.strip()
    app.do(f"fill {connect} {repo}", f"click {remote()['test']}")
    st = app.until(lambda s: s["stewardWikiRemote"] is None and shown(s)["connected"] and shown(s)["tone"] == "green" and "推送" in shown(s)["detail"], "都通过就连上，表单收起", timeout=90)
    c(pushed() == head() and shown(st)["line"] in st["texts"] and shown(st)["detail"] in st["texts"], f"推到了仓库，写着推送的时间（{shown(st)['line']} · {shown(st)['detail']}）")
    app.do("shot steward-wiki-synced")

    def sync(done, what, **more):
        app.do("click 立即同步")
        return app.until(done, what, timeout=90, **more)

    # Another device, whose editor ends lines as Windows does.
    phone = Phone(ctx, repo)
    phone.write("项目/Janus", "# Janus\n\n## 现状\n- 在做同步\n")
    phone.write(page, phone.read(page).replace("- 周会在周二", "- 周会改到周三").replace("\n", "\r\n"))
    phone.save("手机上改的")
    save(pages.page(page)["text"].replace("产品负责人", "产品和设计负责人"))
    sync(lambda s: os.path.exists(pages.file("项目/Janus")) and shown(s)["tone"] == "green", "手机上建的页进来了")
    text = pages.page(page)["text"]
    c(items(pages.page("项目/Janus")) == [("在做同步", True)] and "产品和设计负责人" in text and "周会改到周三" in text and "\r" not in text, f"两边改的都在，换行符不同不算冲突（{text!r}）")

    # The same line on both sides: the steward settles it, and no page ever shows a merge half done.
    wait(lambda: pushed() == head(), "推上去了", 60)
    phone.pull()
    phone.write(page, phone.read(page).replace("周会改到周三", "周会在周五，以仓库为准"))
    phone.save("手机上又改")
    save(pages.page(page)["text"].replace("周会改到周三", "周会改到周四"))
    seen = []
    app.do("click 立即同步")

    def merged():
        seen.append(pages.page(page)["text"])
        return "以仓库为准" in seen[-1]

    wait(merged, "管家合并了冲突", 90)
    c("周四" not in seen[-1] and not any("<<<<" in t for t in seen), "管家选了仓库那边，合并期间页上没有冲突标记")
    app.until(lambda s: shown(s)["tone"] == "green" and pushed() == head(), "合并后推上去了", timeout=60)

    # A name Windows does not take: said, and nothing of it comes in until it has another.
    phone.pull()
    before = head()
    blob = git(phone.dir, "rev-parse", f"HEAD:{page}.md")
    git(phone.dir, "-c", "core.protectNTFS=false", "update-index", "--add", "--cacheinfo", f"100644,{blob},吃什么?.md")
    phone.push("苹果电脑上建的")
    st = sync(lambda s: shown(s)["problem"], "说明文件名不能用")
    c("「吃什么?」" in shown(st)["problem"]["title"] and shown(st)["problem"]["title"] in st["texts"] and head() == before and not remote()["ask"], f"写着是哪一页、怎么办，Wiki 没动（{shown(st)['problem']['title']}）")
    app.do("shot steward-wiki-sync-problem")
    app.do("open steward", "steward-tab wiki")
    st = app.until(lambda s: shown(s)["problem"]["title"] in s["texts"], "Wiki 页上也写着")
    app.do("shot steward-wiki-sync-problem-page", "open settings:steward")
    git(phone.dir, "-c", "core.protectNTFS=false", "rm", "-q", "--cached", "吃什么?.md")
    phone.push("改名")
    sync(lambda s: shown(s)["tone"] == "green" and pushed() == head(), "改好后接着同步")

    # A file another program holds: the others are not half brought in.
    phone.pull()
    phone.write(page, phone.read(page).replace("周五", "周一"))
    phone.write("项目/Janus", phone.read("项目/Janus").replace("在做同步", "同步做好了"))
    phone.save("改两页")
    before = head()
    with pages.held(page):
        st = sync(lambda s: shown(s)["problem"], "文件被占着")
        c("「张三」" in shown(st)["problem"]["title"] and head() == before and git(pages.dir, "status", "--porcelain") == "", f"写着是哪一页，已经写进去的退回原样（{shown(st)['problem']}）")
    sync(lambda s: shown(s)["tone"] == "green" and "周一" in pages.page(page)["text"] and items(pages.page("项目/Janus")) == [("同步做好了", True)], "松开后都进来了")

    # Its history rewritten: which side stands is asked, and nothing comes in before.
    phone.pull()
    phone.write(page, phone.read(page) + "- 改写历史时加的\n")
    phone.save("改写过的", "--amend")
    before = head()
    st = sync(lambda s: shown(s)["ask"], "问以哪边为准")
    ask = shown(st)["ask"]
    c(ask["line"] in st["texts"] and {a["label"] for a in ask["choices"]} <= set(st["clickable"]) and "立即同步" not in st["clickable"] and head() == before, f"写着问题和两个选择，回答前不同步、Wiki 不动（{ask['line']}）")
    fits(app, c, "管家的设置")
    app.do("shot steward-wiki-sync-ask")
    app.do("click " + next(a["label"] for a in ask["choices"] if a["choice"] == "ours"))
    app.until(lambda s: not shown(s)["ask"] and pushed() == before, "以这台电脑为准，仓库和它一样了", timeout=60)
    c("改写历史" not in pages.page(page)["text"] and head() == before, "这台电脑上的没变")

    # Disconnected once it was asked: what is in the repository stays.
    app.do("answer no", "click 不再同步 Wiki")
    c(app.do()["asked"]["text"] == remote()["disconnectNote"] and remote()["connected"], "断开之前先问，不同意就不断")
    app.do("answer yes", "click 不再同步 Wiki")
    app.until(lambda s: not shown(s)["connected"] and connect in s["clickable"], "断开了")
    c(pushed() == before and os.path.exists(pages.file(page)), "仓库里的和这台电脑上的都还在")
    shots = ("steward-wiki-remote-failed", "steward-wiki-remote-dark", "steward-wiki-synced", "steward-wiki-sync-problem", "steward-wiki-sync-problem-page", "steward-wiki-sync-ask")
    c(all(drawn(app.picture(s)) for s in shots), f"{'、'.join(s + '.png' for s in shots)}")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
