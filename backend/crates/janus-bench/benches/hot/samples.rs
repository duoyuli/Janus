//! Made-up work of the shape and size real work has, the same in every run.

use janus_model::record::log::Event;
use janus_model::testkit::{Log, ev};
use serde_json::{Value, json};

/// A reply as agents write them: headings, lists, code, a table.
pub const REPLY: &str = "## 这一步做完了\n\n改了 `billing/export.py`，金额按两位小数输出，时区统一用 UTC。下面是**要点**：\n\n- 分页查询，每页 500 行，不会一次读进内存\n- 出错时返回 `413`，写明上限和建议的时间范围\n- 列名和顺序照旧，老的脚本不用改\n\n```python\ndef export(start, end):\n    for page in pages(start, end, size=500):\n        yield from rows(page)\n```\n\n| 文件 | 改动 | 说明 |\n| --- | --- | --- |\n| `billing/export.py` | +42 −10 | 流式输出 |\n| `tests/test_export.py` | +88 | 边界和转义 |\n\n接下来检查导出按钮在窄窗口里的位置，再把文档补上。";

/// `chars` characters of replies.
pub fn prose(chars: usize) -> String {
    REPLY.chars().chain("\n\n".chars()).cycle().take(chars).collect()
}

/// A chat with one agent of at least `events` events: turns of a message, some thinking, a dozen calls, an
/// edit, a reply, and what the turn used.
pub fn chat(events: usize) -> Vec<Event> {
    let mut log = Log::default();
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "mode": "chat", "goal": "导出", "workdir": "/w/app", "git": true })),
    );
    let output: String = (0..40).map(|n| format!("tests/test_export.py::test_{n} PASSED\n")).collect();
    let mut turn = 0;
    while log.events.len() < events {
        turn += 1;
        let id = format!("m{turn}");
        log.add(
            ev("user.message")
                .actor("user")
                .to("lead")
                .text("接着做")
                .data(json!({ "id": id, "text": format!("第 {turn} 步：接着做导出，把测试补上") })),
        );
        log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
        log.add(
            ev("member.thought")
                .actor("lead")
                .data(json!({ "text": "先看现有的实现，再决定分页放在哪一层。", "ms": 2100 })),
        );
        for n in 0..12 {
            let call = format!("c{turn}-{n}");
            let data: Value = match n % 4 {
                0 => {
                    json!({ "callId": call, "tool": "read", "input": format!("billing/part{n}.py"), "status": "completed" })
                }
                1 => {
                    json!({ "callId": call, "tool": "search", "input": "def export", "output": "billing/export.py:12", "status": "completed" })
                }
                2 => json!({ "callId": call, "tool": "edit", "input": "billing/export.py", "status": "completed",
                    "diffs": [{ "path": "/w/app/billing/export.py", "old": "a = 1\nb = 2\nc = 3\n", "new": "a = 1\nb = round(2, 2)\nc = 3\nd = 4\n" }] }),
                _ => {
                    json!({ "callId": call, "tool": "execute", "input": "pytest -q tests/test_export.py", "output": output, "status": "completed" })
                }
            };
            log.add(ev("tool.call").actor("lead").text("工具调用").data(data));
        }
        log.add(ev("member.message").actor("lead").text("这一步做完了").data(json!({ "text": REPLY })));
        log.add(ev("member.usage").actor("lead").data(json!({ "inputTokens": 1000 * turn, "outputTokens": 90 * turn, "totalTokens": 1090 * turn, "used": 40_000 + turn, "size": 200_000 })));
    }
    log.events
}

/// A file of `lines` lines, and the same with one line in twenty rewritten.
pub fn rewritten(lines: usize) -> (String, String) {
    let line = |n: usize| format!("    value_{n} = compute({n}, rounding='half-even')\n");
    let changed = |n: usize| {
        if n % 20 == 7 { format!("    value_{n} = compute({n}, currency=CURRENCY)  # 改过\n") } else { line(n) }
    };
    ((0..lines).map(line).collect(), (0..lines).map(changed).collect())
}

/// What `git diff` says of `lines` lines over files of five hundred.
pub fn diff(lines: usize) -> String {
    let mut out = String::new();
    for f in 0..lines.div_ceil(500) {
        out += &format!(
            "diff --git a/src/part{f}.py b/src/part{f}.py\nindex 1..2 100644\n--- a/src/part{f}.py\n+++ b/src/part{f}.py\n@@ -1,400 +1,400 @@\n"
        );
        for n in 0..300 {
            out += &format!("     value_{n} = {n}\n");
            if n % 3 == 0 {
                out += &format!("-    total_{n} = {n}\n+    total_{n} = compute({n}, currency=CURRENCY)\n");
            }
        }
    }
    out
}

/// `n` memories as the search ranks them.
pub fn memories(n: usize) -> Vec<(String, String)> {
    let about = [
        "导出分页",
        "billing rounding",
        "时区 UTC",
        "列名顺序",
        "窄窗口 layout",
        "发布流程",
        "迁移编号",
        "retry policy",
    ];
    (0..n)
        .map(|i| {
            (
                format!("{} {i}", about[i % about.len()]),
                format!(
                    "第 {i} 条：{}，接口按天分页，每页 500 行，出错时返回 413。see billing/export.py",
                    about[i * 3 % about.len()]
                ),
            )
        })
        .collect()
}
