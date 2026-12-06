"""The steward's proactive judging (docs/domains/20261202-steward.md), on a server of its own so
it runs beside `steward` instead of after it: judging waits for the conversation to be quiet and
for the first notification to have waited, which on one server would follow all of `steward`."""

import os

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import notification_db, same_view, stand_in_sidecar


@scenario("steward-judge", own=True, budget=45)
def steward_judge(ctx, c):
    """管家的主动判断：系统通知的每个应用有三档，说明写着发什么、发给哪个模型；应用设成「主动判断」后，用户空闲时管家判断来的事，急的主动告诉、其余不打扰，通知信息源的卡片写着今天的数字，主动提醒的开关和安静时段也在这张卡片上；应用显示的每一块都和服务端的视图一致"""
    # The shared server's short waits (`product.SHORT_WAITS`): the steward's minute is 2 seconds,
    # the quiet conversation 6 and a batch's first wait 2, instead of 1, 3 and 1 minutes; the
    # backend's tests hold the real ones. Its own home folder: Notification Center's database
    # there is this scenario's, not the one `steward` writes on the shared server.
    with ctx.private("steward-judge", own_host_home=True, **ctx.short_waits) as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    same = lambda what, pick: same_view(ctx, what, pick)
    # No daily brief of its own: it would be a message in the conversation's quiet spell.
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-judge-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    usernoted = os.path.join(ctx.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db")
    notification_db(usernoted, [("com.tencent.xinwechat", "王总", "明天上午十点开会，带上季度报表")])
    note = ctx.api("POST", "/api/steward/sources", {"kind": "notifications"})

    # WeChat put on 「主动判断」 in the app; what comes in after is judged once the person has left
    # the steward alone and the first notification has waited. The stand-in tells what says 「急」
    # and lets the rest be.
    st = same("应用的档位和说明和服务端一致", lambda a: (a["setup"]["tiers"], a["setup"]["tierNote"], a["setup"]["proactive"]))
    tiers = [t["label"] for t in st["steward"]["setup"]["tiers"]]
    c(tiers == ["不读", "只收集", "主动判断"] and st["steward"]["setup"]["proactive"] is True
      and "stand-in" in st["steward"]["setup"]["tierNote"] and "1500" in st["steward"]["setup"]["tierNote"],
      f"系统通知的每个应用有三档 {tiers}，说明写着发哪些字段、发给哪个模型；主动提醒默认开着")
    app.do("open steward", "steward-quiet 00:00 00:00")
    same("应用把安静时段设成没有，和服务端一致", lambda a: (a["setup"]["quietFrom"], a["setup"]["quietTo"]))
    app.until(lambda s: (s.get("notificationApps") or {}).get(note["id"], {}).get("apps") is not None,
              "系统通知的卡片读出有通知的应用", "open steward", "steward-page sources")
    app.do("open steward", f"steward-notice-app {note['id']} com.tencent.xinwechat judge")
    wait(lambda: [(a["app"], a["tier"]) for a in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["id"] == note["id"])["apps"]]
         == [("com.tencent.xinwechat", "judge")], "微信改成主动判断", 30)
    app.do("open steward", "steward-page sources", f"steward-source-open {note['id']}", "scroll-end", "shot steward-tiers")
    c(drawn(app.picture("steward-tiers")), "应用：系统通知卡片里每个应用一个档位菜单，下面写着会发什么（steward-tiers.png）")
    notification_db(usernoted, [("com.tencent.xinwechat", "王总", "急：合同今天下班前要签字"), ("com.tencent.xinwechat", "群聊", "周末一起吃饭吗")], ago=0)
    seen = lambda: ctx.api("GET", "/api/steward?lang=zh")["seen"]
    n = lambda label: next(t["n"] for t in seen()["today"] if t["label"] == label)
    c(wait(lambda: n("告诉你") == 1 and n("没打扰") == 1, "空闲后判断完两件事", 90),
      "会话静默够久、第一件事等够之后，管家自己判断了两件事，没有人点什么")
    view = ctx.api("GET", "/api/steward?lang=zh")
    tells = [m for m in view["messages"] if m["kind"] == "tell"]
    tell = tells[-1] if tells else {"parts": {}}
    c(len(tells) == 1 and tell["parts"]["title"] == "有件急事要你看" and "合同今天下班前要签字" in tell["parts"]["fact"] and tell["parts"]["next"] == "看一眼",
      f"写「急」的那条告诉了用户：对话里一条「主动告诉你」，标题和下一步是模型交的，出处是 Rust 从证据里写的（{tell['parts'].get('fact')}）；另一条没打扰")
    c(view["seen"]["line"] == "今天看了 2 件：告诉你 1 件、留下 0 件、没打扰 1 件", f"通知信息源写着今天的数字：{view['seen']['line']}")
    same("应用的今天的数字和主动告诉你的消息和服务端一致", lambda a: (a["seen"], [(m["id"], m["kind"], m["parts"]) for m in a["messages"]]))
    app.do("open steward", "steward-page sources", "shot steward-seen", "steward-page home", "shot steward-tell")
    c(drawn(app.picture("steward-seen")) and drawn(app.picture("steward-tell")),
      "应用：通知信息源的卡片写着今天的数字（steward-seen.png）；主页对话里是「主动告诉你」的卡片（steward-tell.png）")
    st = app.do("open steward", "steward-page sources", "shot steward-proactive")
    c(drawn(app.picture("steward-proactive")) and st["settings"] is False,
      "应用：通知信息源的卡片上有主动提醒的开关和安静时段（steward-proactive.png）")
    # Switched off, nothing is judged any more and judged apps stay as they were.
    app.do("open steward", "steward-proactive off")
    st = same("应用关掉了主动提醒，和服务端一致", lambda a: a["setup"]["proactive"])
    c(st["steward"]["setup"]["proactive"] is False, "关掉主动提醒，服务端存下了")
    app.do("open steward", "steward-proactive on", "steward-quiet 22:00 08:00")
    same("主动提醒和安静时段改回默认，和服务端一致", lambda a: (a["setup"]["proactive"], a["setup"]["quietFrom"], a["setup"]["quietTo"]))
