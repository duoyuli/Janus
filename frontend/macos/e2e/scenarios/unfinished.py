"""What a delivery leaves unfinished (docs/domains/20261031-run_lifecycle.md#delivery_conditions,
docs/architecture/20261206-macos_run_page.md#review): the lead is told once before delivery what its
round left failed, and the delivery says so in its pill and its inbox entry; reminders that need no
work, such as a change without an independent verification, don't."""

from lib import subtask
from scenarios import scenario

REPORT = "## 结论\n能做的都做了。\n\n## 风险\nT1 没做成"


@scenario("unfinished")
def unfinished(ctx, c):
    """交付前核对和交付提醒的轻重：这一轮有失败的子任务时交付前告诉负责人一次再交付，状态胶囊变橙色「已交付 · 有没完成的」，收件箱写明几个失败；只有「没有独立验证」这类提醒时照常「已交付 · 等你验收」"""
    t = ctx.team("unfinished", members=("m1", "m2"), script={"T1": ["fail", "work-fail"], "T2": ["write:notes.md"]})
    m = t.member
    run = t.run("写笔记，顺便做一件会失败的事")
    run.orchestrate(subtask("T1", m("m1")), subtask("T2", m("m2")))
    run.read_board(lambda b: "[失败] T1" in b and "[完成] T2" in b, timeout=90)
    delivered = run.finish(REPORT)["data"]
    held = run.has("run.delivery_held")
    told = [e["data"]["text"] for e in run.has("user.message") if "交付前核对" in e["data"].get("text", "")]
    c(len(held) == 1 and held[0]["data"]["subtasks"] == ["T1"] and len(told) == 1 and "T1" in told[0] and "失败了" in told[0]
      and "T2" not in told[0],
      f"交付前告诉负责人一次：这一轮的 T1 失败了，没提已完成的 T2（{len(held)} 次，{[x[:40] for x in told]}）")
    c(held[0]["seq"] < run.has("run.delivered")[-1]["seq"] and delivered["headline"] == "核对过了，按现在的结果交付。",
      f"负责人回过核对之后照常交付，交付报告是它这一轮最后的回复（{delivered['headline']!r}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    review = view["review"]
    c(view["capsule"]["text"] == "已交付 · 有没完成的" and view["capsule"]["tone"] == "amber"
      and review["unfinished"]["failed"] == 1 and review["unfinished"]["text"] == "1 个子任务失败",
      f"服务端：状态胶囊变橙色，写明有没完成的（{view['capsule']}，{review['unfinished']}）")
    c(any(s["serious"] for s in review["signals"] if s.get("subtask") == "T1")
      and not any(s["serious"] for s in review["signals"] if s.get("subtask") == "T2"),
      f"服务端：T1 的提醒算重的，T2「没有独立验证」算轻的（{[(s['kind'], s.get('subtask'), s['serious']) for s in review['signals']]}）")
    entry = next(e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == run.id)
    c(entry["sub"] == "1 个子任务失败", f"服务端：收件箱写明几个子任务失败（{entry['sub']!r}）")
    st = ctx.ui(c, run.id, lambda r, s: r["capsule"] == "已交付 · 有没完成的" and r["capsuleTone"] == "amber"
                and [x["serious"] for x in r["review"]["signals"]] == [x["serious"] for x in review["signals"]],
                "状态胶囊是橙色的「已交付 · 有没完成的」，交付卡片上重的提醒排在前面，和服务端一致", pages=("workbench",))
    if st:
        inbox = ctx.app.until(lambda s: any(e["run"] == run.id and e["sub"] == entry["sub"] for e in s["pending"]),
                              "收件箱的副标题和服务端一致", "open inbox", "shot unfinished-inbox")
        c(inbox is not None, "应用：收件箱写着「1 个子任务失败」（unfinished-inbox.png）")

    # Only light reminders: the change has no independent verification. Nothing failed, so the lead
    # isn't told and the delivery reads as usual.
    # A team of its own: the first run's word to finish (FAKE_DIR/lead-go) would end this one at once.
    light_team = ctx.team("unfinished-light", members=("m1",), script={"T2": ["write:notes.md"]})
    clean = light_team.run("只写一份笔记")
    clean.orchestrate(subtask("T2", light_team.member("m1")))
    clean.read_board(lambda b: "[完成] T2" in b)
    done = clean.finish(REPORT)["data"]
    unverified = [a["subtask"] for a in done["acceptance"] if a.get("unverified")]
    c(not clean.has("run.delivery_held") and unverified == ["T2"],
      f"没有失败的子任务时不核对，直接交付；改了文件没有独立验证照常列出（{unverified}，{done['acceptance']}）")
    light = ctx.api("GET", f"{ctx.at(clean.id)}/view?lang=zh")
    c(light["capsule"]["text"] == "已交付 · 等你验收" and light["review"]["unfinished"]["failed"] == 0
      and light["review"]["signals"] and not any(s["serious"] for s in light["review"]["signals"]),
      f"服务端：只有轻提醒时照常「已交付 · 等你验收」，提醒都不算重的（{light['capsule']}）")
    ctx.ui(c, clean.id, lambda r, s: r["capsule"] == "已交付 · 等你验收" and r["capsuleTone"] != "amber",
           "只有轻提醒时状态胶囊照常，不变橙色", pages=("workbench",))
