"""`@` and a file of the project, from the start page to the link the agent gets."""

import os
import re
import time
import unicodedata

from app import drawn
from lib import git_repo, wait
from scenarios import scenario

NAME = "预算 终稿.md"


def links(fake):
    """The addresses of the files the agents were sent, in order."""
    return [unicodedata.normalize("NFC", x) for x in re.findall(r"^link (.+)$", fake.calls(), re.M)]


def address(*path):
    path = unicodedata.normalize("NFC", os.path.realpath(os.path.join(*path)).replace(os.sep, "/"))
    return "file://" + ("" if path.startswith("/") else "/") + path


@scenario("at-files", budget=90)
def at_files(ctx, c):
    """输入 @ 引用项目里的文件：新对话页选好项目，紧跟中文打 @ 和几个字母就列出文件，键盘选中后接着写，发出去 Agent 收到的链接指向那个文件；光标在句子中间也行；名字带空格的中文文件、不是 Git 仓库的文件夹一样；副本里没有的文件指向用户文件夹里的原文件；邮箱、项目之外的文件和没选项目时都不列"""
    t = ctx.team("at-files", members=("m1",))
    agent = t.member_agent["id"]
    repo = git_repo(ctx.path("at-files", "chats", "site"), {"README.md": "site\n", "src/main.rs": "fn main() {}\n", NAME: "100\n"})
    notes = ctx.path("at-files", "chats", "notes")
    os.makedirs(os.path.join(notes, "2026"))
    for name in ("2026/会议 纪要.md", "todo.md"):
        with open(os.path.join(notes, name), "w") as f:
            f.write("x\n")
    with open(os.path.join(ctx.path("at-files", "chats"), "secret.txt"), "w") as f:
        f.write("x\n")
    made = {n: ctx.api("POST", "/api/setup/projects", {"path": p, "who": {"agent": agent}, "readCommits": False})["id"] for n, p in (("site", repo), ("notes", notes))}
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(agent) == "ok", "Agent 检查通过", 90)

    def offered(draft, project="site", after=""):
        return ctx.api("POST", "/api/start/suggest", {"project": made.get(project, ""), "draft": draft, "after": after})["rows"]

    c([r["label"] for r in offered("看一下@mai")] == ["@src/main.rs"], "服务端：中文后面直接打 @ 也列出文件")
    c(offered("发到 me@mai") == [] and offered("@secret") == [] and offered("@../") == [] and offered("@mai", project="") == [],
      "服务端：邮箱、项目之外的文件和没选项目时什么也不列")
    code, _ = ctx.api_error("POST", "/api/start/suggest", {"project": "nowhere", "draft": "@"})
    c(code == 400, f"不存在的项目问不出文件（{code}）")

    sent = []

    def begin(project, typed, label, rest, want, shot):
        """Write `typed` on the start page of `project`, take `label` with the keys, go on with `rest` and send."""
        if not ctx.app:
            row = next(r for r in offered(typed, project) if r["label"] == label)
            text = row["completion"] + rest
            ctx.api("POST", "/api/start", {"who": {"agent": agent}, "project": made[project], "text": text})
        else:
            ctx.app.until(lambda s: s["start"]["project"] == made[project] and s["start"]["place"], f"开始页选好项目 {project}", "open start", "start-project " + made[project])
            st = ctx.app.until(lambda s: label in [r["label"] for r in s["start"]["suggestions"]], f"打「{typed}」后列出 {label}", f"letters {typed}", f"shot {shot}")
            c(drawn(ctx.app.picture(shot)), f"应用：打「{typed}」后输入框下列出文件（{[r['label'] for r in st['start']['suggestions']]}，{shot}.png）")
            at = [r["label"] for r in st["start"]["suggestions"]].index(label)
            st = ctx.app.do(*["press down"] * at, "press return", f"letters {rest}")
            text = st["start"]["text"]
            c(text.endswith(rest) and not text.startswith(typed + rest), f"应用：选中后光标在引用后面，接着写（{text}）")
            ctx.app.do(f"shot {shot}-picked", "start-go")
        chat = wait(lambda: next((r["id"] for r in ctx.api("GET", f"/api/records?project={made[project]}")["records"] if r["title"] == text), None), f"对话「{text}」", 30)
        wait(lambda: ctx.replied(chat, text), "Agent 收到这句话", 60)
        sent.append(want)
        c(links(t.fake) == sent, f"Agent 收到的链接指向这个文件（{links(t.fake)[-1:]}）")
        return chat

    chat = begin("site", "看一下@mai", "@src/main.rs", "的开头，结果发到 me@src.com", address(repo, "src/main.rs"), "at-start")
    begin("site", "对一下@预", "@" + NAME, "，谢谢", address(repo, NAME), "at-spaces")
    begin("notes", "整理@纪", "@2026/会议 纪要.md", "。", address(notes, "2026/会议 纪要.md"), "at-folder")

    if ctx.app:
        # In the conversation, before words already there.
        words = "和它对比"
        ctx.app.until(lambda s: s["run"] and s["run"]["drafts"].get("member:lead") == words, "对话里写好半句话", f"open solo:{chat}", f"draft member:lead {words}")
        st = ctx.app.until(lambda s: s["run"]["conversations"]["member:lead"]["suggestions"], "光标在句子开头时也列出文件",
                           *["press left"] * len(words), "letters @READ", "shot at-middle")
        c(st["run"]["conversations"]["member:lead"]["suggestions"][0]["label"] == "@README.md", "应用：在已经写好的话前面也能引用（at-middle.png）")
        said = ctx.app.do("press tab", "letters 先看，")["run"]["drafts"]["member:lead"]
        c(said == "@README.md 先看，" + words, f"应用：后面的话还在，光标在引用后面（{said}）")
        ctx.app.do("draft member:lead ")
        ctx.app.until(lambda s: s["start"]["project"] is None, "开始页选临时对话", "open start", "start-project loose", "start-text ")
        ctx.app.do("letters 看@")
        time.sleep(0.5)  # longer than it waits before it asks
        st = ctx.app.do("shot at-loose")
        c(st["start"]["text"] == "看@" and st["start"]["suggestions"] == [], "应用：没选项目时打 @ 不弹空菜单（at-loose.png）")
        ctx.app.do("start-text ")

    # A team's copy leaves out what the person has not committed.
    with open(os.path.join(t.repo, "spec.md"), "w") as f:
        f.write("draft\n")
    run = t.run("照着@spec.md做")
    wait(lambda: len(links(t.fake)) > len(sent), "负责人收到链接", 60)
    c(links(t.fake)[-1] == address(t.repo, "spec.md"), f"副本里没有的文件，链接指向用户文件夹里的原文件（{links(t.fake)[-1]}）")
    row = ctx.api("GET", f"/api/runs/{run.id}/suggest?lang=zh&key=member:lead&draft=%40spec")["rows"]
    c([(r["label"], r["detail"]) for r in row] == [("@spec.md", "副本里没有，引用你文件夹里的")], f"任务里的 @ 菜单也列出它，并说明在哪（{row}）")
    run.finish("## 结论\n都看过了")

