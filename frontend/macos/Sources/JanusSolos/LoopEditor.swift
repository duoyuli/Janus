import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// A Loop as its form holds it.
struct LoopDraft: Equatable {
    var name = ""
    var prompt = ""
    /// When it looks; no schedule for one that looks only when called.
    var when = ScheduleDraft()

    /// The form of Loop `l`; empty for a new one (no id).
    init(_ l: JSON) {
        guard !l["id"].str.isEmpty else { return }
        name = l["name"].str
        prompt = l["prompt"].str
        // The shape the server reads the expression as (`scheduleShape`).
        when = ScheduleDraft(l["schedule"]["cron"].string, shape: l["scheduleShape"])
    }

    /// What saving it sends (`LoopInput`).
    var body: JSON {
        ["name": JSON(name), "prompt": JSON(prompt), "schedule": when.schedule.map { ["cron": JSON($0.cron)] } ?? .null]
    }

    /// What is still to fill in; nil when only the schedule is left to check.
    var missing: String? {
        prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? L.text("先写看什么") : nil
    }
}

/// Make a Loop, or change one: its name, what it looks at each time and when. 项目主控 does them all.
package struct LoopEditor: View {
    let store: AppStore
    let loops: LoopsStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var draft: LoopDraft
    @Local private var initial: LoopDraft
    @Local private var checked = ScheduleCheck()
    @Local private var saving = false

    package init(store: AppStore, loops: LoopsStore, original: JSON) {
        self.store = store
        self.loops = loops
        self.original = original
        let start = LoopDraft(original)
        _draft = Local(wrappedValue: start)
        _initial = Local(wrappedValue: start)
    }

    /// Ready-made ones: a name for the button and the whole of what it fills in.
    static let examples: [(String, String)] = [
        (L.text("分拣 GitHub issue"), L.text("用 gh 看 <owner/repo> 新开和有更新的 issue。能复现的 bug 和范围清楚的需求派出去做；只是提问的，直接在 issue 下回答；需求不清楚的问我。")),
        (L.text("每天看 CI"), L.text("看 <owner/repo> 主分支最近的 CI。有失败就找出原因：能修的派出去修；偶发的先记下来，连续出现再派。")),
        (L.text("盯依赖更新"), L.text("看项目的依赖有没有新版本。补丁版本直接派出去升级；大版本先读更新说明，有破坏性改动的问我。")),
    ]

    package var body: some View {
        let new = original["id"].str.isEmpty
        SheetLayout(title: new ? L.text("新建值班") : L.text("修改值班"), subtitle: subtitle) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("名字")) {
                    TextField(L.text("比如：看 CI。不写就用下面的第一行"), text: $draft.name).field().accessibilityLabel(L.text("名字"))
                }
                FormField(L.text("看什么，遇到什么情况怎么办")) {
                    TextArea(text: $draft.prompt, placeholder: L.text("每次都照这段话看。写清楚看哪里、什么情况派出去、什么情况问你、什么情况只告诉你。"),
                             minHeight: 104, maxHeight: 260, label: L.text("看什么，遇到什么情况怎么办"))
                    HStack(spacing: 12) {
                        Text(L.text("从示例开始：")).foregroundStyle(Color.faint)
                        ForEach(Self.examples, id: \.0) { name, text in
                            Button(name) { draft.prompt = text }.buttonStyle(.textLink).help(text)
                        }
                    }
                    .font(.note).foregroundStyle(Color.dim)
                }
                when
            }
        } footer: {
            // A new Loop can also be made without starting it; the main action has it look at once.
            let missing = draft.missing ?? (draft.when.often == nil ? nil : checked.missing)
            SheetActions(primary: new ? L.text("创建并马上看一次") : L.text("保存"), dirty: draft != initial, busy: saving,
                         disabled: missing != nil, help: missing ?? "",
                         secondary: new ? (L.text("只创建"), { save(wakeNow: false) }) : nil) { save(wakeNow: new ? true : nil) }
        }
        .frame(width: 640).frame(minHeight: 480, idealHeight: 700)
        .task(id: draft.when.schedule?.cron, debounce: .milliseconds(250)) {
            let said = await store.check(draft.when)
            if !Task.isCancelled { checked = said }
        }
    }

    private var subtitle: String {
        let how = L.text("在 \(store.project(original["project"].str)?.name ?? "") 里，项目主控按时间来看一眼。它自己不改文件，要改的事派出去。")
        return original["status"]["watchesFiles"] == .bool(false) ? L.text("\(how)这里不是 Git 仓库，它真改了什么 Janus 看不出来。") : how
    }

    // MARK: When

    private var when: some View {
        FormField(L.text("什么时候"), hint: whenHint) {
            ScheduleFields(draft: $draft.when, often: Self.often, none: L.text("只在叫它时"), checked: checked)
        }
    }

    /// How often, in the order offered; nil is only when called.
    private static let often: [ClockSchedule.Kind?] = [.minutes, .hours, .daily, .weekdays, .weekly, .monthly, nil, .cron]

    private var whenHint: String {
        draft.when.often == nil
            ? L.text("你点「现在看一次」或和它说话时才看。")
            : L.text("按 \(store.scheduleZone) 的时间，在设置 › 通用里改。上次没看完就顺延；Mac 睡着错过的，醒来补一次。")
    }

    /// `wakeNow` only goes with a new one.
    private func save(wakeNow: Bool?) {
        var body = draft.body
        if let wakeNow { body["wakeNow"] = JSON(wakeNow) }
        $saving.run {
            if await loops.saveLoop(original, body) { dismiss() }
        }
    }
}
