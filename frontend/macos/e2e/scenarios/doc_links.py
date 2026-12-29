"""Links in an Agent's reply to Markdown files whose names have spaces, as Agents write them."""

import os
from urllib.parse import quote

from app import drawn
from lib import wait
from scenarios import scenario

# What the reply says, and the file it leads to.
LINKS = {"[周报](本周 周报.md)": "本周 周报.md", "[步骤](<使用 步骤.md>)": "使用 步骤.md", "[计划](next%20plan.md)": "next plan.md",
         "[终稿](报告 (终稿).md:3)": "报告 (终稿).md"}


@scenario("doc-links")
def doc_links(ctx, c):
    """回复里链接到名字带空格的 Markdown 文件（直接写、尖括号、%20、带括号和行号）：应用经服务端读得到；没提到的、不是 Markdown 的仍然读不到，名字的后半截也不算提到"""
    t = ctx.team("doclinks", members=("m1",))
    chat = ctx.open_chat(t.member("m1"))
    folder = chat.workdir()
    for name in (*LINKS.values(), "没有 提到.md", "周报.md", "名 单.txt"):
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(f"# {name}\n\n正文。\n")
    said = "看" + "、".join(LINKS) + "和[名单](<名 单.txt>)"
    chat.act("message", member="lead", text=said)
    wait(lambda: ctx.replied(chat.id, said), "Agent 回复", 60)

    def at(name):
        return f"{ctx.at(chat.id)}/doc?path={quote(os.path.join(folder, name))}"

    for link, name in LINKS.items():
        text = ctx.api("GET", at(name), raw=True)[1].decode()
        c(text.startswith(f"# {name}\n"), f"{link} 读得到 {name}")
    for name in ("没有 提到.md", "周报.md", "名 单.txt"):
        code, _ = ctx.api_error("GET", at(name))
        c(code == 403, f"{name} 不是回复链到的 Markdown，读不到（{code}）")
    if not ctx.app:
        return
    first = os.path.join(folder, "本周 周报.md")
    ctx.ui(c, chat.id, lambda r, s: "周报" in str(r["conversations"]), "应用：对话里有带链接的回复", pages=("member:lead",))
    ctx.app.do(f"open solo:{chat.id}", "shot doc-links", f"doc {first}", "window 本周 周报.md", "shot doc-links-window", "window ", f"doc close:{first}")
    c(drawn(ctx.app.picture("doc-links")) and drawn(ctx.app.picture("doc-links-window")),
      "应用：回复里的四个链接都画成链接（doc-links.png），窗口里是周报的正文（doc-links-window.png）")
