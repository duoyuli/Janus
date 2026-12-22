"""Where a project comes from and goes to (docs/domains/20261031-agents_and_employees.md#project_from):
a new empty folder, a repository cloned (one on this Mac, `JANUS_LOCAL_REMOTES`, so nothing leaves
it), and removed with what was done in it kept."""

import os

from app import drawn
from lib import git_repo, wait
from scenarios import scenario


@scenario("new-projects", own=True, budget=40)
def new_projects(ctx, c):
    """新建项目：新建空文件夹做项目，文件夹建好、名字就是它的名字，放的位置不存在、同名文件夹已经有了时拒绝，什么都不建；从 Git 仓库克隆时马上返回，克隆完变成同一个 id 的项目，文件和历史都在；克隆不了的写明原因，去掉后不再列出；不认的地址拒绝；移除项目后它的任务和对话留在侧栏的「已移除」里，还能打开，文件夹不动"""
    with ctx.private("new-projects", JANUS_LOCAL_REMOTES="1") as ctx:
        run(ctx, c)


def run(ctx, c):
    agent = ctx.team("new-projects").member_agent["id"]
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
    said = ctx.api(*make({"git": {"url": f"file://{remote}", "into": into}}))["cloning"]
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

    # Removed: what was done in it stays, under 「已移除」, and its folder is left alone.
    pid = made["id"]
    chat = ctx.api("POST", "/api/start", {"project": pid, "who": who, "text": "记一笔"})["id"]
    wait(lambda: ctx.replied(chat, "记一笔"), "对话回复", 60)
    ctx.api("DELETE", f"/api/setup/projects/{pid}")
    bar = sidebar()
    removed = next((p for p in bar["removed"] if p["id"] == pid), {})
    c(removed.get("name") == "账本" and [r["id"] for r in removed["records"]] == [chat]
      and pid not in [p["id"] for p in bar["projects"]] and chat not in [r["id"] for r in bar["loose"]],
      f"移除项目后，它的对话在侧栏的「已移除」里（{removed.get('name')}）")
    c([r["id"] for r in ctx.api("GET", f"/api/records?project={pid}")["records"]] == [chat] and ctx.replied(chat, "记一笔"), "记录还能按这个项目读到、打开")
    if ctx.app:
        st = ctx.app.until(lambda s: [(g["id"], g["name"], [r["id"] for r in g["records"]]) for g in s["sidebar"]["removed"]] == [(pid, "账本", [chat])]
                           and s["sidebar"]["cloning"] == [] and (s.get("run") or {}).get("id") == chat, "侧栏的「已移除」里有它的对话，还能打开",
                           f"open solo:{chat}", "shot new-projects-removed")
        c(pid not in [g["id"] for g in st["sidebar"]["projects"]] and drawn(ctx.app.picture("new-projects-removed")),
          "应用：移除的项目归在侧栏的「已移除」里，它的对话还能打开（new-projects-removed.png）")
    c(os.path.isdir(folder), "项目的文件夹不动")
    code, text = ctx.api_error("POST", "/api/start", {"project": pid, "who": who, "text": "再记一笔"})
    c(code == 400, f"移除的项目里不能再开始（{code}：{text[:60]}）")
