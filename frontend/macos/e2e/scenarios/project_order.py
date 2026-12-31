"""The order the person puts the projects in, in the sidebar and wherever else they are listed."""

from app import drawn
from scenarios import scenario

NAMES = {"ledger": "账本", "site": "官网", "notes": "笔记", "bot": "机器人"}


@scenario("project-order", own=True, budget=60)
def project_order(ctx, c):
    """项目的顺序：没排过时新建的在最上面；在侧栏按住名字拖到别处，展开的内容先收起、松手恢复，不会顺便打开项目，Esc 放弃，⌘Z 撤销；⌥↑↓ 和右键菜单一次移一位；拿着旧列表的请求也放对位置，都不在了就说明原因；顺序由服务存，选项目的地方也一样，重启后还在；默认开始的项目不变；按状态分组时拖不动"""
    with ctx.private("project-order") as ctx:
        t = ctx.team("project-order", members=("m1",))
        who = {"agent": t.agent()}
        first = t.project["id"]
        for id_, name in NAMES.items():
            ctx.api("POST", "/api/setup/projects", {"id": id_, "name": name, "path": ctx.path(id_), "who": who})

        def served():
            side = [p["id"] for p in ctx.api("GET", "/api/sidebar")["projects"]]
            setup = [p["id"] for p in ctx.api("GET", "/api/setup")["projects"]]
            return side if side == setup else (side, setup)

        def place(id_, **between):
            return ctx.api("POST", f"/api/projects/{id_}/place", between)["ids"]

        order = ["bot", "notes", "site", "ledger", first]
        c(served() == order, f"没排过时新建的在最上面（{served()}）")
        moved = place("ledger", after="bot", before="notes")
        c(moved == served() == ["bot", "ledger", "notes", "site", first], "放到两个之间")
        c(place("site", after="gone", before="ledger") == ["bot", "site", "ledger", "notes", first], "旧列表里排在前面的已经删掉，就放在后面那个之前")
        for between, code in (({"after": "gone", "before": "gone-too"}, 409), ({}, 400), ({"to": 1}, 400)):
            got, why = ctx.api_error("POST", "/api/projects/bot/place", between)
            c(got == code and served() == ["bot", "site", "ledger", "notes", first], f"{between} 被拒绝，顺序不变（{got}：{why[:60]}）")
        c(ctx.api_error("POST", "/api/projects/gone/place", {"after": "bot"})[0] == 404, "不存在的项目不能移")
        if not ctx.app:
            return

        app = ctx.app
        listed = lambda s: [p["id"] for p in s["sidebar"]["projects"]]  # noqa: E731

        def comes(wanted, what, *lines):
            # Once: waiting repeats its commands, and a second drag would move another one.
            app.do(*(lines or ("state",)))
            st = app.until(lambda s: listed(s) == wanted and [p["id"] for p in s["projects"]] == wanted and served() == wanted, what, "state",
                           show=lambda s: (listed(s), served(), s["sidebar"]["drag"], s["toast"]))
            c(True, "应用：" + what)
            return st

        def at(st, id_, down=0):
            where = st["sidebar"]["heads"][id_]
            return f"{where['x']},{where['y'] + down}"

        st = comes(["bot", "site", "ledger", "notes", first], "侧栏和选项目的列表都是服务的顺序", "reload", "open start")
        c(st["start"]["project"] == first, f"应用：排过序，默认还在第一个建的项目里开始（{st['start']['project']}）")
        st = app.do("open inbox", "state")
        for look in ("light", "dark"):
            held = app.do(f"appearance {look}", f"drag {at(st, 'notes')} {at(st, 'notes', -90)} held", f"shot project-order-{look}")
            c(held["sidebar"]["drag"]["id"] == "notes" and held["sidebar"]["drag"]["gap"] == 1 and drawn(app.picture(f"project-order-{look}")),
              f"应用：拖着「笔记」，线在「机器人」下面（{held['sidebar']['drag']}，project-order-{look}.png）")
            app.do("key escape", f"release {at(st, 'notes', -90)}")
        app.do("appearance system")
        st = comes(["bot", "site", "ledger", "notes", first], "Esc 放弃，松手也不动")
        c(st["screen"] == "inbox" and st["sidebar"]["drag"] is None, "应用：放弃之后没有打开项目")
        st = comes(["bot", "notes", "site", "ledger", first], "拖到第二个，松手换位置", f"drag {at(st, 'notes')} {at(st, 'notes', -90)}")
        c(st["screen"] == "inbox" and st["sidebar"]["undo"] == "移动项目", f"应用：拖动不会顺便打开项目，能撤销（{st['sidebar']['undo']}）")
        comes(["bot", "site", "ledger", "notes", first], "⌘Z 撤销", "key command-z")
        st = comes(["bot", "notes", "site", "ledger", first], "⇧⌘Z 重做", "key command-shift-z")
        # Pressed and let go in place it opens the project, and has the keyboard.
        st = app.until(lambda s: s["screen"] == "project:site", "单击照旧打开项目", f"click-at {at(st, 'site')}")
        comes(["bot", "site", "notes", "ledger", first], "点过的项目上按 ⌥↑，上移一位", "key option-up")
        st = comes(["bot", "notes", "site", "ledger", first], "焦点还在它上面，⌥↓ 移回来", "key option-down")
        listed_menu = app.do(f"right-click {at(st, 'site')}")["rightClicked"]
        c({"上移", "下移"} <= set(listed_menu), f"应用：右键菜单里有上移和下移（{listed_menu}）")
        st = comes(["bot", "notes", "ledger", "site", first], "右键菜单的「下移」", f"right-click {at(st, 'site')} 下移")

        # The list changes while one is dragged.
        app.do(f"drag {at(st, 'site')} {at(st, 'site', -60)} held")
        ctx.api("POST", "/api/setup/projects", {"id": "fresh", "name": "新的", "path": ctx.path("fresh"), "who": who})
        st = app.until(lambda s: "fresh" in listed(s), "拖着的时候新项目进来")
        c(st["sidebar"]["drag"]["id"] == "site", "应用：列表变了，还拖着同一个")
        app.do("key escape", f"release {at(st, 'site')}")
        st = comes(["fresh", "bot", "notes", "ledger", "site", first], "新的在最上面，排好的不动")
        app.do("sidebar group state")
        c(app.do(f"drag {at(st, 'bot')} {at(st, 'bot', 120)}")["sidebar"]["drag"] is None and served() == ["fresh", "bot", "notes", "ledger", "site", first], "应用：按状态分组时拖不动")
        app.do("sidebar group project")

        ctx.server.stop()
        ctx.server.start()
        comes(["fresh", "bot", "notes", "ledger", "site", first], "服务重启后还是这个顺序", "reload")

        # Pressed faster than the lists are read again. Each is a step of its own to take back.
        app.do(f"click-at {at(st, 'bot')}")
        for _ in range(3):
            app.do("key option-down")
        comes(["fresh", "notes", "ledger", "site", "bot", first], "连按三次 ⌥↓，一次不少", "state")
        for _ in range(3):
            app.do("key command-z")
        st = comes(["fresh", "bot", "notes", "ledger", "site", first], "连着撤销三次，回到原处", "state")

        # With no server there is nothing to move it for: said so, and it is back where it was.
        ctx.server.stop()
        st = app.do(f"drag {at(st, 'site')} {at(st, 'site', -90)}")
        st = app.until(lambda s: s["problems"] and listed(s) == ["fresh", "bot", "notes", "ledger", "site", first], "服务停了：说明没有移动，回到原处", "state",
                       show=lambda s: (listed(s), s["problems"], s["sidebar"]["drag"]))
        c(st["problems"][-1]["context"] == "移动项目失败", f"应用：服务停了，拖动说明原因并回到原处（{st['problems'][-1]}）")
        ctx.server.start()
        comes(["fresh", "bot", "notes", "ledger", "site", first], "服务回来，顺序没变", "reload")

        # More than fit, some with names that are too long for the sidebar.
        many = [f"more-{n}" for n in range(16)]
        for n, id_ in enumerate(many):
            ctx.api("POST", "/api/setup/projects", {"id": id_, "name": ("👩‍👩‍👧 一个很长很长、侧栏里放不下的项目名字 with English " if n % 2 else "项目 ") + str(n), "path": ctx.path(id_), "who": who})
        order = [*reversed(many), "fresh", "bot", "notes", "ledger", "site", first]
        st = comes(order, "项目多得放不下", "reload", "open inbox")
        x, y = (st["sidebar"]["heads"]["more-15"][k] for k in "xy")
        app.do(f"drag {x},{y} {x},-200 held")
        app.until(lambda s: s["sidebar"]["drag"]["gap"] == len(order) - 1, "拖到下边缘，列表自己滚到底", "state", show=lambda s: s["sidebar"]["drag"])
        app.do("shot project-order-long")
        c(drawn(app.picture("project-order-long")), "应用：拖到列表外面的截图（project-order-long.png）")
        comes([*order[1:], "more-15"], "松手放到最后一个", f"release {x},-200")
