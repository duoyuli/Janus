"""A lead whose turn is over while its collaborators go on (docs/domains/20261031-goal_mode.md#lead_rest):
nothing asks the person, on the project page, in the sidebar or in the inbox, and the lead reads as
waiting for its collaborators; the person can take it over meanwhile and hand it back. A subtask the person took over still asks. A run they paused does not:
the pause is their own decision, and the lists and the run page say it is paused."""

from app import drawn
from lib import subtask, wait
from scenarios import listed, scenario


@scenario("lead_rests", budget=60)
def lead_rests(ctx, c):
    """负责人一轮结束、协作者还在做时不提醒用户：项目页、侧栏和收件箱都没有「等你」，任务显示「团队干活中」，负责人写「在等协作者」，用户照常能给它发消息，也能在应用里点「接管」接过它，交还后接着等协作者；用户打断并接管的子任务停下来时照旧「等你回话」，交还后消失；用户暂停了任务、正在做的做完后也不提醒，列表和任务页写「已暂停」、能点「继续」，继续后照常交付"""
    t = ctx.team("lead-rests", members=("m1", "m2"), script={"T1": ["ok"], "T2": ["hold:t2-go"], "T3": ["ok"]})
    ws = t.project["id"]
    run = t.run("研究一下这只股票")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")), subtask("T3", t.member("m2")))
    run.wait_event("subtask.succeeded", subtask="T1")
    run.wait_event("attempt.started", subtask="T2")

    def served():
        """What the service asks the person of this run: its entries, the project's number, its row."""
        inbox = ctx.api("GET", "/api/inbox?lang=zh")
        rows = ctx.api("GET", f"/api/records?project={ws}&lang=zh")["records"]
        return ([e for e in inbox["pending"] + inbox["later"] if e["run"] == run.id], inbox["projectCounts"].get(ws, 0),
                next(r for r in rows if r["id"] == run.id))

    def lead():
        view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
        return view, next(m["line"] for m in view["members"] if m["lead"])

    def app_asks(n, what, shot):
        """The app's sidebar, project page and inbox show `n` things of this run waiting on the person."""
        if not ctx.app:
            return
        group = lambda s: next(g for g in s["sidebar"]["projects"] if g["id"] == ws)  # noqa: E731

        def shows(s):
            row = listed(s, ws).get(run.id) or {}
            return (len([e for e in s["pending"] + s["later"] if e["run"] == run.id]) == n and group(s)["waiting"] == n
                    and row.get("waiting") == n and row["time"].startswith("等你") == (n > 0))
        ctx.app.until(shows, what, f"open project:{ws}")
        ctx.app.do(f"open project:{ws}", f"shot {shot}-project", "open inbox", f"shot {shot}-inbox")
        c(drawn(ctx.app.picture(f"{shot}-project")) and drawn(ctx.app.picture(f"{shot}-inbox")),
          f"应用：{what}（{shot}-project.png、{shot}-inbox.png）")

    # The lead ends its goal with T2 at work and T3 behind it.
    waiting = "这一轮已结束，在等协作者：T2、T3"
    t.fake.finish_lead("目标已完成")
    run.wait_event("member.status", actor="lead", data__note="goal_done")
    entries, count, row = served()
    view, line = lead()
    c(not entries and count == 0 and row["waiting"] == 0 and row["atWork"],
      f"服务端：负责人这一轮结束、T2 还在做，收件箱没有这个任务，项目的数字是 0，任务在做（{entries}，{count}，{row['time']!r}）")
    c(view["capsule"]["text"] == "团队干活中" and line == waiting and not view["cards"] and not view["board"]["pending"],
      f"服务端：任务页没有待处理的卡片，负责人写着在等谁（{view['capsule']['text']}，{line}）")
    app_asks(0, "项目页、侧栏和收件箱都没有「等你」", "lead-rests")

    run.say("进展如何？")
    entries, count, _ = served()
    composer = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=member:lead")["sessions"]["member:lead"]["mode"]
    c(not entries and count == 0 and lead()[1] == waiting and composer["state"] == "托管中 · 在等协作者" and composer["enabled"],
      f"用户给负责人发消息，它答完接着等协作者，还是不提醒（{composer['state']}）")
    ctx.ui(c, run.id, lambda r, s: r["capsule"] == "团队干活中" and not r["cards"] and any(m["line"] == waiting for m in r["members"]),
           "任务页显示「团队干活中」，负责人写着在等协作者", pages=("talk",))

    # The person takes the lead over while it is out of its turn: the button does it, on the page and on record.
    if ctx.app:
        ctx.app.until(lambda s: "接管" in s["clickable"], "负责人的输入框上有「接管」", f"open {ctx.owner(run.id)}:{run.id}", "page talk")
        ctx.app.do("click 接管")
    else:
        run.act("takeOver", member="lead")
    run.wait_event("session.taken_over", actor="user")
    entries = wait(lambda: served()[0], "接管的负责人等用户", 30)
    held = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=member:lead")["sessions"]["member:lead"]["mode"]["state"]
    c([e["title"] for e in entries] == ["你接管了负责人，它在等你的消息"] and held == "人工接管 · 等你回话",
      f"负责人空闲时点「接管」，会话由用户接管（{held}，{[e['title'] for e in entries]}）")
    if ctx.app:
        ctx.app.until(lambda s: "交还托管" in s["clickable"], "接管后负责人的输入框上有「交还托管」", "shot lead-rests-taken")
        ctx.app.do("click 交还托管")
    else:
        run.act("handBack", member="lead")
    run.wait_event("session.handed_back", to="lead")
    wait(lambda: lead()[1] == waiting, "交还后负责人答完一轮，接着等协作者", 30)
    c(not served()[0], "交还后不再提醒，负责人接着等协作者")

    # A subtask the person stopped and holds waits for them.
    run.act("interrupt", subtask="T2")
    wait(lambda: served()[0], "打断后的 T2 等用户", 30)
    entries, count, _ = served()
    c([(e["label"], e["title"]) for e in entries] == [("等你回话", f"「{view_name(view, t.member('m2'))}」这一轮结束，等你回话")] and count == 1,
      f"用户打断并接管的 T2 停下来，照旧提醒「等你回话」（{[e['title'] for e in entries]}）")
    app_asks(1, "接管的子任务停下来时，项目页、侧栏和收件箱都有 1 件等你", "lead-rests-held")
    run.act("handBack", subtask="T2")
    run.wait_event("session.handed_back", subtask="T2")
    c(not served()[0], "交还托管后不再提醒")

    # Paused by the person: what is at work finishes, and nothing asks for their own pause.
    run.act("pause")
    run.wait_event("run.paused")
    c(not served()[0], "用户暂停任务时 T2 还在做，不提醒")
    t.fake.touch("t2-go")
    run.wait_event("subtask.succeeded", subtask="T2")
    rest = "这一轮已结束，任务暂停着，继续后接着做：T3"
    view, line = wait(lambda: (lambda v: v if v[1] == rest else None)(lead()), "T2 做完后负责人写着任务暂停着", 30)
    entries, count, row = served()
    c(not entries and count == 0 and row["waiting"] == 0 and row["time"] == row["label"]["text"] == "已暂停" and not row["atWork"],
      f"服务端：暂停着、没有人在做事时也不提醒，列表写「已暂停」（{entries}，{count}，{row['time']!r}）")
    c(view["capsule"]["text"] == "已暂停" and not view["cards"] and view["actions"]["resume"]["ok"],
      f"服务端：任务页写「已暂停」，能点「继续」（{view['capsule']['text']}，{view['actions']['resume']}）")
    app_asks(0, "暂停着、没有人在做事时，项目页、侧栏和收件箱都没有「等你」", "lead-rests-paused")
    if ctx.app:
        ctx.app.until(lambda s: listed(s, ws)[run.id]["time"] == "已暂停", "侧栏里这个任务写「已暂停」")
    ctx.ui(c, run.id, lambda r, s: r["capsule"] == "已暂停" and not r["cards"], "任务页显示「已暂停」，没有要处理的卡片", pages=("talk",))
    run.act("resume")
    run.wait_event("run.delivered", timeout=60)
    c(run.has("subtask.succeeded", subtask="T3") and not [e for e in served()[0] if e["kind"] != "delivered"],
      "继续后 T3 做完，照常交付，没有别的提醒")


def view_name(view, member):
    return next(m["name"] for m in view["members"] if m["id"] == member)
