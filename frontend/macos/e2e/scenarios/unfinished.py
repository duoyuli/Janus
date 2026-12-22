"""What a delivery leaves unfinished (docs/domains/20261031-run_lifecycle.md#delivery_conditions,
docs/domains/20261206-run_workdir.md#workdir_merge, docs/architecture/20261206-macos_run_page.md#review):
the lead is told once before delivery what its round left failed, the delivery says so in its pill
and its inbox entry, and its result stays off the person's branch until they ask for it in the
conversation (docs/domains/20261206-run_workdir.md#workdir_merge_asked); reminders that need no work, such as a
critique done on the same kind of Agent, don't, and that delivery is merged at once."""

import os
import subprocess

from app import drawn
from lib import read_file, subtask
from scenarios import scenario
from scenarios.artifacts import page_html


def _head(repo):
    return subprocess.run(["git", "-C", repo, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()

REPORT = "## 结论\n能做的都做了。\n\n## 风险\nT1 没做成"


@scenario("unfinished")
def unfinished(ctx, c):
    """交付前核对和交付提醒的轻重：这一轮有失败的子任务时交付前告诉负责人一次再交付，状态胶囊、收件箱这一条和任务列表这一行都变橙色「已交付 · 有没完成的」，收件箱写明几个失败；结果先不放进用户的分支；负责人拿不出用户的话时 Janus 拒绝合并，用户在对话里说了合并才合并，卡片写明依据哪句话；看过任务页后交付从收件箱消失；只有「挑错的和做的是同一种 Agent」这类提醒时照常「已交付」，交付时就合并"""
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
    c(merge["state"] == "held" and "1 个子任务失败" in merge["note"] and merge["note"].startswith(f"结果还没合并进分支 {branch}：") and t.repo not in merge["note"]
      and not run.has("run.merged") and _head(t.repo) == start and not os.path.exists(f"{t.repo}/notes.md"),
      f"有没完成的：照常交付，结果留在任务的副本里，用户的分支和目录都没动（{merge}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    review = view["review"]
    c(view["capsule"]["text"] == "已交付 · 有没完成的" and view["capsule"]["tone"] == "amber"
      and review["unfinished"]["failed"] == 1 and review["unfinished"]["text"] == "1 个子任务失败",
      f"服务端：状态胶囊变橙色，写明有没完成的（{view['capsule']}，{review['unfinished']}）")
    c(review["held"] and review["mergeWaits"] and "asked" not in review and review["full"]
      and view["page"]["git"]["to"] == f"结果还没放进 {branch}：有没完成的",
      f"服务端：结果先没合并，右栏写结果还没放进分支（{review['stage']}，{view['page']['git']['to']}）")
    page = view["page"]["issuesPage"]
    listed = page_html(ctx, run.id, page)[1] if page else ""
    c(review["unresolved"] == "1 个子任务失败" and "T1" in listed and "没有做成" in listed and "T2" not in listed,
      f"服务端：交付卡片只写一行「1 个子任务失败」，是哪一个在 Janus 发布的页面上，没提已完成的 T2（{review['unresolved']}，{page}）")
    entry = next(e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == run.id)
    c(entry["sub"] == "1 个子任务失败，还没放进你的分支：看过后在对话里说一声就合并",
      f"服务端：收件箱写明几个子任务失败、结果还没放进分支（{entry['sub']!r}）")
    row = next(r for r in ctx.api("GET", "/api/records?limit=500&lang=zh")["records"] if r["id"] == run.id)
    c(entry["tone"] == "amber" and row["label"] == {"text": "已交付 · 有没完成的", "tone": "amber"},
      f"服务端：收件箱这一条和任务列表里这一行也是橙色的「已交付 · 有没完成的」（{entry['tone']}，{row['label']}）")
    if ctx.app:
        ctx.app.until(lambda s: any(e["run"] == run.id and e["sub"] == entry["sub"] for e in s["pending"]),
                      "收件箱的副标题和服务端一致", "open inbox", "shot unfinished-inbox")
        c(True, "应用：收件箱写着「1 个子任务失败，还没放进你的分支：看过后在对话里说一声就合并」（unfinished-inbox.png）")
    st = ctx.ui(c, run.id, lambda r, s: r["capsule"] == "已交付 · 有没完成的" and r["capsuleTone"] == "amber"
                and r["review"]["unresolved"] == review["unresolved"]
                and r["review"]["issuesPage"]["artifact"] == page["artifact"]
                and r["review"]["asked"] == "" and r["review"]["mergeWaits"]
                and r["review"]["mergeNote"] == merge["note"] and r["git"]["to"] == view["page"]["git"]["to"],
                "状态胶囊是橙色的「已交付 · 有没完成的」，交付卡片上一行写着有几个没做成、下面是列出它们的页面，合并说明画成提醒，右栏写结果还没放进分支，和服务端一致",
                pages=("talk",))
    if st:
        # On its page the person sees it: the entry leaves the inbox, on every client.
        ctx.app.until(lambda s: not [e for e in s["pending"] + s["later"] if e["run"] == run.id], "看过的交付离开收件箱", "open inbox")
        c(not [e for e in ctx.api("GET", "/api/inbox")["pending"] if e["run"] == run.id] and run.status() == "delivered",
          "应用开着任务页看过后，这次交付从收件箱消失，服务端也一样；任务仍是已交付，结果还没合并")
        # The bar's status, clicked with a subtask open: to the delivery that waits for their word.
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page subtask:T2")
        mention = ctx.app.do("mention", f"shot {run.id}-mention")["run"]
        c(mention["mentions"] == len(view["feed"]["mentions"]) == 1 and mention["jump"] == view["feed"]["mentions"][0]
          and drawn(ctx.app.picture(f"{run.id}-mention")),
          f"应用：T2 开着时点「@你」，和负责人的对话跳到结果还没合并的那次交付（{mention['jump']}，{run.id}-mention.png）")

    # The lead cannot merge on its own: Janus wants the person's words since the delivery.
    text, err = run.lead().call("merge", {"message": "看起来可以合并"})
    c(err and "没有合并" in text and "还没有说过话" in text and not run.has("run.merge_asked") and _head(t.repo) == start,
      f"负责人拿不出用户的话时 Janus 拒绝合并，写明原因（{text}）")
    early = run.has("user.message", to="lead")[0]["data"]["id"]
    text, err = run.lead().call("merge", {"message": early})
    c(err and "没有合并" in text and _head(t.repo) == start, f"Janus 自己发给负责人的消息不能当依据（{text.splitlines()[0]}）")
    said = run.say("T1 不用管了，合并吧")
    text, err = run.lead().call("merge", {"message": said})
    merged = run.has("run.merged")[-1]
    c(not err and f"已合并到分支 {branch}" in text and read_file(f"{t.repo}/notes.md") == "T2\n" and _head(t.repo) != start,
      f"用户在对话里说了合并，负责人交给 Janus 合并：notes.md 进了用户的目录（{text}）")
    c(merged["data"]["asked"] == {"message": said, "text": "T1 不用管了，合并吧"} and "依据：「T1 不用管了，合并吧」" in merged["text"],
      f"合并的事件和审计记下依据的消息和原话（{merged['text']}）")
    after = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    c(after["capsule"]["tone"] != "amber" and not after["review"]["mergeWaits"] and after["review"]["asked"] == "依据你说的：「T1 不用管了，合并吧」"
      and len(run.has("run.delivered")) == 1,
      f"服务端：卡片写明依据哪句话合并的，不再是橙色，也没有再交付一次（{after['capsule']}，{after['review']['asked']}）")
    ctx.ui(c, run.id, lambda r, s: r["capsule"] == after["capsule"]["text"] and r["review"]["asked"] == after["review"]["asked"]
           and not r["review"]["mergeWaits"] and r["git"]["to"] == after["page"]["git"]["to"],
           "交付卡片合并结果下面写着「依据你说的：…」，右栏写结果已合并到哪个分支", pages=("page talk",))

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
    c(light["capsule"]["text"] == "已交付" and light["review"]["unfinished"]["failed"] == 0
      and light["review"]["critiqueNote"] == "挑错的和做的是同一种 Agent" and "unresolved" not in light["review"] and not light["page"]["issuesPage"],
      f"服务端：只有轻提醒时照常「已交付」，提醒写在结果去向旁边，没有列问题的页面（{light['capsule']}，{light['review']['critiqueNote']}）")
    ctx.ui(c, clean.id, lambda r, s: r["capsule"] == "已交付" and r["capsuleTone"] != "amber"
           and not r["review"]["mergeWaits"],
           "只有轻提醒时状态胶囊照常，不变橙色", pages=("talk",))
