"""Settings › 通用: the version and how it updates in one row, the preferences, the keys, and help."""

from app import drawn
from scenarios import scenario


@scenario("general", app=True, own=True)
def general(ctx, c):
    """设置 › 通用：上次停在「关于」的，更新后打开的是通用，侧栏没有「关于」；最上面一行写着更新方式，点开能看到两个渠道，不能自己更新的改不了；「全部快捷键」点开才列出，再点收起；写了没发的反馈离开再回来还在；中文、英文、浅色、深色、窄窗口都画得出来"""
    with ctx.private("general", settings={"janus.settingsTab": "about"}) as ctx:
        app = ctx.app
        st = app.do("size 1200x900", "appearance dark")
        c(st["settingsTab"] == "general", f"上次停在「关于」的，落到通用（{st['settingsTab']}）")

        def shot(name, *lines):
            app.do(*lines, f"shot {name}")
            c(drawn(app.picture(name)), f"画出来了（{name}.png）")

        st = app.until(lambda s: "全部快捷键" in s["clickable"], "打开通用", "open settings:general")
        c({"重看新手引导", "开始使用清单", "反馈问题"} <= set(st["clickable"]) and not st["feedback"]["open"], "帮助的三行都在，反馈收着")
        c("自动更新 · 稳定版" in st["clickable"] and "测试版（RC）" not in st["clickable"], "最上面写着现在的更新方式，渠道收在里面")
        shot("general")

        # The panel: there to read, and nothing in it changes a Janus that does not update itself.
        app.do("click 自动更新 · 稳定版")  # Once: `until` would press it again and close the panel.
        st = app.until(lambda s: {"稳定版", "测试版（RC）"} <= set(s["clickable"]), "点开更新方式，两个渠道都在")
        c(st["update"]["enabled"] is False and st["updateChannel"] == "stable", "测试中的应用不更新自己")
        shot("general-way")
        app.do("click 自动更新 · 稳定版")
        app.until(lambda s: "测试版（RC）" not in s["clickable"], "再点收起")
        app.until(lambda s: "手动更新 · 稳定版" in s["clickable"], "关掉自动更新，写成手动更新", "auto-update off")
        app.until(lambda s: "自动更新 · 稳定版" in s["clickable"], "再打开，写回自动更新", "auto-update on")

        shot("general-shortcuts", "size 1200x1000", "click 全部快捷键")
        shot("general-shortcuts-end", "scroll-end")
        shot("general-shortcuts-light", "appearance light")
        app.do("guide-language en")
        app.until(lambda s: "Automatic Updates · Stable" in s["clickable"] and "All Shortcuts" in s["clickable"], "换成英文")
        shot("general-shortcuts-en")
        shot("general-narrow-en", "size 980x640", "open inbox", "open settings:updates")
        shot("general-narrow-way-en", "click Automatic Updates · Stable")
        app.do("click Automatic Updates · Stable")
        app.until(lambda s: "Stable" not in s["clickable"], "英文的面板收起")
        app.do("guide-language zh-Hans", "appearance dark")
        shot("general-narrow", "open inbox", "open settings:updates")

        # From the Help menu: unfolded, in view and typed in. What was written and not sent stays.
        st = app.do("open inbox", "feedback", "shot general-feedback")
        c(st["settingsTab"] == "general" and st["feedback"]["open"] and drawn(app.picture("general-feedback")), "从帮助菜单进来，反馈框展开了")
        st = app.until(lambda s: s["feedback"]["text"] == "abc", "不用再点，直接打字", "letters abc")
        st = app.do("open settings:permissions", "open settings:general")
        c(st["feedback"]["open"] and st["feedback"]["text"] == "abc", "写了没发的，离开再回来还在，也还展开着")
