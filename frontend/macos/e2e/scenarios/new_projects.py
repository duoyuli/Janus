"""Where a project comes from and goes to:
a new empty folder, a repository cloned (one on this Mac, `JANUS_LOCAL_REMOTES`, so nothing leaves
it), and deleted with everything done in it."""

import json
import os
import sqlite3
from pathlib import Path

from app import drawn
from lib import git_repo, home_db, wait
from scenarios import scenario


@scenario("new-projects", own=True, budget=40)
def new_projects(ctx, c):
    """新建项目：新建空文件夹做项目，文件夹建好、名字就是它的名字，放的位置不存在、同名文件夹已经有了时拒绝，什么都不建；从 Git 仓库克隆时马上返回，克隆完变成同一个 id 的项目，文件和历史都在；克隆不了的写明原因，去掉后不再列出；不认的地址拒绝；删除项目前写明会删掉什么、有什么还在做，取消就不删；删除后它和它的对话从侧栏的两种分组里消失、读不到，页面关掉，别的项目和临时对话一条不少，文件夹不动；以前移除的项目留下的记录在侧栏最下面单独一组，默认折起，能打开看，也能一次全部删除；删到一半时服务退出，重启后接着删完，侧栏写着没合并的改动存成的补丁在哪，能在 Finder 中显示，关掉才不再提醒"""
    with ctx.private("new-projects", JANUS_LOCAL_REMOTES="1") as ctx:
        run(ctx, c)


def run(ctx, c):
    t = ctx.team("new-projects")
    agent = t.member_agent["id"]
    who = {"agent": agent}
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    into = ctx.path("new-projects", "chats", "code")
    make = lambda from_, **extra: ("POST", "/api/setup/projects?lang=zh", dict({"from": from_, "who": who}, **extra))  # noqa: E731
    sidebar = lambda: ctx.api("GET", "/api/sidebar?lang=zh")  # noqa: E731

    made = ctx.api(*make({"new": {"name": "账本", "into": into}}))
    folder = os.path.join(into, "账本")
    c((made["name"], made["path"]) == ("账本", os.path.realpath(folder)) and os.listdir(folder) == [],
      f"新建了空文件夹，项目用它的名字（{made['name']}，{made['path']}）")
    for from_, why in ({"new": {"name": "账本", "into": into}}, "同名的文件夹已经有了"), ({"new": {"name": "x", "into": into + "/nowhere"}}, "放的位置不存在"):
        code, text = ctx.api_error(*make(from_))
        c(code == 400 and sorted(os.listdir(into)) == ["账本"], f"{why}时拒绝，什么都不建（{code}：{text[:60]}）")

    # Cloned: answered at once, a project once the folder is there.
    remote = git_repo(ctx.path("new-projects", "remote", "calc"), {"calc.py": "print(1)\n"})
    said = ctx.api(*make({"git": {"url": Path(remote).as_uri(), "into": into}}))["cloning"]
    c((said["name"], said["state"]) == ("calc", "cloning"), f"从 Git 仓库克隆：马上返回，写着正在克隆（{said['name']} · {said['line']}）")
    cloned = wait(lambda: next((p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == said["id"]), None), "克隆完变成项目", 60)
    c(sorted(os.listdir(cloned["path"])) == [".git", "calc.py"] and [p["name"] for p in sidebar()["projects"] if p["id"] == said["id"]] == ["calc"]
      and sidebar()["cloning"] == [], f"克隆完变成同一个 id 的项目，文件和历史都在（{cloned['path']}）")
    gone = ctx.api(*make({"git": {"url": "file:///nowhere/gone.git", "into": into}}))["cloning"]["id"]
    row = wait(lambda: next((r for r in sidebar()["cloning"] if r["id"] == gone and r["state"] == "failed"), None), "克隆不了的写明原因", 60)
    c(row["line"] == "没克隆下来" and row["why"], f"克隆不了的留在侧栏，写明原因（{row['line']}：{row['why'][:60]}）")
    if ctx.app:
        ctx.app.until(lambda s: [(x["id"], x["failed"], x["line"], x["why"]) for x in s["sidebar"]["cloning"]] == [(gone, True, row["line"], row["why"])]
                      and said["id"] in [g["id"] for g in s["sidebar"]["projects"]], "侧栏写着哪个没克隆下来", "open start", "shot new-projects-failed")
        c(drawn(ctx.app.picture("new-projects-failed")), "应用：不用刷新，克隆好的项目列在侧栏，没克隆下来的写着原因（new-projects-failed.png）")
    ctx.api("DELETE", f"/api/setup/clones/{gone}")
    c(sidebar()["cloning"] == [] and sorted(os.listdir(into)) == ["calc", "账本"], "去掉后不再列出，没留下文件夹")
    code, text = ctx.api_error(*make({"git": {"url": "ext::sh -c whoami", "into": into}}))
    c(code == 400, f"会运行命令的地址拒绝（{code}：{text[:60]}）")

    # Deleted, once the person agrees: it goes with everything done in it, and its folder stays.
    pid, other = made["id"], said["id"]
    chat = ctx.api("POST", "/api/start", {"project": pid, "who": who, "text": "记一笔"})["id"]
    theirs = ctx.api("POST", "/api/start", {"project": other, "who": who, "text": "算一下"})["id"]
    loose = ctx.api("POST", "/api/start", {"project": "", "who": who, "text": "随口问一句"})["id"]
    for id_, words in ((chat, "记一笔"), (theirs, "算一下"), (loose, "随口问一句")):
        wait(lambda id_=id_, words=words: ctx.replied(id_, words), f"对话回复 {words}", 60)
    with open(os.path.join(folder, "账.md"), "w", encoding="utf-8") as f:
        f.write("一笔\n")
    asked = ctx.api("GET", f"/api/setup/projects/{pid}/deletion?lang=zh")
    c(asked["title"] == "删除项目「账本」？" and "会删除 1 个对话" in asked["text"] and "不能恢复" in asked["text"] and "项目文件夹" in asked["text"] and asked["warnings"] == [],
      f"删除之前写明会删掉什么、不能恢复、文件夹不动（{asked['text']!r}）")
    everywhere = lambda s: json.dumps([s["sidebar"][k] for k in ("projects", "loose", "byState", "leftovers")])  # noqa: E731
    busy = ctx.api("POST", "/api/start", {"project": pid, "who": who, "text": "慢慢记 [slow]"})["id"]
    asked = wait(lambda: next((a for a in [ctx.api("GET", f"/api/setup/projects/{pid}/deletion?lang=zh")] if a["warnings"]), None), "有事在做时单独写出来", 60)
    c("会删除 2 个对话" in asked["text"] and len(asked["warnings"]) == 1 and "1 件事还在进行，会先停下再删" in asked["warnings"][0] and "慢慢记" in asked["warnings"][0],
      f"还有对话在做时单独写出来（{asked['warnings']}）")
    if ctx.app:
        ctx.app.until(lambda s: pid in (s.get("memories") or {}), "它的记忆页看过", f"open memory:{pid}")
        st = ctx.app.until(lambda s: (s["asked"] or {}).get("title") == asked["title"] and chat in everywhere(s), "应用先问一句，答「取消」就不删",
                           f"open solo:{chat}", "answer no", f"delete-project {pid}", "shot-asked new-projects-asked")
        c((st["asked"]["text"], st["asked"]["warnings"], st["asked"]["ok"]) == (asked["text"], asked["warnings"], "删除") and pid in [p["id"] for p in ctx.api("GET", "/api/setup")["projects"]]
          and drawn(ctx.app.picture("new-projects-asked")), "应用：确认框里是服务端写的话，按钮是「删除」，取消后项目还在（new-projects-asked.png）")
        ctx.app.do(f"open project:{pid}", "answer yes", f"delete-project {pid}", timeout=60)
        for grouping in ("state", "project"):
            st = ctx.app.until(lambda s: s["sidebar"]["grouping"] == grouping and chat not in everywhere(s) and busy not in everywhere(s) and pid not in everywhere(s)
                               and theirs in everywhere(s) and loose in everywhere(s), f"按{grouping}分组的侧栏里没有它", f"sidebar group {grouping}")
        c(st["problems"] == [] and st["sidebar"]["leftovers"] is None and st["screen"] not in (f"project:{pid}", f"solo:{chat}")
          and not {f"project:{pid}", f"solo:{chat}"} & set(st["history"]["back"] + st["history"]["forward"]),
          f"应用：删除后，侧栏两种分组里都没有它和它的对话，它的页面关掉了，返回也回不去（{st['screen']}）")
        st = ctx.app.do("guide-language zh", timeout=60)  # The language chosen again reads everything again, as the service coming back does.
        c(st["problems"] == [], f"应用：重新读一遍时，不去读删掉的项目的记忆（{st['problems']}）")
    else:
        ctx.api("DELETE", f"/api/setup/projects/{pid}")
    bar = sidebar()
    c(chat not in json.dumps(bar) and pid not in json.dumps(bar) and [r["id"] for r in bar["loose"]] == [loose]
      and [r["id"] for p in bar["projects"] if p["id"] == other for r in p["records"]] == [theirs],
      "删除项目后，侧栏里没有它的对话，别的项目和临时对话一条不少")
    c(all(ctx.api_error("GET", f"/api/solos/{id_}")[0] == 404 for id_ in (chat, busy)) and ctx.replied(theirs, "算一下") and ctx.replied(loose, "随口问一句"), "它的对话读不到了，正在做的也停下删掉了，别的还在")
    c(open(os.path.join(folder, "账.md"), encoding="utf-8").read() == "一笔\n", "项目的文件夹不动")
    code, text = ctx.api_error("POST", "/api/start", {"project": pid, "who": who, "text": "再记一笔"})
    c(code == 400, f"删除的项目里不能再开始（{code}：{text[:60]}）")

    # A project removed by an older Janus left what was done in it: only its row went.
    db = sqlite3.connect(home_db(ctx.home), timeout=10)
    with db:
        db.execute("DELETE FROM configs WHERE kind = 'project' AND id = ?", (other,))
    db.close()
    left = sidebar()["leftovers"]
    c([r["id"] for r in left["records"]] == [theirs], "以前移除的项目留下的归成单独一组")
    if ctx.app:
        folded = lambda s: s["sidebar"]["leftovers"] and [r["id"] for r in s["sidebar"]["leftovers"]["records"]] == [theirs]  # noqa: E731
        st = ctx.app.until(folded, "应用列出这一组", "reload", "shot new-projects-leftovers-folded")
        c(st["sidebar"]["leftoversOpen"] is False and theirs not in json.dumps(st["sidebar"]["loose"]) and drawn(ctx.app.picture("new-projects-leftovers-folded")),
          "应用：侧栏最下面一组「以前移除的项目留下的」默认折起，不在临时对话里（new-projects-leftovers-folded.png）")
        ctx.app.until(lambda s: s["sidebar"]["leftoversOpen"] and (s.get("run") or {}).get("id") == theirs, "展开后能打开看", "sidebar leftovers open", f"open solo:{theirs}", "shot new-projects-leftovers")
        c(drawn(ctx.app.picture("new-projects-leftovers")), "应用：展开后能打开它的对话（new-projects-leftovers.png）")
        st = ctx.app.until(lambda s: s["sidebar"]["leftovers"] is None and loose in everywhere(s), "全部删除", "delete-leftovers")
        c(st["asked"]["title"] == "删除以前移除的项目留下的全部记录？" and st["problems"] == [] and st["screen"] != f"solo:{theirs}",
          f"应用：确认后全部删除，这一组不再出现（{st['asked']['text']!r}）")
    else:
        ctx.api("DELETE", "/api/leftovers")
    c(sidebar()["leftovers"] is None and ctx.api_error("GET", f"/api/solos/{theirs}")[0] == 404 and ctx.replied(loose, "随口问一句"), "一次删干净，临时对话还在")

    # Janus stops right after the project itself went, its mark in its place: the start finishes it.
    team = next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] not in (pid, other))
    # A run in it has a change of the person's on no branch: deleting it keeps that as a patch.
    with open(os.path.join(t.repo, "draft.md"), "w") as f:
        f.write("half done\n")
    carried = t.run("带上改动的任务", carry=True)
    carried.wait_event("run.created")
    carried.act("cancel")
    carried.wait_status("cancelled")
    left = ctx.api("POST", "/api/start", {"project": team["id"], "who": who, "text": "没删完的"})["id"]
    wait(lambda: any(e["type"] == "member.message" for e in ctx.api("GET", f"/api/solos/{left}")["events"]), "对话的第一轮", 60)
    ctx.server.stop()
    db = sqlite3.connect(home_db(ctx.home), timeout=10)
    with db:
        db.execute("DELETE FROM configs WHERE kind = 'project' AND id = ?", (team["id"],))
        mark = json.dumps({"id": team["id"], "name": team["name"], "startedAt": 1, "records": [], "said": []})
        db.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('project_deletion', ?, ?, 1)", (team["id"], mark))
    db.close()
    ctx.server.start()
    wait(lambda: ctx.api_error("GET", f"/api/solos/{left}")[0] == 404, "接着删完", 30)
    bar = sidebar()
    patch = os.path.join(ctx.home, "data", "deleted-runs", f"{carried.id}.patch")
    c([k["files"] for k in bar["kept"]] == [[patch]] and "half done" in open(patch, encoding="utf-8").read()
      and team["name"] in bar["kept"][0]["line"] and os.path.dirname(patch) in bar["kept"][0]["line"],
      f"重启后才删完，侧栏仍写着没合并的改动存在哪（{[k['line'] for k in bar['kept']]}）")
    if ctx.app:
        ctx.app.until(lambda s: [k["files"] for k in s["sidebar"]["kept"]] == [[patch]], "应用的侧栏写着补丁在哪", timeout=60)
        st = ctx.app.until(lambda s: patch in s["revealed"], "在 Finder 中显示补丁", "shot new-projects-kept", "click 在 Finder 中显示")
        c(drawn(ctx.app.picture("new-projects-kept")), "应用：侧栏底部写着补丁存在哪，点「在 Finder 中显示」选中它（new-projects-kept.png）")
        ctx.app.until(lambda s: s["sidebar"]["kept"] == [], "关掉以后不再提醒", "click 关闭")
    else:
        ctx.api("DELETE", f"/api/kept-patches/{team['id']}?until={bar['kept'][0]['keptAt']}")
    c(sidebar()["kept"] == [] and os.path.exists(patch), "关掉以后不再提醒，补丁还在")
    bar = sidebar()
    c(bar["projects"] == [] and bar["leftovers"] is None and [r["id"] for r in bar["loose"]] == [loose] and ctx.replied(loose, "随口问一句"),
      "删到一半时服务退出，下次启动接着删完，临时对话还在")
