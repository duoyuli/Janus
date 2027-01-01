"""The code and the diagrams in a reply."""

from app import drawn
from lib import wait
from scenarios import scenario

FLOW = "graph LR\n  A[收到消息] --> B{要改代码？}\n  B -->|要| C[开副本]\n  B -->|不要| D[直接回答]"
BROKEN = "graph TD\n  A[没写完 -->"
SAID = f"""代码和图

```swift
// 读一行，第一行写得很长：它从语言名和按钮的下面过去，往右滑才看得到结尾，不和右上角的字叠在一起，窄窗口里也一样，写到这里应该已经比一行宽了
func read(_ line: String) -> Int {{ return line.count + 1 }}
```

```mermaid
{BROKEN}
```

```mermaid
{FLOW}
```"""


@scenario("reply-code", app=True)
def reply_code(ctx, c):
    """回复里的代码块按语言上色，语言名和按钮单独占一行；Mermaid 画成图：图可以切到源码再切回来，点开看大图，深浅色各用自己的颜色；语法不对的 Mermaid 显示源码"""
    t = ctx.team("reply-code", members=("m1",))
    chat = ctx.chat(t.member("m1"), SAID)
    want = ["para", "code:swift", "diagram", "diagram"]
    st = ctx.app.until(lambda s: s["run"]["lastReply"] == want and "Mermaid 图" in s["clickable"], "应用画出回复里的图", f"open {ctx.owner(chat)}:{chat}")
    c("显示源码" in st["clickable"] and "显示图" not in st["clickable"], f"应用：画得出的显示成图，语法不对的显示源码，没有可切换的图（{st['clickable']}）")
    for look in ("dark", "light"):
        ctx.app.do(f"appearance {look}", f"shot reply-code-{look}")
        c(drawn(ctx.app.picture(f"reply-code-{look}")), f"应用：{look} 下代码有颜色，图和源码都在（reply-code-{look}.png）")

    ctx.app.until(lambda s: "显示图" in s["clickable"] and "Mermaid 图" not in s["clickable"], "应用切到图的源码", "click 显示源码", "shot reply-code-source")
    c(drawn(ctx.app.picture("reply-code-source")), "应用：切到源码后看得到写的是什么（reply-code-source.png）")
    ctx.app.until(lambda s: "Mermaid 图" in s["clickable"], "应用切回图", "click 显示图")
    st = ctx.app.until(lambda s: (s["largeImageOf"] or {}).get("diagram") == FLOW and s["largeImage"], "应用打开大图", "click Mermaid 图")
    ctx.app.do("window ", "shot reply-code-large", "large-image close", "appearance system")
    wait(lambda: ctx.app.do()["largeImageOf"] is None, "大图关上", 10)
    c(True, f"应用：点图看大图，能放大到 {st['largeImage']['most']:.1f} 倍，再关上")
