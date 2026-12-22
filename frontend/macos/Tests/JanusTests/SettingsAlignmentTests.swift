import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import SwiftUI
import Testing

// Titles and what is under them start on one line on every page of the settings
// (docs/architecture/20261217-macos_settings.md#settings_layout). Checked on what is drawn: a page's
// words, buttons, fields and hairlines, by where the first mark of each stands.

/// A window's content wide enough for the widest page, and tall enough for the longest.
private let canvas = CGSize(width: 1500, height: 2400)
/// The settings' sidebar, and the room at the page's right.
private let side: CGFloat = 268, gap: CGFloat = 8

/// Where the marks of a page stand, a line of them after another, in points from the page's line.
private struct Marks {
    /// The first mark of each line that has one in its first `reach` points.
    var starts: [CGFloat] = []
    /// The last mark of all.
    var end: CGFloat = 0
}

/// How far from the line a mark still belongs to the row's words, and is not its control.
private let reach: CGFloat = 220

/// What `view` draws under its bar, against a page `width` points wide in the middle of its pane.
@MainActor private func marks(_ view: some View, width: CGFloat) throws -> Marks {
    let host = NSHostingView(rootView: view.janusLook().frame(width: canvas.width, height: canvas.height))
    let window = NSWindow(contentRect: CGRect(origin: .zero, size: canvas), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: .aqua)
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
    host.cacheDisplay(in: host.bounds, to: rep)
    let scale = CGFloat(rep.pixelsWide) / canvas.width, data = try #require(rep.bitmapData), size = rep.bitsPerPixel / 8
    let line = side + (canvas.width - side - gap - width) / 2
    // Below the bar and the pane's top edge; the ground is the pane's, left of the line. A field's
    // own ground is only a little lighter.
    let left = Int((line - 16) * scale), right = Int((line + width + 16) * scale), words = Int((line + reach) * scale)
    let ground = Int(100 * scale) * rep.bytesPerRow + left * size
    func marked(_ x: Int, _ row: Int) -> Bool {
        let at = row + x * size
        return abs(Int(data[at]) - Int(data[ground])) > 2 || abs(Int(data[at + 1]) - Int(data[ground + 1])) > 2 || abs(Int(data[at + 2]) - Int(data[ground + 2])) > 2
    }
    var out = Marks(), run: Int?, end = left
    for y in Int(60 * scale)..<Int((canvas.height - 40) * scale) {
        let row = y * rep.bytesPerRow
        var x = right - 1
        while x > end { if marked(x, row) { end = x }; x -= 1 }
        x = left
        while x < words, !marked(x, row) { x += 1 }
        if x < words {
            run = min(run ?? x, x)
        } else if let first = run {
            out.starts.append(CGFloat(first) / scale - line)
            run = nil
        }
    }
    out.end = CGFloat(end + 1) / scale - line
    return out
}

/// The stores as a server with something on every page leaves them.
@MainActor private func filled() -> AppStores {
    let stores = AppStores.forTests(), s = stores.root
    s.meta = ["kinds": [["id": "codex", "name": "Codex"], ["id": "claude", "name": "Claude Code"]]]
    s.timeZone = ["zone": "", "system": "Asia/Shanghai", "zones": []]
    s.agents = [["id": "a", "kind": "codex", "name": "Codex", "summary": "默认模型", "pill": ["text": "可用", "tone": "green"]]]
    s.employees = [Employee(["id": "e1", "name": "张一鸣", "duty": "带队", "agent": "a", "lead": true, "group": "产品研发", "usageLine": "还没有用过"]),
                   Employee(["id": "e2", "name": "求伯君", "duty": "写代码", "agent": "a", "group": "产品研发"])]
    s.presets = [Preset(["id": "p", "name": "产品研发", "line": "2 人", "lead": ["employee": "e1"], "seats": [["employee": "e1"], ["employee": "e2"]]])]
    stores.hostEnv.hostEnv = .loaded(["hidden": [["path": ".codex", "why": "agent", "here": true], ["path": ".aws", "why": "sensitive", "here": true]],
                                      "defaults": true, "janusHome": ".janus"])
    stores.library.library = ["resources": [["id": "s1", "kind": "skill", "name": "release-notes", "description": "写发布说明"],
                                            ["id": "m1", "kind": "mcp", "name": "linear", "description": "查 issue"]],
                              "skillGroups": [["type": "created", "items": ["s1"]]]]
    stores.library.recommended = ["skills": [["id": "r1", "title": "pdf", "blurb": "读写 PDF", "search": "pdf"]],
                                  "servers": [["id": "r2", "title": "github", "blurb": "查仓库", "search": "github"]]]
    stores.steward.read = .loaded([
        "name": "Janus",
        "setup": ["name": "", "api": "anthropic", "apis": [["api": "anthropic", "label": "Anthropic Messages", "detail": "请求地址"]], "keySet": true, "model": "m",
                  "thinkings": [["id": "high", "label": "高"]], "thinking": "high", "thinkingNote": "级别越高越慢",
                  "aboutYou": ["label": "把「关于你」给大家", "note": "对话和任务都看得到", "on": true],
                  "privacy": ["me": [["text": "me@example.com", "auto": true, "from": "Gmail"]]], "actsNote": "不再逐件问你"],
        "wechat": ["state": "connected", "title": "已连接", "disconnect": "断开", "rows": [["label": "连接时间", "value": "昨天"]], "about": ["text": "同一段对话"]],
        "wiki": ["status": ["note": "有新内容才归纳", "revisitNote": "每天回看一遍"], "remote": ["line": "还没有同步", "action": "连接仓库"]],
    ])
    return stores
}

/// Every page of the settings: its titles, explanations, rows, buttons, fields and hairlines start
/// on the page's one line, and the page ends as far in at the right. A glyph has up to two points of
/// room on its own left.
@Test @MainActor func everythingInTheSettingsStartsOnOneLine() throws {
    Typeface.register()
    // The app's own icon, drawn to the margin of one; the tests' process has another.
    let icon = NSApplication.shared.applicationIconImage
    defer { NSApp.applicationIconImage = icon }
    NSApp.applicationIconImage = NSImage(size: CGSize(width: 100, height: 100), flipped: false) {
        NSColor.brown.setFill()
        $0.insetBy(dx: 10, dy: 10).fill()
        return true
    }
    let stores = filled(), s = stores.root
    func check(_ page: String, _ view: some View, width: CGFloat = 720) throws {
        let m = try marks(view, width: width)
        #expect(m.starts.count > 3, "\(page): something is drawn (\(m.starts.count))")
        #expect(m.starts.allSatisfy { (-1...3).contains($0) }, "\(page): every line starts at the page's edge (\(m.starts))")
        #expect(abs(m.end - width) <= 1, "\(page): the page ends at its other edge (\(m.end))")
    }
    func settings() -> some View {
        SettingsView(store: s, agents: stores.agents, hostEnv: stores.hostEnv, library: stores.library) { StewardSettingsView(store: s, steward: stores.steward) }
    }
    for tab in AppStore.SettingsTab.allCases where ![.library, .employees, .usage].contains(tab) {
        s.openSettings(tab)
        s.settingsSection = nil
        try check("\(tab)", settings())
    }
    s.openSettings(.library)
    for kind in AppStore.LibraryKind.allCases {
        s.libraryKind = kind
        try check("library \(kind)", settings())
    }
    s.openSettings(.employees)
    for people in [AppStore.PeoplePane.employees, .presets] {
        s.settingsPeople = people
        try check("\(people)", settings(), width: 1000)
    }
    // The page reads its summary itself: what it shows of one, on the same page.
    let usage = UsageSummary(["summary": ["headline": "1.2M", "headlineCaption": "token", "headlineDetail": "近 30 天", "stats": [["label": "任务", "value": "3"]],
                                          "groups": [["name": "Codex", "amount": ["tokens": "1.2M"]]], "notes": ["价格是公开价"]],
                              "usage": ["agents": [["id": "a", "tokens": ["total": 1_200_000]]]]])
    try check("usage", HStack(spacing: 0) {
        Color.clear.frame(width: side)
        SettingsPage("用量") { UsageSummaryView(store: s, summary: usage) }.padding([.top, .trailing, .bottom], gap)
    })
}
