import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// Picking follow-ups to ignore or delete together: which are picked, how a row, a heading and the
// page's foot look meanwhile, and the keys.

/// What the person does with the follow-ups picked (`to` of `POST /api/steward/follow-ups/settle`).
package enum SettleAs: String, CaseIterable {
    /// Not something to follow up; only what is still open can be ignored.
    case dismissed
    case deleted
}

/// The follow-ups picked while the person picks some, by id. `order` is the page's, top to bottom.
package struct FollowUpPicks: Equatable {
    package private(set) var ids: Set<String> = []
    /// The row last clicked, where a click with ⇧ starts from.
    private var anchor: String?

    package init() {}

    /// A click on row `id`: picked or no longer. `range` (⇧ held) picks everything from the row
    /// clicked before to this one, and leaves out nothing.
    mutating func turn(_ id: String, range: Bool, in order: [String]) {
        if range, let from = anchor.flatMap({ order.firstIndex(of: $0) }), let to = order.firstIndex(of: id) {
            ids.formUnion(order[min(from, to)...max(from, to)])
        } else if ids.remove(id) == nil {
            ids.insert(id)
        }
        anchor = id
    }

    func all(of part: [String]) -> Bool { !part.isEmpty && ids.isSuperset(of: part) }

    /// 「全选」 over `part` of the page, or 「取消全选」 once all of it is picked.
    mutating func turnAll(_ part: [String]) {
        if all(of: part) { ids.subtract(part) } else { ids.formUnion(part) }
    }

    /// ⌘A.
    mutating func pick(_ order: [String]) { ids.formUnion(order) }

    /// The page was read again: what is no longer on it is no longer picked.
    mutating func keep(_ order: [String]) {
        ids.formIntersection(order)
        if let a = anchor, !order.contains(a) { anchor = nil }
    }
}

/// A batch the person ignored or deleted that ⌘Z takes back while the list it was done in shows.
package final class SettledBatch: Equatable {
    package let id: String
    let how: SettleAs

    init(id: String, how: SettleAs) {
        self.id = id
        self.how = how
    }

    package static func == (a: SettledBatch, b: SettledBatch) -> Bool { a === b }
}

/// A follow-up while some are picked: the whole row picks it, its circle a box. Nothing else in it can
/// be pressed.
struct PickableFollowUp: View {
    let row: JSON
    let on: Bool
    /// Told whether ⇧ was held.
    let turn: (_ range: Bool) -> Void
    @Local private var id = UUID()

    var body: some View {
        let words = row["text"].str
        Line(action: { turn(NSApp.currentEvent?.modifierFlags.contains(.shift) == true) }) {
            PickBox(on: on)
        } content: {
            FollowUpWords(row: row, lit: on)
        }
        .background(on ? Color.accent.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
        .accessibilityRepresentation {
            Toggle(isOn: Binding(get: { on }, set: { _ in turn(false) })) { FollowUpWords(row: row, lit: on) }.toggleStyle(.checkbox)
        }
        .probedButton(words, id: id) { turn(false) }
    }
}

/// The box of a row that is picked or not: in the color of what is on, unlike 「做完了」.
private struct PickBox: View {
    let on: Bool

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.chip)
        shape.fill(on ? Color.accent : .clear)
            .overlay { shape.strokeBorder(Color.faint, lineWidth: on ? 0 : 1.5) }
            .overlay { if on { Image(systemName: "checkmark").font(.icon(.mini, .bold)).foregroundStyle(Color.onAccent) } }
            .frame(width: 18, height: 18)
    }
}

/// 「全选 N 条」 beside a heading while follow-ups are picked.
struct PickAll: View {
    let steward: StewardStore
    let part: [String]
    @Local private var id = UUID()

    var body: some View {
        let title = steward.stewardPanels.picking?.all(of: part) == true ? L.text("取消全选") : L.text("全选 \(part.count) 条")
        let act = { steward.stewardPanels.picking?.turnAll(part) ?? () }
        Button(title, action: act).buttonStyle(.textLink).font(.note).probedButton(title, id: id, action: act)
    }
}

/// The foot of the page while follow-ups are picked: how many, what can be done with them, a way out.
struct PickBar: View {
    let steward: StewardStore
    let picks: FollowUpPicks
    @Local private var busy = false
    @Local private var ids = (ignore: UUID(), delete: UUID(), cancel: UUID())

    var body: some View {
        let rows = steward.pickedFollowUps, n = rows.count
        let open = rows.count { FollowUpState.of($0) == .open }
        HStack(spacing: 8) {
            Text(n == 0 ? L.text("点一下选中，按住 Shift 选一段") : L.text("已选 \(n) 条"))
                .foregroundStyle(n == 0 ? Color.dim : .ink)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            act(open == 0 ? L.text("忽略") : L.text("忽略 \(open) 条"), ids.ignore, .dismissed, on: open > 0)
                .help(open > 0 ? L.text("以后不再记一样的，30 天内能重新打开") : n == 0 ? L.text("先选几条") : L.text("选中的都处理过了，不用忽略"))
            act(n == 0 ? L.text("删除") : L.text("删除 \(n) 条"), ids.delete, .deleted, on: n > 0)
                .help(n > 0 ? L.text("从列表里去掉，以后不再记一样的") : L.text("先选几条"))
            Button(L.text("取消"), action: leave).buttonStyle(.option).help(L.text("退出选择（esc）"))
                .probedButton(L.text("取消"), id: ids.cancel, action: leave)
        }
        .controlSize(.small)
        .padding(.leading, 14).padding(.trailing, 8).padding(.vertical, 10)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
        .overlay(RoundedRectangle(cornerRadius: Radius.pane).strokeBorder(Color.line2))
        .overOthers()
        .shadow(color: .black.opacity(0.12), radius: 8, y: 2)
        .frame(maxWidth: PanelRoom.text)
        .padding(.horizontal, 16).padding(.bottom, 12).padding(.top, 6)
    }

    private func act(_ title: String, _ id: UUID, _ how: SettleAs, on: Bool) -> some View {
        let run = { $busy.run { await steward.settlePicked(as: how) } }
        return Button(title, action: run).buttonStyle(.line).fixedSize().disabled(!on || busy)
            .probedButton(title, id: id, enabled: on && !busy, action: run)
    }

    private func leave() { steward.stewardPanels.picking = nil }
}

extension View {
    /// ⌘A picks every follow-up while `picking`. Where the cursor is in a text, it is the text's.
    func pickAllKey(_ picking: Bool, _ pick: @escaping @MainActor () -> Void) -> some View {
        overlay {
            if picking {
                Button("") {
                    if NSApp.keyWindow?.firstResponder is NSText { NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil) } else { pick() }
                }
                .keyboardShortcut("a").buttonStyle(.plain)
                .frame(width: 0, height: 0).opacity(0).allowsHitTesting(false).accessibilityHidden(true)
            }
        }
    }

    /// ⌘Z takes back what was last ignored or deleted while the tab it was done in shows, in turn with what
    /// else the window can undo.
    func undoesFollowUps(_ steward: StewardStore) -> some View { modifier(UndoesFollowUps(steward: steward)) }
}

private struct UndoesFollowUps: ViewModifier {
    let steward: StewardStore
    @Environment(\.undoManager) private var undo

    func body(content: Content) -> some View {
        content
            .onChange(of: steward.settledBatches) { was, now in
                for gone in was where !now.contains(gone) { undo?.removeAllActions(withTarget: gone) }
                for batch in now where !was.contains(batch) {
                    undo?.addStep(batch.how == .dismissed ? L.text("忽略跟进") : L.text("删除跟进"), for: batch) { batch in
                        Task { await steward.undoFollowUps(batch.id) }
                    }
                }
            }
            .onChange(of: steward.root.stewardTab) { steward.forgetSettled() }
            .onChange(of: steward.root.showingSettings) { _, over in if over { steward.forgetSettled() } }
            .onDisappear {
                for batch in steward.settledBatches { undo?.removeAllActions(withTarget: batch) }
                steward.forgetSettled()
            }
    }
}
