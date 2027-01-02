"""The three chat apps connected at once, each to its stand-in, as the person does it. Both apps' scenarios use it."""

from lib import wait
from stand_in_feishu import made
from stand_in_telegram import TOKEN

AT = "/api/steward/channels"


def connect_all(api, bot, ilink, feishu):
    """Telegram, WeChat and Feishu, by `api` (`ctx.api`) alone. Telegram first and WeChat after it, so that the order they are listed in is not theirs."""
    def row(kind):
        return next(r for r in api("GET", "/api/steward?lang=zh")["channels"]["rows"] if r["id"] == kind)

    def connected(kind):
        wait(lambda: row(kind)["state"] == "connected", f"{kind} 连上", 60)

    connect_telegram(api, bot)
    connected("telegram")
    ilink.then(statuses=[{"status": "scaned"}, {"status": "confirmed", "bot_token": "bt-e2e-secret", "ilink_bot_id": "bot-e2e", "baseurl": ilink.url, "ilink_user_id": "me"}])
    api("POST", f"{AT}/wechat/connect", {})
    feishu.registers.append(made())
    api("POST", f"{AT}/feishu/connect", {})
    connected("wechat")
    connected("feishu")
    wait(lambda: feishu.conn, "飞书的长连接", 20)


def connect_telegram(api, bot):
    row = lambda: next(r for r in api("GET", "/api/steward?lang=zh")["channels"]["rows"] if r["id"] == "telegram")  # noqa: E731
    api("POST", f"{AT}/telegram/connect", {"given": {"token": TOKEN}})
    qr = wait(lambda: (row()["binding"] or {}).get("qr"), "Telegram 的二维码", 60)
    bot.says("/start " + qr.split("start=")[1])
    wait(lambda: (row()["binding"] or {}).get("who"), "Telegram 等确认", 60)
    api("POST", f"{AT}/telegram/confirm")
