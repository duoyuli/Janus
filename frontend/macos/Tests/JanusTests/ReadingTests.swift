import AppKit
@testable import JanusBase
@testable import JanusDesign
import SwiftUI
import Testing

// How long text is set (`Reading`): lines, gaps, the longest line, and a reply being written set as the one on record.

private let reply = """
导出接口写好了，走的是流式返回，10,000 行以内的范围都能一次导完，下面先说结论再说怎么验证。

# 结论

新接口是 `GET /invoices/export`，超过上限时返回 **422**，说明里写着实际行数。

- 新增 `ledger/export.py`
- 路由放在 `ledger/api.py`

  上限写成常量，以后想调只改一处
  - 日期参数沿用列表接口的

- 文档补了一节

## 验证
### 步骤

1. 造了 12,000 张发票

2. 跑完整的测试
   ```sh
   just test

   echo 完成
   ```

3. 用 Excel 打开

**剩下的**：先数行数再开始写。

- [x] 接口

```python
rows = 1

- not a list
```

| 做法 | 用时 |
|---|---:|
| 流式 | 1.3 秒 |

> 有一个代价。

> 另一段。

---

Setext
---

  ~~~
  缩进的代码

不缩进的一行
  ~~~

最后一段，等你定。
"""

/// The height `view` takes at `width`.
@MainActor private func height(_ view: some View, _ width: CGFloat = 720) -> CGFloat {
    Typeface.register()
    return NSHostingController(rootView: view.environment(\.font, .text)).sizeThatFits(in: CGSize(width: width, height: 100_000)).height
}

/// Whatever has been written of a reply, its finished part and the rest parse to what the whole
/// does: a list whose items stand apart stays one list, and its numbers and indents stay.
@Test func aReplyBeingWrittenParsesAsTheWhole() {
    var cuts: Set<String> = []
    for end in reply.indices {
        let text = String(reply[..<end])
        let (done, writing) = MDDoc.finished(text)
        cuts.insert(done)
        #expect(MD.blocks(done, part: true) + MD.blocks(writing, part: !done.isEmpty) == MD.blocks(text), "after \(text.suffix(30))")
    }
    // Most of its blocks are finished one at a time, or it would be parsed whole ten times a second.
    #expect(cuts.count > 12, "\(cuts.count) cuts")
}

/// A line that holds a whole list is split into one only when it is the whole message.
@Test func aListOnOneLineIsReadAsInTheWholeMessage() {
    let line = "几件事： - 甲 - 乙", text = line + "\n\n后面"
    let (done, writing) = MDDoc.finished(text)
    #expect(done == line && MD.blocks(done, part: true) + MD.blocks(writing, part: true) == MD.blocks(text))
    #expect(MD.blocks(line).count == 2)
}

/// Being written and on record, the same words are as high, so nothing jumps when they settle.
@Test @MainActor func aReplyBeingWrittenIsSetAsTheOneOnRecord() {
    let lines = reply.components(separatedBy: "\n")
    for n in 1...lines.count {
        let text = lines[..<n].joined(separator: "\n")
        let (live, whole) = (height(StreamingMarkdown(text: text)), height(MarkdownText(text: text)))
        #expect(abs(live - whole) < 0.6, "line \(n): \(live) being written, \(whole) on record")
    }
}

/// 22 points from line to line, for the agent's words and for the person's.
@Test @MainActor func linesStandApart() {
    let words = String(repeating: "中文的行距要比英文宽一些才好读", count: 12)
    let one = height(MarkdownText(text: "中文")), many = height(MarkdownText(text: words), 400)
    let pitch = Reading.lineSpacing + one
    #expect(pitch > 21 && pitch < 23.5, "\(pitch)")
    let lines = (many - one) / pitch
    #expect(lines > 4 && abs(lines - lines.rounded()) < 0.05, "\(many) high, \(pitch) a line")
}

/// A heading is close to what it heads and away from what it follows; the first has nothing over it.
@Test @MainActor func aHeadingStandsWithWhatFollows() {
    let p = height(MarkdownText(text: "段落"))
    #expect(abs(height(MarkdownText(text: "段落\n\n段落")) - 2 * p - 10) < 0.6)
    let h = height(MarkdownText(text: "## 标题"))
    #expect(h < 24, "nothing over the first heading: \(h)")
    #expect(abs(height(MarkdownText(text: "## 标题\n\n段落")) - h - p - 6) < 0.6)
    #expect(abs(height(MarkdownText(text: "段落\n\n## 标题")) - h - p - 20) < 0.6)
    // The items of a list are closer than paragraphs.
    #expect(abs(height(MarkdownText(text: "- 甲\n- 乙")) - 2 * p - 6) < 0.6)
}

/// Text stops at the reading measure however wide its page is, inside a list and a quote too; a
/// table takes the width there is.
@Test(arguments: [MDStyle.prose, .document, .page]) @MainActor func textStopsAtTheMeasure(style: MDStyle) {
    let words = String(repeating: "一行太长眼睛回不到下一行的开头", count: 20)
    func size(_ text: String, _ width: CGFloat) -> CGFloat { height(MDBlocks(nodes: MD.blocks(text), base: nil, style: style), width) }
    for text in [words, "- " + words, "> " + words, "1. a\n   - " + words, "# " + words] {
        #expect(size(text, 640) == size(text, 1200), "\(text.prefix(8)) goes past the measure")
        #expect(size(text, 400) > size(text, 640))
    }
    let table = "| 甲 | 乙 |\n|---|---|\n| \(words) | \(words) |"
    #expect(size(table, 1200) < size(table, 640))
}
