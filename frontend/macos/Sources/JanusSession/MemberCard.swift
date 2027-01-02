import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// Who a member of the run is, shown when the pointer rests on its picture or name: its
// responsibility and how it runs.

/// The card: picture, name, what it is doing now when known, its responsibility, how it runs and
/// which version of its employee it was made from.
struct MemberCard: View {
    let who: RecordModel.Who
    /// What it is doing now (the bar's faces know it).
    var now: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Face(who.person, size: 28)
                Text(who.name).font(.strong)
                if who.lead { Tag(L.text("负责人")) }
            }
            if let now, !now.isEmpty { Text(verbatim: now).font(.note).foregroundStyle(Color.dim) }
            if !who.duty.isEmpty {
                Text(verbatim: who.duty).font(.note).fixedSize(horizontal: false, vertical: true)
            }
            if !who.setup.isEmpty { Text(verbatim: who.setup).font(.note).foregroundStyle(Color.faint) }
            if !who.version.isEmpty { Text(verbatim: who.version).font(.note).foregroundStyle(Color.faint) }
        }
    }
}

/// Rest the pointer on it a moment and the member's card shows; leave and it goes. Not the
/// system's tooltip: that takes a second or two of rest on a small spot, and few would find it.
struct MemberHover: ViewModifier {
    let who: RecordModel.Who
    var now: String?
    @Local private var shown = false
    @Local private var wait: Task<Void, Never>?

    /// How long the pointer rests before the card shows (seconds).
    static let delay: UInt64 = 350_000_000

    func body(content: Content) -> some View {
        content
            .contentShape(Rectangle())
            .onPointer { inside in
                wait?.cancel()
                if inside {
                    wait = Task { @MainActor in
                        try? await Task.sleep(nanoseconds: Self.delay)
                        if !Task.isCancelled { shown = true }
                    }
                } else {
                    shown = false
                }
            }
            .popover(isPresented: Binding(get: { shown }, set: { shown = $0 }), width: Popover.width) {
                MemberCard(who: who, now: now)
            }
            .accessibilityHint(Text(verbatim: [who.duty, who.setup, who.version].filter { !$0.isEmpty }.joined(separator: "\n")))
    }
}

extension View {
    /// The member's card on a short hover (`MemberHover`); nothing for the person and Janus.
    @ViewBuilder package func memberHover(_ who: RecordModel.Who, now: String? = nil) -> some View {
        if who.m == .null { self } else { modifier(MemberHover(who: who, now: now)) }
    }
}
