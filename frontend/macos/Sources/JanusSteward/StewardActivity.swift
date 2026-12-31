import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 记录: everything the steward did, by day, newest first, each with what can be done about it:
/// undo it, or see the brief it wrote.
struct StewardActivity: View {
    let steward: StewardStore
    /// The view's `activity`.
    let days: [JSON]

    var body: some View {
        Text(L.text("管家做的每件事都记在这里，能撤销的在这里撤销。")).foregroundStyle(Color.dim)
            .fixedSize(horizontal: false, vertical: true).padding(.bottom, 14)
        if days.isEmpty { EmptyNote(L.text("还没有。")) }
        ForEach(days, id: \.["day"].str) { d in
            BlockTitle(d["day"].str).padding(.bottom, 4)
            ForEach(d["rows"].array, id: \.["id"].str) { r in
                Line {
                    Text(r["at"].str).font(.mono).foregroundStyle(Color.faint).fixedSize()
                } content: {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(r["line"].str).strikethrough(r["undone"].truthy).foregroundStyle(r["undone"].truthy ? Color.faint : .ink)
                            .selectable().fixedSize(horizontal: false, vertical: true)
                        Text(r["kind"].str).font(.note).foregroundStyle(Color.faint)
                    }
                } trail: {
                    action(r)
                }
                .help(r["detail"].str)
            }
            Color.clear.frame(height: 22)
        }
    }

    @ViewBuilder private func action(_ r: JSON) -> some View {
        let target = r["target"].str
        Group {
            if r["undone"].truthy {
                Text(r["undo"]["done"].str)
            } else {
                switch ActivityAction(rawValue: r["action"].str) {
                case .undo: AsyncButton(r["undo"]["do"].str) { await steward.undoSteward(target) }.buttonStyle(.textLink)
                case .brief: Button(L.text("看")) { Task { await steward.showStewardBrief(target) } }.buttonStyle(.textLink)
                case .routine:
                    if let n = r["routine"].int { Button(L.text("看")) { Task { await steward.openRoutine(n, draft: target) } }.buttonStyle(.textLink) }
                case nil: EmptyView()
                }
            }
        }
        .font(.note).foregroundStyle(Color.faint)
    }
}
