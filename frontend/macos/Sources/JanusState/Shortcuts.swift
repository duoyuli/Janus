import JanusBase
import SwiftUI

/// Every key Janus takes for something of its own, in one list: the menus, the pages and Settings › 通用
/// › 全部快捷键 all read it, so a new one shows there once it has a case here. Left out are the keys that
/// mean the same in any app (↩, Esc, space, and what macOS's own menus bring: copy, undo, close, quit)
/// and those that work only inside a popover or a menu of their own. `ShortcutTests` finds a key written
/// anywhere else.
package enum Shortcut: CaseIterable {
    case new, newLoose, newProject, openDocument, settings
    case interrupt, answer, decline, pause, copySummary, exportLog, replayBack, replayForward
    case changes, plan, outputs, audit, fillPage, sidebar, back, forward, refresh, zoomIn, zoomOut, wholePicture
    case projectUp, projectDown
    case pickAll, saveEmployee

    /// The parts of the list, in its order.
    package enum Part: CaseIterable {
        case start, work, look, sidebar, pages

        package var title: String {
            switch self {
            case .start: L.text("新建和打开")
            case .work: L.text("对话和任务")
            case .look: L.text("查看")
            case .sidebar: L.text("侧栏")
            case .pages: L.text("管家和团队")
            }
        }
    }

    package var part: Part {
        switch self {
        case .new, .newLoose, .newProject, .openDocument, .settings: .start
        case .interrupt, .answer, .decline, .pause, .copySummary, .exportLog, .replayBack, .replayForward: .work
        case .changes, .plan, .outputs, .audit, .fillPage, .sidebar, .back, .forward, .refresh, .zoomIn, .zoomOut, .wholePicture: .look
        case .projectUp, .projectDown: .sidebar
        case .pickAll, .saveEmployee: .pages
        }
    }

    /// What it does, as the list says it. Keys with the same words share a line.
    package var title: String {
        switch self {
        case .new: L.text("新建")
        case .newLoose: L.text("新建临时对话")
        case .newProject: L.text("新建项目")
        case .openDocument: L.text("打开 Markdown 文件")
        case .settings: L.text("打开设置")
        case .interrupt: L.text("打断这一轮")
        case .answer: L.text("选建议的回答")
        case .decline: L.text("拒绝这一次")
        case .pause: L.text("暂停或继续任务")
        case .copySummary: L.text("复制交付摘要")
        case .exportLog: L.text("导出审计日志")
        case .replayBack, .replayForward: L.text("上一条、下一条事件")
        case .changes: L.text("改动")
        case .plan: L.text("计划或验收标准")
        case .outputs: L.text("产出")
        case .audit: L.text("审计日志")
        case .fillPage: L.text("右侧面板铺满页面")
        case .sidebar: L.text("显示或隐藏侧栏")
        case .back, .forward: L.text("返回、前进")
        case .refresh: L.text("刷新")
        case .zoomIn, .zoomOut, .wholePicture: L.text("放大、缩小、显示整张图片")
        case .projectUp, .projectDown: L.text("上移、下移项目")
        case .pickAll: L.text("全选跟进")
        case .saveEmployee: L.text("保存数字员工")
        }
    }

    /// When it works, where the words alone would not say.
    package var when: String {
        switch self {
        case .answer, .decline: L.text("有审批或提问，并且输入框空着时")
        case .replayBack, .replayForward: L.text("回放任务时")
        case .zoomIn, .zoomOut, .wholePicture: L.text("看大图时")
        case .projectUp, .projectDown: L.text("先点中项目")
        case .pickAll: L.text("在管家的跟进里选几条一起处理时")
        case .saveEmployee: L.text("在设置 › 团队里改了还没保存时")
        default: ""
        }
    }

    package var key: KeyEquivalent {
        switch self {
        case .new, .newLoose, .newProject: "n"
        case .openDocument: "o"
        case .settings: ","
        case .interrupt: "."
        case .answer: .return
        case .decline: .delete
        case .pause, .fillPage: "p"
        case .copySummary: "c"
        case .exportLog: "e"
        case .replayBack: .leftArrow
        case .replayForward: .rightArrow
        case .changes: "1"
        case .plan: "2"
        case .outputs: "3"
        case .audit: "4"
        case .sidebar, .saveEmployee: "s"
        case .back: "["
        case .forward: "]"
        case .refresh: "r"
        case .zoomIn: "+"
        case .zoomOut: "-"
        case .wholePicture: "0"
        case .projectUp: .upArrow
        case .projectDown: .downArrow
        case .pickAll: "a"
        }
    }

    package var modifiers: EventModifiers {
        switch self {
        case .newLoose: [.command, .option]
        case .newProject, .pause, .copySummary, .exportLog: [.command, .shift]
        case .fillPage, .sidebar: [.command, .control]
        case .projectUp, .projectDown: .option
        case .replayBack, .replayForward: []
        default: .command
        }
    }

    /// Its keys as they are on the keyboard, in the order macOS writes them: `⇧`, `⌘`, `N`.
    package var caps: [String] {
        let held = [(EventModifiers.control, "⌃"), (.option, "⌥"), (.shift, "⇧"), (.command, "⌘")].filter { modifiers.contains($0.0) }.map(\.1)
        let last = switch key {
        case .return: "↩"
        case .delete: "⌫"
        case .leftArrow: "←"
        case .rightArrow: "→"
        case .upArrow: "↑"
        case .downArrow: "↓"
        default: String(key.character).uppercased()
        }
        return held + [last]
    }

    /// A line of the list: what it does, when, and the keys for it.
    package struct Line: Identifiable {
        package let title: String
        package let when: String
        package var keys: [Shortcut]
        package var id: String { title }
    }

    /// The lines of a part, those with the same words in one.
    package static func lines(_ part: Part) -> [Line] {
        allCases.filter { $0.part == part }.reduce(into: []) { lines, one in
            if let at = lines.firstIndex(where: { $0.title == one.title }) { lines[at].keys.append(one) } else { lines.append(Line(title: one.title, when: one.when, keys: [one])) }
        }
    }
}

extension View {
    /// Its keys, as the list has them.
    package func shortcut(_ one: Shortcut) -> some View { keyboardShortcut(one.key, modifiers: one.modifiers) }
}
