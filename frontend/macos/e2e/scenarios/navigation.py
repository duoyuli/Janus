"""返回 and 前进 through the app's pages (docs/architecture/20261206-macos_ui_conventions.md#navigation)."""

from app import drawn
from scenarios import scenario


@scenario("navigation")
def navigation(ctx, c):
    """返回与前进：从收件箱到项目页再到一个任务，⌘[ 一步步退回来，⌘] 再前进；任务右边开着子任务时，返回直接离开任务；新的跳转清空前进的记录；任务的时间线能折叠、再展开，换一页回来还是折叠的"""
    if not ctx.app:
        c(True, "没有应用，跳过")
        return
    t = ctx.team("navigation", members=("m1",))
    ws = t.project["id"]
    run = t.run("走一遍返回和前进")
    project, inbox, page = f"project:{ws}", "inbox", f"{ctx.owner(run.id)}:{run.id}"

    # Each batch is one walk: scenarios beside this one move the app between batches.
    st = ctx.app.do("open inbox", f"open project:{ws}", f"open {ctx.owner(run.id)}:{run.id}", "back", "shot-frame navigation-back")
    c(st["screen"] == project and st["history"]["back"][-1] == inbox
      and st["history"]["forward"] == [page] and drawn(ctx.app.picture("navigation-back")),
      f"应用：收件箱 → 项目页 → 任务，返回一步回到项目页，前进的记录是这个任务；窗口连同工具栏的后退、前进箭头截在 navigation-back.png（{st['history']}）")
    st = ctx.app.do("open inbox", f"open project:{ws}", f"open {ctx.owner(run.id)}:{run.id}", "back", "back", "forward")
    c(st["screen"] == project and st["history"]["forward"][-1] == page,
      f"应用：再退一步到收件箱，前进一步回到项目页（{st['screen']}）")
    st = ctx.app.do("open inbox", f"open project:{ws}", "back", "open start")
    c(st["screen"] == "start" and st["history"]["forward"] == [], "应用：新的跳转清空前进的记录")
    # What a run shows beside its conversation is no page of its own: 返回 leaves the run.
    st = ctx.app.do("open inbox", f"open {ctx.owner(run.id)}:{run.id}", "page changes", "back")
    c(st["screen"] == inbox and st["history"]["forward"] == [page],
      f"应用：任务右边开着「改动」时按返回，直接回到打开任务前的收件箱（{st['screen']}）")
    # Folding the timeline is the person's choice, kept from one page to the next.
    folded = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page timeline", "open inbox", f"open {ctx.owner(run.id)}:{run.id}", "shot-frame timeline-folded")
    opened = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page timeline", "shot-frame timeline-open")
    c(folded["timelineFolded"] and not opened["timelineFolded"]
      and drawn(ctx.app.picture("timeline-folded")) and drawn(ctx.app.picture("timeline-open")),
      "应用：任务的时间线收起后换一页回来还是收起的，再点一下展开；两种样子截在 timeline-folded.png 和 timeline-open.png")
