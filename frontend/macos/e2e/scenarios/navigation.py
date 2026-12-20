"""返回 and 前进 through the app's pages (docs/architecture/20261206-macos_ui_conventions.md#navigation)."""

from app import drawn
from scenarios import scenario


@scenario("navigation")
def navigation(ctx, c):
    """返回与前进：从收件箱到团队首页再到一个任务，⌘[ 一步步退回来，⌘] 再前进；在任务里先从子任务页回到工作台，再回到来的页面；新的跳转清空前进的记录"""
    if not ctx.app:
        c(True, "没有应用，跳过")
        return
    t = ctx.team("navigation", members=("m1",))
    ws = t.ws["id"]
    run = t.run("走一遍返回和前进")
    home, inbox, page = f'home("{ws}")', "inbox", f'run("{run.id}")'

    # Each batch is one walk: scenarios beside this one move the app between batches.
    st = ctx.app.do("open inbox", f"open home:{ws}", f"open {ctx.owner(run.id)}:{run.id}", "back", "shot-frame navigation-back")
    c(st["screen"].endswith(home + ")") and st["history"]["back"][-1].endswith(inbox + ")")
      and st["history"]["forward"] == [f"Optional(JanusKit.Screen.{page})"] and drawn(ctx.app.picture("navigation-back")),
      f"应用：收件箱 → 团队首页 → 任务，返回一步回到团队首页，前进的记录是这个任务；窗口连同工具栏的后退、前进箭头截在 navigation-back.png（{st['history']}）")
    st = ctx.app.do("open inbox", f"open home:{ws}", f"open {ctx.owner(run.id)}:{run.id}", "back", "back", "forward")
    c(st["screen"].endswith(home + ")") and st["history"]["forward"][-1].endswith(page + ")"),
      f"应用：再退一步到收件箱，前进一步回到团队首页（{st['screen']}）")
    st = ctx.app.do("open inbox", f"open home:{ws}", "back", "open new-chat")
    c(st["screen"].endswith("newChat)") and st["history"]["forward"] == [], "应用：新的跳转清空前进的记录")
    # Inside a run, 返回 first leaves the subtask's page for the workbench, then goes to the page before.
    st = ctx.app.do("open inbox", f"open {ctx.owner(run.id)}:{run.id}", "page subtask:T1", "back")
    c(st["screen"].endswith(page + ")") and st["history"]["back"][-1].endswith(inbox + ")"),
      f"应用：在子任务页按返回，先回到这个任务的工作台，没有离开任务（{st['screen']}）")
    st = ctx.app.do("open inbox", f"open {ctx.owner(run.id)}:{run.id}", "page subtask:T1", "back", "back")
    c(st["screen"].endswith(inbox + ")"), f"应用：再按一次返回，回到打开任务前的收件箱（{st['screen']}）")
