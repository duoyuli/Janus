import Foundation
import JanusBase

/// Made-up work of the shape and size real work has, the same in every run.
enum Sample {
    /// A reply as agents write them: headings, lists, code, a table.
    static func reply(_ n: Int) -> String {
        """
        ## 第 \(n) 步做完了

        改了 `billing/export\(n).py`，金额按两位小数输出，时区统一用 UTC。下面是**要点**：

        - 分页查询，每页 500 行，不会一次读进内存
        - 出错时返回 `413`，写明上限和建议的时间范围
        - 列名和顺序照旧，老的脚本不用改

        ```python
        def export_\(n)(start, end):
            for page in pages(start, end, size=500):
                yield from rows(page)
        ```

        | 文件 | 改动 | 说明 |
        | --- | --- | --- |
        | `billing/export\(n).py` | +42 −10 | 流式输出 |
        | `tests/test_export.py` | +88 | 边界和转义 |

        接下来检查导出按钮在窄窗口里的位置，再把文档补上。
        """
    }

    static func replies(_ count: Int, from: Int = 0) -> String { (from..<from + count).map(reply).joined(separator: "\n\n") }

    /// The view the server serves of a chat of `turns`, each what the person said, the agent's line and its reply; `seq` is its newest event's.
    static func view(turns: Int, seq: Int = 0) -> JSON {
        var events: [JSON] = [], rows: [JSON] = [], seqs: [JSON] = [], saidAt: [String: JSON] = [:]
        for n in 1...turns {
            let asked = n * 10, said = asked + 1, at = Double(1_000_000 + n * 60_000)
            events.append(["seq": JSON(asked), "ts": .number(at), "type": "user.message", "actor": "user", "text": "", "data": ["id": .string("m\(n)"), "text": .string("第 \(n) 步：接着做导出，把测试补上")]])
            events.append(["seq": JSON(said), "ts": .number(at + 50_000), "type": "member.message", "actor": "lead", "text": "", "data": ["text": .string(reply(n))]])
            seqs += [JSON(asked), JSON(said)]
            rows.append(["kind": "item", "seq": JSON(asked), "gap": "round"])
            rows.append(["kind": "head", "id": JSON(-said * 10), "turn": JSON(n), "member": "lead", "running": false, "open": false, "start": .number(at), "end": .number(at + 50_000), "stats": "", "summary": "工作了 50 秒 · 运行 3 条命令 · 改 1 个文件", "gap": "round"])
            rows.append(["kind": "text", "id": JSON(-said), "events": [JSON(said)], "reply": true, "turn": JSON(n), "gap": "block"])
            saidAt[String(-said)] = "今天 18:03"
        }
        return ["run": ["status": "running", "goal": "导出", "workdir": "/w/app", "start": 1_000_000, "now": .number(Double(1_000_000 + turns * 60_000))],
                "seq": JSON(seq), "live": true,
                "page": ["inspector": ["diffs": [["name": "改动", "path": "/w/a.diff", "kind": "run_changes"]]]],
                "events": .array(events), "sessions": ["member:lead": ["events": .array(seqs), "composer": "managed", "open": true, "rows": .array(rows), "saidAt": .object(saidAt)]]]
    }

    /// What the sidebar lists: `projects` projects with four records each, one of which waits and one is at work in every tenth.
    static func sidebar(projects: Int) -> JSON {
        let hues = ["violet", "green", "orange", "blue"]
        let groups: [JSON] = (0..<projects).map { p in
            let records: [JSON] = (0..<4).map { n in
                let waits = p % 10 == 0 && n == 0, works = p % 10 == 0 && n == 1
                return ["id": .string("r\(p)-\(n)"), "owner": "solo", "title": .string("第 \(p * 4 + n) 个对话，把导出的列名改成中文"),
                        "people": [["id": .string("e\(n)"), "name": "求伯君", "hue": .string(hues[n])]], "label": ["text": "摸鱼中", "tone": "gray"],
                        "waiting": waits ? 1 : 0, "time": .string(waits ? "等你回答" : "\(n + 1) 小时前"), "atWork": .bool(works), "project": .string("p\(p)"), "projectName": .string("项目 \(p)"),
                        "origin": "user", "delete": ["ok": true], "createdAt": 1_000_000, "workdir": "/w/app", "inCopy": n == 2 ? ["files": 3, "hint": "3 个文件还在副本里"] : .null]
            }
            return ["id": .string("p\(p)"), "name": .string("项目 \(p) 的名字"), "waiting": p % 10 == 0 ? 1 : 0, "working": 0, "records": .array(records), "more": 3]
        }
        return ["projects": .array(groups), "loose": [], "looseMore": 0, "cloning": [], "kept": [], "byState": []]
    }

    /// A diff of one file with `lines` lines, as the server parsed it.
    static func diff(lines: Int) -> JSON {
        let rows: [JSON] = (1...lines).map { n in
            let kind = n % 5 == 3 ? "added" : n % 5 == 2 ? "removed" : "context"
            return ["id": JSON(n), "kind": .string(kind), "text": .string("    let value\(n) = compute(from: \"row \(n)\", at: \(n % 7)) // 第 \(n) 行"),
                    "old": kind == "added" ? .null : JSON(n), "new": kind == "removed" ? .null : JSON(n)]
        }
        let file: JSON = ["id": 0, "path": "Sources/Billing/Export.swift", "added": JSON(lines / 5), "removed": JSON(lines / 5), "lines": JSON(lines), "cut": 0,
                          "hunks": [["id": 0, "header": .string("@@ -1,\(lines) +1,\(lines) @@"), "lines": .array(rows)]]]
        return ["files": [file], "total": 1, "matched": 1]
    }
}
