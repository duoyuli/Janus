"""The steward over Telegram: the bot's token pasted in Settings, the account that pressed Start confirmed, words and
buttons on the phone, and what stops it, against a stand-in of Telegram on the loopback (`JANUS_TELEGRAM_URL`)."""

import json
import os

from lib import wait
from scenarios import scenario
from scenarios.steward import channel, press, same_view, shot
from stand_in_steward import stand_in_sidecar
from stand_in_telegram import ME, SECRET, STRANGER, TOKEN, Telegram


@scenario("telegram", own=True, budget=45)
def telegram(ctx, c):
    """管家接 Telegram：设置 › 管家的「聊天渠道」先写明经过 Telegram 的服务器、不是端到端加密，写着去 @BotFather 怎样拿令牌；令牌不对就说不对；粘贴令牌后画出二维码和链接，没扫码就找来的人得到一句怎样连接，每人一次，不算绑定；手机上点了「开始」，应用写出是哪个账号，确认后才连上；令牌只在密钥文件里，不进视图和日志；别人发来的话不进对话，自己的话有回答；草稿和提问下面带按钮，点了就派出、就回答，按钮换成结果，别人点、再点都不起作用；转发来的话不回答提问；在应用里先回答了的，手机上的按钮也换成结果；令牌被撤销时写着怎样重新连接；断开后凭据删掉"""
    bot = Telegram()
    try:
        with ctx.private("telegram", JANUS_TELEGRAM_URL=bot.url) as ctx:
            run(ctx, c, bot)
    finally:
        bot.server.shutdown()


def both(ctx, c, name, what, *lines):
    """The page in light and in dark."""
    for look, words in (("light", "浅色"), ("dark", "深色")):
        shot(ctx, c, f"{name}-{look}", f"应用：{what}，{words}（{name}-{look}.png）", f"appearance {look}", *lines)
    if ctx.app:
        ctx.app.do("appearance system")


def run(ctx, c, bot):
    stand_in_sidecar(ctx.home, ctx.python)
    connect = "/api/steward/channels/telegram/connect"

    def same(what, pick, *lines, want=lambda _: True):
        """Until the app's Telegram part shows `pick` as the server's does, and it is what `want` waits for."""
        return same_view(ctx, what, lambda a: pick(channel(a, "telegram")), *(lines or ("open settings:channels",)), want=want)

    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-telegram-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    st = same("Telegram 没连", lambda w: (w["state"], w["intro"], w["ways"]), want=lambda p: p[0] == "off")
    w = channel(st["steward"], "telegram")
    way = w["ways"][0]
    c("不是端到端加密" in w["intro"][0] and "Telegram 的服务器" in w["intro"][0] and any("@BotFather" in g for g in way["guide"])
      and way["inputs"][0]["secret"] is True, "连接前写明经过 Telegram 的服务器、不是端到端加密，写着去 @BotFather 怎样拿令牌，令牌框不显示原文")
    both(ctx, c, "steward-telegram-off", "没连时，要知道的几句、拿令牌的步骤和令牌框画出来了", "open settings:channels", "steward-channel telegram open")

    if ctx.app:
        ctx.app.until(lambda s: s["stewardChannel"] == "wechat", "换到微信", "click 微信")
        ctx.app.until(lambda s: s["stewardChannel"] == "telegram" and s["stewardChannelsOpen"] == ["telegram"], "换回来", "click Telegram")
        c(True, "展开着连接步骤时去看微信再回来，步骤还展开着")

    press(ctx, "steward-channel telegram connect token=123:not-a-token", "POST", connect, {"given": {"token": "123:not-a-token"}})
    st = same("令牌不对", lambda w: (w["state"], w["problem"]), want=lambda p: p[1] is not None)
    c("令牌不对" in json.dumps(channel(st["steward"], "telegram")["problem"], ensure_ascii=False) and not bot.calls, "不像令牌的不发出去，写着令牌不对")
    shot(ctx, c, "steward-telegram-bad", "应用：令牌不对的说明画出来了（steward-telegram-bad.png）", "open settings:channels", "steward-channel telegram open")

    press(ctx, f"steward-channel telegram connect token={TOKEN}", "POST", connect, {"given": {"token": TOKEN}})
    st = same("应用画出二维码", lambda w: (w["state"], (w["binding"] or {}).get("step"), (w["binding"] or {}).get("qr")), want=lambda p: p[1] == "scan")
    b = channel(st["steward"], "telegram")["binding"]
    c(b["qr"].startswith("https://t.me/my_janus_bot?start=") and b["link"]["url"] == b["qr"], "二维码和链接都打开和机器人的对话，带着一次性代码")
    shot(ctx, c, "steward-telegram-scan", "应用：二维码、链接和接下来的几步画出来了（steward-telegram-scan.png）", "open settings:channels")
    # Found by search, or with a code that is none: told where the code is, each once, and nobody is bound by it.
    told = lambda: [(b["chat_id"], b["text"]) for m, b in bot.calls if m == "sendMessage" and "还没连上" in b["text"]]
    bot.says("/start")
    bot.says("/start 0123", STRANGER)
    wait(lambda: len(told()) == 2, "没带代码的两个人都有回应", 60)
    bot.says("在吗")
    bot.says("/start 0123", STRANGER)
    wait(lambda: not bot.updates, "又说的话收下了", 60)
    w = channel(ctx.api("GET", "/api/steward?lang=zh"), "telegram")
    c([who for who, _ in told()] == [str(ME), str(STRANGER)] and "二维码或链接" in told()[0][1] and "Not connected yet" in told()[0][1] and w["binding"]["step"] == "scan",
      f"没扫码就找来的，回一句怎样连接，每人一次，仍在等扫码（{told()[0][1]}）")
    bot.says("/start " + b["qr"].split("start=")[1])
    st = same("点了开始", lambda w: (w["title"], (w["binding"] or {}).get("who")), want=lambda p: p[1] is not None)
    w = channel(st["steward"], "telegram")
    c(w["title"] == "连到小明（@ming）？" and w["binding"]["who"]["confirm"] == "是我，连接", f"写出点了「开始」的是哪个账号，等用户确认（{w['title']}）")
    shot(ctx, c, "steward-telegram-confirm", "应用：确认账号的一步画出来了（steward-telegram-confirm.png）", "open settings:channels")
    press(ctx, "steward-channel telegram confirm", "POST", "/api/steward/channels/telegram/confirm")
    same("连上了", lambda w: (w["state"], w["title"], w["line"]), want=lambda p: p[0] == "connected")
    w = channel(ctx.api("GET", "/api/steward?lang=zh"), "telegram")
    c(w["title"].startswith("已连接 · ") and "只认你的账号小明（@ming）" in w["line"] and w["mark"] == {"tone": "gray", "label": "已连接"}, f"一行写着机器人和只认哪个账号（{w['title']}；{w['line']}）")
    secret = os.path.join(ctx.home, "data", "secrets", "steward", "telegram.json")
    c(SECRET in open(secret).read() and SECRET not in json.dumps(ctx.api("GET", "/api/steward?lang=zh")), "令牌只在密钥文件里，视图里没有")

    # Words on the phone, a stranger's too.
    bot.says("我是陌生人", STRANGER)
    bot.says("今天有什么要做的")
    wait(lambda: "收到" in bot.texts(), "回答发回 Telegram", 120)
    pick = lambda a: [(m["text"], m["viaLabel"], m["delivery"]) for m in a["messages"]]
    st = same_view(ctx, "应用的对话和服务端一致", pick, "open steward", "steward-tab", want=lambda p: len(p) == 2 and p[1][2] is not None)
    c(pick(st["steward"])[0] == ("今天有什么要做的", "Telegram", None) and pick(st["steward"])[1][2] == {"ok": True, "text": "已发回 Telegram"},
      "只有确认过的账号说的话进了对话，标着「Telegram」，回答下写「已发回 Telegram」")
    both(ctx, c, "steward-telegram-connected", "已连接的 Telegram 画出来了", "open settings:channels")

    # A draft goes with a press, a question is answered with one, each once and by the person alone.
    team = ctx.team("tgdesk")
    team.project_hub()
    acks = lambda: [b["text"] for m, b in bot.calls if m == "answerCallbackQuery"]
    bot.says("call dispatch " + json.dumps({"project": team.project["id"], "goal": "整理发布说明"}, ensure_ascii=False))
    n, _, keys = wait(lambda: (lambda m: m if m and m[2] else None)(bot.message("草稿 1")), "草稿带着按钮", 120)
    c(list(keys) == ["派出草稿 1", "不派草稿 1"], f"草稿下面有派和不派两个按钮（{list(keys)}）")
    bot.press(n, keys["派出草稿 1"], STRANGER)
    bot.press(n, keys["派出草稿 1"])
    wait(lambda: acks() == ["已派出"], "点了就派出", 60)
    _, text, left = wait(lambda: (lambda m: m if m and not m[2] else None)(bot.message("草稿 1")), "按钮换成结果", 60)
    c("草稿 1 已经派出了" in text and not left, "派出后按钮去掉，写着已经派出")

    def asked(goal, q):
        text, err = team.run(goal).lead().call("ask", {"question": q, "options": ["中文", "英文"]})
        c(not err, f"负责人提问：{q}")
        return wait(lambda: (lambda m: m if m and m[2] else None)(bot.message(q)), "提问带着按钮发到手机", 60)

    n, text, keys = asked("把登录页的报错改清楚", "报错写中文还是英文？")
    c("「tgdesk」项目" in text and list(keys) == ["A. 中文", "B. 英文"], f"提问写明是哪个项目的，选项是按钮（{text[:40]}…）")
    bot.press(n, keys["B. 英文"])
    bot.press(n, keys["A. 中文"])
    wait(lambda: len(acks()) == 3, "两次都有回应", 60)
    c(acks()[1] == "已选：英文" and "已经处理过" in acks()[2], f"点一次就回答，再点只说处理过了（{acks()[1:]}）")
    _, text, _ = wait(lambda: (lambda m: m if m and not m[2] else None)(bot.message("报错写中文还是英文？")), "按钮换成结果", 60)
    c(text.rstrip().endswith("英文"), f"提问下面写着选了什么（{text[-20:]}）")

    # Answered in the app first: the phone's buttons go too. What somebody else wrote and the person passed on answers nothing.
    asked("首页改成深色", "说明写中文还是英文？")
    code = next(k["code"] for k in ctx.api("GET", "/api/steward?lang=zh")["cards"] if "说明写中文还是英文？" in json.dumps(k, ensure_ascii=False))
    bot.says(f"{code} B\ncall send " + json.dumps({"to": code, "text": "B"}), forwarded=True)
    wait(lambda: any("转发来的话" in t for t in bot.texts()), "转发来的回答被挡下", 120)
    card = next((p for p in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if "说明写中文还是英文？" in json.dumps(p, ensure_ascii=False)), None)
    c(card is not None, "转发来的「选 B」不回答提问，它还等着")
    act = next(a for a in card["actions"] if a["label"] == "中文")
    ctx.api("POST", f"/api/runs/{card['run']}/actions", act["body"])
    _, text, _ = wait(lambda: (lambda m: m if m and not m[2] else None)(bot.message("说明写中文还是英文？")), "应用里回答后，手机上的按钮去掉", 60)
    c(text.rstrip().endswith("中文"), "在应用里回答的，手机上也写着选了什么")
    shot(ctx, c, "steward-telegram-chat", "应用：对话里 Telegram 来的话和发出的提问画出来了（steward-telegram-chat.png）", "open steward", "steward-tab")

    bot.revoked = True
    st = same("令牌失效", lambda w: (w["state"], w["title"], w["problem"]), want=lambda p: p[0] == "lapsed")
    w = channel(st["steward"], "telegram")
    c(w["title"].startswith("连接失效 · ") and w["problem"]["title"] == "Telegram 的连接失效了" and "@BotFather" in w["problem"]["fix"], "令牌被撤销后写着连接失效、到哪里拿新的")
    shot(ctx, c, "steward-telegram-lapsed", "应用：令牌失效的 Telegram 画出来了（steward-telegram-lapsed.png）", "open settings:channels")
    press(ctx, "steward-channel telegram disconnect", "DELETE", "/api/steward/channels/telegram")
    same("断开了", lambda w: w["state"], want=lambda p: p == "off")
    c(not os.path.exists(secret), "断开后回到没连，凭据文件删掉了")
    others = [b["text"] for _, b in bot.calls if b.get("chat_id", str(ME)) != str(ME)]
    c(len(told()) == 2 and others == [told()[1][1]], f"除了绑定时的那一句，从头到尾只给确认过的账号发过消息（{others}）")
    held = []
    for folder, _, files in os.walk(ctx.home):
        for name in files:
            path = os.path.join(folder, name)
            if os.path.isfile(path) and SECRET.encode() in open(path, "rb").read():
                held.append(os.path.relpath(path, ctx.home))
    with open(ctx.server.log, "rb") as f:
        logged = SECRET.encode() in f.read()
    c(not held and not logged, f"令牌没有留在数据和日志里（{held}）")
