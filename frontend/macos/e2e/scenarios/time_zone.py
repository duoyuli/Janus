"""Janus's time zone: chosen in Settings › General, it is what Loops wake by and what the app
writes its dates in; empty follows the system."""

from datetime import datetime
from zoneinfo import ZoneInfo

from app import drawn
from scenarios import scenario


@scenario("time-zone", own=True)
def time_zone(ctx, c):
    """时区：默认跟随系统；在设置 › 通用里选一个时区，服务端存下，应用自己写的日期也换到这个时区；值班按这个时区的钟点到点，换时区后下次开工跟着换；用量账单按这个时区分天；不认识的时区被拒绝；选回「跟随系统」"""
    with ctx.private("time-zone") as ctx:
        app = ctx.app
        same = lambda what: app.until(lambda s: s.get("timeZone") is not None and s["timeZone"] == ctx.api("GET", "/api/time-zone?lang=zh"), what, "open settings:general")
        st = same("应用读到的时区和服务端一致")
        tz = st["timeZone"]
        c(tz["zone"] == "" and tz["system"].startswith("跟随系统（") and any(z["id"] == "Asia/Tokyo" for z in tz["zones"]),
          f"默认跟随系统（{tz['using']}），可选的时区由服务端列出（{len(tz['zones'])} 个）")

        t = ctx.team("time-zone", members=("m1",))
        made = ctx.api("POST", f"/api/workspaces/{t.ws['id']}/loops", {"prompt": "早报", "schedule": {"cron": "0 9 * * *"}, "wakeNow": False})
        loop_id = made["id"]

        def wakes_at(zone):
            loops = ctx.api("GET", f"/api/loops?workspace={t.ws['id']}")["loops"]
            at = next(l for l in loops if l["id"] == loop_id)["status"]["nextWakeAt"]
            return datetime.fromtimestamp(at / 1000, ZoneInfo(zone)).strftime("%H:%M")

        for zone in ("America/New_York", "Asia/Tokyo"):
            app.do("open settings:general", f"time-zone {zone}")
            st = app.until(lambda s: (s.get("timeZone") or {}).get("zone") == zone and s.get("appZone") == zone,
                           f"应用里选了 {zone}", "open settings:general")
            c(ctx.api("GET", "/api/time-zone")["using"] == zone, f"设置 › 通用选了 {zone}，服务端存下，应用自己的日期也用它")
            c(wakes_at(zone) == "09:00", f"每天 9 点的值班按 {zone} 的 9 点开工")
            shown = next(l for l in ctx.api("GET", f"/api/loops?workspace={t.ws['id']}&lang=zh")["loops"] if l["id"] == loop_id)
            c(shown["wakes"].endswith("09:00 开工") and shown["phaseLine"] == f"摸鱼中 · {shown['wakes']}",
              f"服务端按 {zone} 写出开工的时刻：{shown['wakes']}")
            labelled = lambda s: any(l["id"] == loop_id and l["label"] == shown["phaseLine"] for l in s.get("loops", []))
            c(labelled(app.until(labelled, "应用读到值班的开工时刻", "open settings:general")),
              f"应用照服务端写的显示开工时刻（{shown['phaseLine']}），不按这台 Mac 的时区换算")
            bill = ctx.api("GET", "/api/usage/receipt?period=lastMonth")["bill"]
            ends = [datetime.fromtimestamp(bill[k] / 1000, ZoneInfo(zone)).strftime("%d %H:%M") for k in ("from", "to")]
            c(ends == ["01 00:00", "01 00:00"], f"上个月的用量账单从 {zone} 的月初午夜到这个月初的午夜（{ends}）")
        app.do("open settings:general", "shot time-zone")
        c(drawn(app.picture("time-zone")), "应用：设置 › 通用里的时区一行画出来了（time-zone.png）")

        # The panel finds a zone by part of its name or its offset.
        app.do("open settings:general", "time-zone-search shang")
        st = app.until(lambda s: s.get("timeZoneMatches") is not None, "时区面板打开了", "open settings:general")
        c(st["timeZoneMatches"] == ["Asia/Shanghai"], f"在时区面板里输入「shang」，只剩上海：{st['timeZoneMatches']}")
        app.do("open settings:general", "shot time-zone-search")
        c(drawn(app.picture("time-zone-search")), "应用：时区面板画出来了，有搜索框和找到的时区（time-zone-search.png）")
        app.do("open settings:general", "time-zone-search new york")
        st = app.until(lambda s: s.get("timeZoneMatches") == ["America/New_York"], "按名字找到纽约", "open settings:general")
        app.do("open settings:general", "time-zone-search +05:30")
        st = app.until(lambda s: "Asia/Kolkata" in (s.get("timeZoneMatches") or []), "按偏移找到印度", "open settings:general")
        c(all("+05:30" in z["label"] for z in ctx.api("GET", "/api/time-zone")["zones"] if z["id"] in st["timeZoneMatches"]),
          f"空格当下划线（new york 找到纽约），也能按偏移找（+05:30：{st['timeZoneMatches']}）")
        app.do("open settings:general", "time-zone-search")

        code, _ = ctx.api_error("PUT", "/api/time-zone", {"zone": "Mars/Olympus"})
        c(code == 400 and ctx.api("GET", "/api/time-zone")["zone"] == "Asia/Tokyo", "不认识的时区被拒绝，原来的不变")
        app.do("open settings:general", "time-zone")
        st = app.until(lambda s: (s.get("timeZone") or {}).get("zone") == "", "应用里选回跟随系统", "open settings:general")
        c(st["timeZone"]["using"] == ctx.api("GET", "/api/time-zone")["using"], f"选回跟随系统，用的是系统的时区（{st['timeZone']['using']}）")
