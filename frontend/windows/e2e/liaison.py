"""The default digital employees that always stay."""

from app import drawn
from scenarios import scenario, served


def put(ctx, id_="liaison", **changes):
    """One of the digital employees changed, as its page saves it."""
    now = served(ctx, "employees")[id_]
    ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in now.items() if k != "seedUpdates"}, **changes})


@scenario("employees-fixed")
def employees_fixed(ctx, c):
    """「对话」组在最上面；老友、招聘顾问、接口人能改，页面和菜单里没有归档、删除，分组只写着，这一组没有重命名；硬要归档、删除被服务端拒绝，改了名也一样；自己放进这一组的人照样能归档、删除"""
    ctx.serve()
    ctx.hire()
    put(ctx, ctx.employee, group="对话", name="小周")
    put(ctx, name="小林")
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: s["employeeEdit"] and "历史版本" in s["clickable"], "接口人的设置", "appearance light", "size 1100x720", "open settings:employees", "click 小林", "shot employees-fixed")
    group = ctx.api("GET", "/api/setup?lang=zh")["employeeGroups"][0]
    c(group["title"] == "对话" and group["fixed"] and [t for t in st["texts"] if t in ("对话", "产品研发")][0] == "对话", "「对话」组排在最上面（employees-fixed.png）")
    c("归档" not in st["clickable"] and "分组" not in st["clickable"] and "试聊" in st["clickable"], "页面上没有归档，分组不是按钮")
    st = app.do("click 小林 的更多操作")
    c("导出为文件…" in st["clickable"] and not {"归档", "删除…"} & set(st["clickable"]), "它的菜单里没有归档和删除")
    st = app.do("key escape", "click 对话 的整组操作")
    c("整组改用 Agent" in st["clickable"] and "重命名…" not in st["clickable"], "这一组不能重命名，照样能整组改用别的 Agent")
    st = app.do("key escape", "click 小周")
    c({"归档", "分组"} <= set(st["clickable"]), "同一组里自己的人照样能归档、换分组")
    st = app.do("click 小林", "fill 职责 管账本", "key ctrl-s")
    app.until(lambda s: not s["employeeEdit"]["dirty"], "保存好了")
    c(served(ctx, "employees")["liaison"]["duty"] == "管账本", "改职责保存到服务端")
    for id_ in ("friend", "recruiter", "liaison"):
        for what, method, path in (("删除", "DELETE", f"/api/setup/employees/{id_}"), ("归档", "POST", f"/api/employees/{id_}/archive")):
            code, said = ctx.api_error(method, path)
            c(code == 400 and "是 Janus 自带的" in said and id_ in served(ctx, "employees"), f"{id_} 不能{what}，写明原因（{code}）")
    app.do("appearance dark", "shot employees-fixed-dark", "appearance light")
    c(drawn(app.picture("employees-fixed")) and drawn(app.picture("employees-fixed-dark")), "浅色和深色（employees-fixed.png、employees-fixed-dark.png）")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
