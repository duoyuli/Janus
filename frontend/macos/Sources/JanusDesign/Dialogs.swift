import AppKit
import JanusBase
import SwiftUI

/// Asks before something that cannot be undone. With `dontAskAgainFor`, the alert offers a
/// "不再提醒" checkbox whose state is remembered in the given `UserDefaults` key; once set, the
/// answer is yes without asking. `no` names the other answer, which Esc gives.
@MainActor
package func confirm(
    _ title: String, _ message: String = "", ok: String = L.text("继续"), no: String = L.text("取消"), destructive: Bool = true,
    dontAskAgainFor key: String? = nil
) -> Bool {
    if let key, UserDefaults.janus.bool(forKey: key) { return true }
    let a = question(title, message, ok: ok, no: no, destructive: destructive)
    if key != nil {
        a.showsSuppressionButton = true
        a.suppressionButton?.title = L.text("不再提醒")
    }
    let confirmed = a.runModal() == .alertFirstButtonReturn
    if confirmed, let key, a.suppressionButton?.state == .on {
        UserDefaults.janus.set(true, forKey: key)
    }
    return confirmed
}

/// The alert `confirm` asks with. `warnings` are what to look at twice before a yes: each stands out
/// in red between the text and the buttons.
@MainActor
package func question(_ title: String, _ message: String, warnings: [String] = [], ok: String, no: String = L.text("取消"), destructive: Bool = true) -> NSAlert {
    let a = NSAlert()
    a.messageText = title
    a.informativeText = message
    a.alertStyle = destructive ? .warning : .informational
    if !warnings.isEmpty { a.accessoryView = QuestionWarnings(warnings) }
    a.addButton(withTitle: ok)
    // A Chinese "取消" is not recognized as Cancel, so give it Esc (and ⌘.) explicitly.
    a.addButton(withTitle: no).keyEquivalent = "\u{1b}"
    if destructive { a.buttons.first?.hasDestructiveAction = true }
    return a
}

/// What an alert says in red over its buttons.
package final class QuestionWarnings: NSTextField {
    package private(set) var warnings: [String] = []

    convenience init(_ warnings: [String]) {
        self.init(wrappingLabelWithString: warnings.map { "⚠︎ \($0)" }.joined(separator: "\n\n"))
        self.warnings = warnings
        font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
        textColor = NSColor(Color.del)
        isSelectable = false
        // As wide as the text over it, and as tall as that takes.
        preferredMaxLayoutWidth = 240
        frame.size = NSSize(width: 240, height: fittingSize.height)
    }
}

/// A question with more than one way to go on: the index of the option chosen (the first is the
/// default, on Return), or `nil` for Cancel (Esc).
package func choose(_ title: String, _ message: String, _ options: [String]) -> Int? {
    let a = NSAlert()
    a.messageText = title
    a.informativeText = message
    a.alertStyle = .informational
    for o in options { a.addButton(withTitle: o) }
    a.addButton(withTitle: L.text("取消")).keyEquivalent = "\u{1b}"
    let picked = a.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    return picked < options.count ? picked : nil
}

/// The one warning before a run and everything Janus kept for it go away. The project's files
/// are not touched, so they are not part of the warning's promise.
@MainActor
package func confirmDeleteRun(_ title: String) -> Bool {
    let name = title.isEmpty ? L.text("这个任务") : L.text("「\(title)」")
    return confirm(
        L.text("删除任务？"),
        L.text("\(name)的记录、子任务、输出和日志都会删除，找不回来。还没合并回分支的改动先存成补丁；你的目录和已合并的结果不受影响。"),
        ok: L.text("删除"),
        dontAskAgainFor: "janus.deleteRunNoConfirm"
    )
}

/// Asks before a chat goes: its record and its scratch directory, files the agent left there included.
@MainActor
package func confirmDeleteChat(_ title: String, project: String?) -> Bool {
    let name = title.isEmpty ? L.text("这个对话") : L.text("「\(title)」")
    let what = project.map { L.text("\(name)的聊天记录和日志都会删除，找不回来；进行中的会话会停止。还没合并回分支的改动先存成补丁；项目 \($0) 里的文件不受影响。") }
        ?? L.text("\(name)的聊天记录、日志和专属工作目录（含 Agent 留下的文件）都会删除，找不回来；进行中的会话会停止。")
    return confirm(L.text("删除对话？"), what, ok: L.text("删除"))
}

/// Asks before a sheet closes with edits that were not saved.
@MainActor
package func confirmDiscard() -> Bool {
    confirm(L.text("放弃未保存的更改？"), L.text("关闭后，这次的修改不会保存。"), ok: L.text("放弃更改"))
}

/// One folder the person picks in the system's open panel, or nil when they cancel. `start` is
/// where the panel opens; `create` lets them make a new folder there (the panel's own default
/// otherwise); `hidden` shows hidden folders.
@MainActor
package func chooseFolder(prompt: String, message: String = "", start: String = "", create: Bool? = nil, hidden: Bool = false) -> URL? {
    let p = NSOpenPanel()
    p.canChooseDirectories = true
    p.canChooseFiles = false
    p.allowsMultipleSelection = false
    if let create { p.canCreateDirectories = create }
    p.showsHiddenFiles = hidden
    p.prompt = prompt
    p.message = message
    if !start.isEmpty { p.directoryURL = URL(fileURLWithPath: start) }
    return p.runModal() == .OK ? p.url : nil
}
