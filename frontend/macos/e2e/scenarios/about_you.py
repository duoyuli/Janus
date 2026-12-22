"""「关于你」 (docs/domains/20261206-steward_wiki.md#about_you): the two sections of the person's wiki
page go into every chat's and team run's system layer, recorded on the session; Settings › 管家 ›
隐私 turns it off for all, each project for what is done in it. On a server of its own, since it switches
what every session gets."""

import json
from urllib.parse import quote

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import same_view

ME = ("# 我\n\n## 身份与工作\n- 后端工程师，住在杭州\n\n## 做事的方式\n- 先给结论再说原因\n\n"
      "## 偏好\n- 回复用中文，不要客套话\n\n## 习惯\n- 周三下午不开会\n")


def layers(fake):
    """The system layer of each session the stand-in agent opened anew, oldest first."""
    return [json.loads(line.split(" ", 3)[3]) for line in fake.calls().splitlines() if line.startswith("layer new ")]


LEAD = "你是 Janus 团队的负责人"


def lead_layer(fake, before, what):
    """The system layer of the first lead session opened after the first `before` sessions."""
    return wait(lambda: next((l for l in layers(fake)[before:] if LEAD in l), None), what, 60)


@scenario("about-you", own=True, budget=60)
def about_you(ctx, c):
    """关于你：Wiki「我」页的「做事的方式」「偏好」两节在对话和团队任务开始时进了会话的系统层，「身份与工作」「习惯」不带；会话页记着带了几条和「我」页的提交；「设置 › 管家 › 隐私」的总开关默认打开、写明会发给 Agent 的服务商，关掉后新对话不带；项目默认带上「关于你」，项目单独关掉后在里面做的任务和对话都不带、临时对话照样带；「我」页上写着现在带几条；应用显示的和服务端一致"""
    with ctx.private("about-you") as ctx:
        run(ctx, c)


def run(ctx, c):
    app = ctx.app
    t = ctx.team("about-you", members=("m1",))
    ws = t.project["id"]
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "我", "text": ME})

    # A chat opened now: the two sections in its system layer, after nothing and before the
    # employee's instructions; the other sections stay home.
    chat = ctx.chat(t.member("m1"), "你好")
    layer = layers(t.fake)[-1]
    c("关于你（用户自己在 Wiki 里维护的偏好和做事的方式" in layer and "先给结论再说原因" in layer and "回复用中文，不要客套话" in layer,
      "对话的系统层带着「关于你」：写明是用户维护的偏好、目标和用户的话优先，下面是两节的条目")
    c("后端工程师" not in layer and "周三下午" not in layer, "「身份与工作」「习惯」两节不带")
    told = [e for e in ctx.api("GET", ctx.at(chat))["events"]
            if e["type"] == "session.prompt" and (e.get("data") or {}).get("channel") == "about_you"]
    commit = ctx.api("GET", f"/api/steward/wiki/page?name={quote('我')}&lang=zh")["history"][0]["commit"]
    c(len(told) == 1 and told[0]["data"]["items"] == 2 and told[0]["data"]["leftOut"] == 0 and told[0]["data"]["commit"] == commit,
      f"对话里记着带了「关于你」：2 条，「我」页的提交 {commit[:7]}")
    if app:
        rows = lambda r: ((r.get("conversations") or {}).get("member:lead") or {}).get("rows") or []
        ctx.ui(c, chat, lambda r, s: any(x["kind"] == "section" and "about_you" in x["injected"] for x in rows(r)),
               "对话开头列出的系统层里有「关于你」", pages=("open solo:" + chat,), on=("density detail",))
        app.do("density summary")

    # A team's run: the lead gets it after its collaboration text; the project says so.
    before = len(layers(t.fake))
    r = t.run("写一份周报")
    layer = lead_layer(t.fake, before, "负责人的会话打开")
    c("先给结论再说原因" in layer and layer.index(LEAD) < layer.index("关于你（"), "团队任务的负责人在协作说明之后拿到「关于你」")
    c(any((e.get("data") or {}).get("channel") == "about_you" for e in r.events() if e["type"] == "session.prompt"),
      "任务里记着向负责人注入了「关于你」")
    r.finish()
    def project():
        return next(x for x in ctx.api("GET", "/api/setup?lang=zh")["projects"] if x["id"] == ws)
    def shows(on):
        return lambda s: next(p["aboutYou"] for p in s["projects"] if p["id"] == ws) is on
    c(project()["aboutYou"] is True and project()["aboutYouStatus"] == "带上", f"项目默认带上「关于你」（{project()['aboutYouStatus']}）")
    me = ctx.api("GET", f"/api/steward/wiki/page?name={quote('我')}&lang=zh")
    c(me["aboutYou"] == "现在会带 2 条。", f"「我」页上写着现在带几条（{me['aboutYou']}）")
    if app:
        app.until(shows(True), "项目设置里的「带上关于你」开着", f"open project:{ws}", f"project {ws}", "shot about-you-project")
        c(drawn(app.picture("about-you-project")), "应用：项目设置里「带上关于你」的开关开着（about-you-project.png）")
        app.do("close-sheet")

    # The project turns it off: what is done in it goes without, alone or as a team; a temporary
    # chat still gets it.
    ctx.api("POST", "/api/setup/projects", {"id": ws, "aboutYou": False})
    c(project()["aboutYou"] is False and project()["aboutYouStatus"] == "已关闭", "项目单独关掉了「关于你」")
    ctx.api("POST", "/api/setup/projects", {"id": ws, "name": "about-you"})
    c(project()["aboutYou"] is False, "保存项目时不带这个开关，它保持原样")
    before = len(layers(t.fake))
    r2 = t.run("再写一份周报")
    c("关于你（" not in lead_layer(t.fake, before, "第二个任务的负责人会话打开"), "关掉之后，这个项目里的任务不带「关于你」")
    r2.finish()
    before = len(layers(t.fake))
    ctx.api("POST", "/api/start", {"project": ws, "who": {"employee": t.member("m1")}})
    alone = wait(lambda: layers(t.fake)[before:], "项目里的对话打开会话", 60)[0]
    c("关于你（" not in alone, "一个人在这个项目里做也不带")
    ctx.chat(t.member("m1"), "还在吗")
    c("关于你（" in layers(t.fake)[-1], "项目关掉不影响临时对话")
    if app:
        app.until(shows(False), "关掉后应用不刷新也跟着变")
        app.do(f"project-switch {ws} aboutYou on")
        wait(lambda: project()["aboutYou"] is True, "在应用里打开，服务端跟着开", 20)
        app.do(f"project-switch {ws} aboutYou off")
        c(wait(lambda: project()["aboutYou"] is False, "在应用里关掉，服务端跟着关", 20), "应用：项目设置里的「带上关于你」开关和服务端互相跟着变")

    # Settings › 管家 › 隐私: on by default, saying where it goes; off, a new chat goes without.
    setting = ctx.api("GET", "/api/steward?lang=zh")["setup"]["aboutYou"]
    c(setting["on"] is True and "服务商" in setting["note"] and setting["line"] == "现在会带 2 条。",
      f"「设置 › 管家 › 隐私」默认带上「关于你」，写明会发给 Agent 的服务商（{setting['line']}）")
    if app:
        shown = same_view(ctx, "应用的「关于你」开关和服务端一致", lambda a: a["setup"]["aboutYou"])["steward"]["setup"]["aboutYou"]
        c(shown["on"] is True and shown["line"] == "现在会带 2 条。", "应用：「关于你」开关和下面的一行与服务端一致")
    ctx.api("PUT", "/api/steward/settings", {"aboutYou": False})
    ctx.chat(t.member("m1"), "关掉以后")
    c("关于你（" not in layers(t.fake)[-1], "总开关关掉后，新对话不带「关于你」")
    ctx.api("PUT", "/api/steward/settings", {"aboutYou": True})
