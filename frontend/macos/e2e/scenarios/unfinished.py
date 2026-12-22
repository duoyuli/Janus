"""What a delivery leaves unfinished (docs/domains/20261031-run_lifecycle.md#delivery_conditions,
docs/domains/20261206-run_workdir.md#workdir_merge, docs/architecture/20261206-macos_run_page.md#review):
the lead is told once before delivery what its round left failed, the delivery says so in its pill
and its inbox entry, and its result stays off the person's branch until they accept it; reminders
that need no work, such as a critique done on the same kind of Agent, don't, and that delivery is
merged at once."""

import os
import subprocess

from lib import read_file, subtask
from scenarios import scenario
from scenarios.artifacts import page_html


def _head(repo):
    return subprocess.run(["git", "-C", repo, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()

REPORT = "## 结论\n能做的都做了。\n\n## 风险\nT1 没做成"


@scenario("unfinished")
def unfinished(ctx, c):
    """交付前核对和交付提醒的轻重：这一轮有失败的子任务时交付前告诉负责人一次再交付，状态胶囊、收件箱这一条和任务列表这一行都变橙色「已交付 · 有没完成的」，收件箱写明几个失败；结果先不放进用户的分支，交付卡片的按钮是「放进分支并验收」，验收后才合并；只有「挑错的和做的是同一种 Agent」这类提醒时照常「已交付 · 等你验收」，交付时就合并"""
    t = ctx.team("unfinished", members=("m1", "m2"), script={"T1": ["fail", "work-fail"], "T2": ["write:notes.md"]})
    start = _head(t.repo)
    branch = subprocess.run(["git", "-C", t.repo, "branch", "--show-current"], capture_output=True, text=True).stdout.strip()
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
    c("不会放进用户的分支" in told[0], f"核对里告诉负责人结果不会放进用户的分支（{told[0][-80:]!r}）")
    merge = delivered["merge"]
    c(merge["state"] == "held" and "1 个子任务失败" in merge["note"] and "没有放进" in merge["note"]
      and not run.has("run.merged") and _head(t.repo) == start and not os.path.exists(f"{t.repo}/notes.md"),
      f"有没完成的：照常交付，结果留在任务的副本里，用户的分支和目录都没动（{merge}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    review = view["review"]
    c(view["capsule"]["text"] == "已交付 · 有没完成的" and view["capsule"]["tone"] == "amber"
      and review["unfinished"]["failed"] == 1 and review["unfinished"]["text"] == "1 个子任务失败",
      f"服务端：状态胶囊变橙色，写明有没完成的（{view['capsule']}，{review['unfinished']}）")
    c(review["held"] and review["mergeWaits"] and review["accept"]["label"] == "放进分支并验收"
      and view["page"]["git"]["to"] == f"结果还没放进 {branch}：有没完成的",
      f"服务端：交付卡片的按钮是「放进分支并验收」，右栏写结果还没放进分支（{review['accept']}，{view['page']['git']['to']}）")
    page = view["page"]["issuesPage"]
    listed = page_html(ctx, run.id, page)[1] if page else ""
    c(review["unresolved"] == "1 个子任务失败" and "T1" in listed and "没有做成" in listed and "T2" not in listed,
      f"服务端：交付卡片只写一行「1 个子任务失败」，是哪一个在 Janus 发布的页面上，没提已完成的 T2（{review['unresolved']}，{page}）")
    entry = next(e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == run.id)
    c(entry["sub"] == "1 个子任务失败，还没放进你的分支：看过后验收就放进去",
      f"服务端：收件箱写明几个子任务失败、结果还没放进分支（{entry['sub']!r}）")
    row = next(r for r in ctx.api("GET", "/api/records?limit=500&lang=zh")["records"] if r["id"] == run.id)
    c(entry["tone"] == "amber" and row["label"] == {"text": "已交付 · 有没完成的", "tone": "amber"},
      f"服务端：收件箱这一条和任务列表里这一行也是橙色的「已交付 · 有没完成的」（{entry['tone']}，{row['label']}）")
    st = ctx.ui(c, run.id, lambda r, s: r["capsule"] == "已交付 · 有没完成的" and r["capsuleTone"] == "amber"
                and r["review"]["unresolved"] == review["unresolved"]
                and r["review"]["issuesPage"]["artifact"] == page["artifact"]
                and r["review"]["accept"] == "放进分支并验收" and r["review"]["mergeWaits"]
                and r["review"]["mergeNote"] == merge["note"] and r["git"]["to"] == view["page"]["git"]["to"],
                "状态胶囊是橙色的「已交付 · 有没完成的」，交付卡片上一行写着有几个没做成、下面是列出它们的页面，合并说明画成提醒，按钮是「放进分支并验收」，右栏写结果还没放进分支，和服务端一致",
                pages=("talk",))
    if st:
        inbox = ctx.app.until(lambda s: any(e["run"] == run.id and e["sub"] == entry["sub"] for e in s["pending"]),
                              "收件箱的副标题和服务端一致", "open inbox", "shot unfinished-inbox")
        c(inbox is not None, "应用：收件箱写着「1 个子任务失败，还没放进你的分支：看过后验收就放进去」（unfinished-inbox.png）")
    # Accepting puts the result on the branch.
    run.act("accept")
    run.wait_status("accepted")
    accepted = run.has("run.accepted")[-1]
    c(read_file(f"{t.repo}/notes.md") == "T2\n" and _head(t.repo) != start and "结果已合并到" in accepted["text"],
      f"验收后结果放进分支：notes.md 进了用户的目录（{accepted['text']}）")

    # Only light reminders: whoever critiqued the change runs on the same kind of Agent as whoever
    # made it. Nothing failed, so the lead isn't told and the delivery reads as usual.
    # A team of its own: the first run's word to finish (FAKE_DIR/lead-go) would end this one at once.
    light_team = ctx.team("unfinished-light", members=("m1",), lead="claude", script={"T2": ["write:notes.md"]})
    clean = light_team.run("只写一份笔记")
    clean.orchestrate(subtask("T2", light_team.member("m1")))
    clean.read_board(lambda b: "[完成] T2" in b)
    done = clean.finish(REPORT)["data"]
    c(not clean.has("run.delivery_held") and done["critique"] == {"rounds": 1, "sameKind": True} and done["issues"] == [],
      f"没有失败的子任务时不核对，挑过错就交付；挑错的和做的是同一种 Agent，照常列出（{done['critique']}，{done['issues']}）")
    c(done["merge"]["state"] == "merged" and read_file(f"{light_team.repo}/notes.md") == "T2\n",
      f"只有轻提醒时交付就合并进分支（{done['merge']}）")
    light = ctx.api("GET", f"{ctx.at(clean.id)}/view?lang=zh")
    c(light["capsule"]["text"] == "已交付 · 等你验收" and light["review"]["unfinished"]["failed"] == 0
      and light["review"]["critiqueNote"] == "挑错的和做的是同一种 Agent" and "unresolved" not in light["review"] and not light["page"]["issuesPage"],
      f"服务端：只有轻提醒时照常「已交付 · 等你验收」，提醒写在结果去向旁边，没有列问题的页面（{light['capsule']}，{light['review']['critiqueNote']}）")
    ctx.ui(c, clean.id, lambda r, s: r["capsule"] == "已交付 · 等你验收" and r["capsuleTone"] != "amber"
           and r["review"]["accept"] == "验收" and not r["review"]["mergeWaits"],
           "只有轻提醒时状态胶囊照常，不变橙色，按钮是「验收」", pages=("talk",))
