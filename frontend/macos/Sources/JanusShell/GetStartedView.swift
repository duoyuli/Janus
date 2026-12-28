import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// 「开始使用 Janus」 at the foot of the sidebar: how far the person is and what comes next, out of the
/// way of the pages. Closed, or with everything done, it is gone.
struct GetStartedCard: View {
    let store: AppStore
    let list: GetStarted
    @Local private var closeId = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 6) {
                Text(list.title).font(.strong).lineLimit(1).accessibilityAddTraits(.isHeader)
                Text(list.count).font(.fine).foregroundStyle(Color.faint).monospacedDigit()
                Spacer(minLength: 0)
                IconButton(symbol: "xmark", label: L.text("关闭清单"), size: .small, color: .faint, action: close)
                    .probedButton(L.text("关闭清单"), id: closeId, action: close)
            }
            .padding(.leading, 8)
            GetStartedSteps(store: store, list: list)
        }
        .padding(.leading, 4).padding(.trailing, 4).padding(.vertical, 6)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
        .padding(.top, 6)
    }

    private func close() { Task { await store.closeGetStarted() } }
}

/// The steps in order: what is done is ticked, the next one says what it is about, and one that
/// can be taken now opens where it is taken.
struct GetStartedSteps: View {
    let store: AppStore
    let list: GetStarted

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(list.steps) { GetStartedRow(store: store, step: $0) }
        }
    }
}

private struct GetStartedRow: View {
    let store: AppStore
    let step: GetStarted.Step
    @Local private var id = UUID()

    var body: some View {
        if let go = step.go {
            Button { store.take(go) } label: { line }
                .buttonStyle(.plain)
                .hoverable(Radius.control)
                .probedButton(step.title, id: id) { store.take(go) }
        } else {
            line.accessibilityElement(children: .combine)
        }
    }

    private var line: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: step.done ? "checkmark.circle.fill" : "circle").font(.icon(.regular))
                .foregroundStyle(step.done ? Color.add : step.next ? Color.accent : .faint)
                .accessibilityLabel(step.done ? L.text("已完成") : L.text("还没做"))
            VStack(alignment: .leading, spacing: 2) {
                Text(step.title).font(step.next ? .strong : .text).foregroundStyle(step.next ? Color.ink : step.done ? .faint : .dim)
                if step.next, !step.note.isEmpty {
                    Text(step.note).font(.fine).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
            if step.next, step.go != nil { Image(systemName: "chevron.right").font(.icon(.small, .semibold)).foregroundStyle(Color.faint) }
        }
        .padding(.horizontal, 8).padding(.vertical, 5)
        .contentShape(Rectangle())
    }
}
