"""反馈 from the app becomes a GitHub new-issue page (docs/architecture/20261031-frontend.md#feedback)."""

from urllib.parse import parse_qs, urlsplit

from app import drawn
from scenarios import scenario


@scenario("feedback")
def feedback(ctx, c):
    """一键反馈：反馈在设置 › 关于里，写下的话发出后变成 GitHub 新建 issue 页的链接，第一行是标题，正文带上版本和系统信息，写的话清空并提示去浏览器提交"""
    if not ctx.app:
        c(True, "没有应用，跳过")
        return
    st = ctx.app.do("open inbox", "feedback", "shot feedback")
    c(st["feedback"]["open"] and st["settings"] and st["settingsTab"] == "about" and st["sheets"] == 0 and drawn(ctx.app.picture("feedback")),
      f"应用：设置 › 关于的反馈一节打开了，不是弹出的表单，截在 feedback.png（{st['feedback']}）")

    text = "任务页的 diff 打不开 + 点了没反应 & 重启也一样"
    st = ctx.app.do(f"feedback-send {text}")
    link = st["feedback"]["link"] or ""
    url = urlsplit(link)
    q = {k: v[0] for k, v in parse_qs(url.query).items()}
    c(url.scheme == "https" and url.netloc == "github.com" and url.path.endswith("/issues/new"),
      f"应用：链接是 GitHub 仓库的新建 issue 页（{url.scheme}://{url.netloc}{url.path}）")
    c(q.get("title") == text, f"应用：标题是写下的第一行，+ 和 & 原样保留（{q.get('title')}）")
    lines = q.get("body", "").split("\n")
    c(lines[0] == text and lines[-2] == "---" and lines[-1].startswith("Janus ") and " · macOS " in lines[-1],
      f"应用：正文是写下的话，分隔线下附上版本和系统信息（{lines[-1] if lines else ''}）")
    c(st["feedback"]["text"] == "" and st["toast"], f"应用：写的话清空了，提示去浏览器提交（{st['toast']}）")
