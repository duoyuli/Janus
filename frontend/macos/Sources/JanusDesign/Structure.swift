import AppKit
import JanusBase
import SwiftUI

/// A place with nothing in it yet where starting is the point (no team, no Agent, no digital
/// employee, no source to read): what is missing in the section's face, one line on what it is
/// for, and the way to start. `tint` marks one the page can't work without.
package struct EmptyState<Actions: View>: View {
    let title: String
    let detail: String
    var tint: Color?
    @ViewBuilder var actions: Actions
    package init(title: String, detail: String, tint: Color? = nil, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.detail = detail
        self.tint = tint
        self.actions = actions()
    }

    package var body: some View {
        Card(padding: 20, tint: tint) {
            Text(title).font(.section)
            Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            actions
        }
    }
}

extension EmptyState where Actions == EmptyView {
    init(title: String, detail: String) {
        self.init(title: title, detail: detail, actions: { EmptyView() })
    }
}

/// Where a list would be, the one quiet line that says there is nothing in it.
package struct EmptyNote: View {
    let text: String
    package init(_ text: String) { self.text = text }

    package var body: some View {
        Text(text).font(.note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// The app's one motion for things that appear, fold open or float in (settings, a toast, a fold):
/// short and easing out, so the result is there before the eye waits for it; none with Reduce
/// Motion. Pages swap without motion: going somewhere is instant.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#motion
package enum Motion {
    package static func quick(_ reduce: Bool) -> Animation? { reduce ? nil : .easeOut(duration: 0.18) }
    /// For places without the SwiftUI environment at hand (styles, actions).
    package static var quick: Animation? { quick(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion) }
}

extension View {
    /// Scrolls to the section a pane was opened at, once it shows or the section changes, then
    /// clears it so the person scrolls freely after. `top` marks the page's very start: opened
    /// there, the page shows from the room over its first line.
    package func scrollsOnce<S: Hashable>(_ proxy: ScrollViewProxy, to section: Binding<S?>, top: S? = nil) -> some View {
        let go = {
            guard let s = section.wrappedValue else { return }
            section.wrappedValue = nil
            // On first appearance the sections are laid out after this call; scroll on the next turn.
            DispatchQueue.main.async { withAnimation { proxy.scrollTo(s, anchor: s == top ? .bottom : .top) } }
        }
        return onAppear(perform: go).onChange(of: section.wrappedValue) { go() }
    }
}

/// How many things wait on the person: an amber number, wherever it is counted.
struct WaitingCount: View {
    let n: Int
    var font: Font = .fine.weight(.medium)

    var body: some View {
        Text(verbatim: "\(n)")
            .font(font.monospacedDigit())
            .foregroundStyle(Color.you)
            .accessibilityLabel(L.text("\(n) 件待处理"))
    }
}
