import JanusBase
import SwiftUI

/// What a page read (`Loadable`), laid out: a spinner while it is on its way, the problem with
/// 「重试」 when it was not read (in the middle of the page, or as a note in its place), and the
/// content once it is.
package struct LoadableView<Value, Content: View>: View {
    package enum Style {
        /// The whole page: the problem in its middle (`ProblemPage`).
        case page
        /// A part of a page: the problem where it would be (`ProblemNote`).
        case note
    }

    let state: Loadable<Value>
    var style = Style.page
    let store: any ProblemHost
    var retry: (@MainActor () async -> Void)?
    @ViewBuilder let content: (Value) -> Content
    package init(state: Loadable<Value>, style: Style = Style.page, store: any ProblemHost, retry: (@MainActor () async -> Void)? = nil, @ViewBuilder content: @escaping (Value) -> Content) {
        self.state = state
        self.style = style
        self.store = store
        self.retry = retry
        self.content = content
    }

    package var body: some View {
        switch state {
        case .loaded(let value): content(value)
        case .failed(let problem):
            switch style {
            case .page: ProblemPage(problem: problem, store: store, retry: retry)
            case .note: ProblemNote(problem: problem, store: store, retry: retry)
            }
        case .idle, .loading:
            switch style {
            case .page: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            case .note: ProgressView().controlSize(.small).frame(maxWidth: .infinity)
            }
        }
    }
}

extension Binding where Value == Bool {
    /// Do `work` with this flag up from the click until it is done. The flag goes up before the
    /// task starts, so the button it disables cannot send the same thing twice; a click while it
    /// is up does nothing.
    @MainActor
    package func run(_ work: @escaping @MainActor () async -> Void) {
        guard !wrappedValue else { return }
        wrappedValue = true
        Task {
            await work()
            wrappedValue = false
        }
    }
}

/// A button whose action takes a while: busy from the click until it is done, disabled meanwhile,
/// its label told whether it is busy (「正在派出…」).
package struct AsyncButton<Label: View>: View {
    var role: ButtonRole?
    let action: @MainActor () async -> Void
    @ViewBuilder let label: (_ busy: Bool) -> Label
    @Local private var busy = false

    init(role: ButtonRole? = nil, action: @escaping @MainActor () async -> Void, @ViewBuilder label: @escaping (_ busy: Bool) -> Label) {
        self.role = role
        self.action = action
        self.label = label
    }

    package var body: some View {
        Button(role: role) { $busy.run(action) } label: { label(busy) }
            .disabled(busy)
    }
}

extension AsyncButton where Label == Text {
    /// A button titled `title`, and `busyTitle` while it works.
    package init(_ title: String, busy busyTitle: String? = nil, role: ButtonRole? = nil, action: @escaping @MainActor () async -> Void) {
        self.init(role: role, action: action) { busy in Text(busy ? busyTitle ?? title : title) }
    }
}

extension View {
    /// `task(id:)` that waits `delay` after the last change of `id` before doing `work`: a change
    /// within it starts the wait over, and a wait cut short does nothing (typing in a search, a
    /// folder's path).
    package func task<ID: Equatable>(id: ID, debounce delay: Duration, _ work: @escaping @MainActor () async -> Void) -> some View {
        modifier(Debounced(id: id, delay: delay, work: work))
    }
}

/// A type of this module, so that no other module sees SwiftUI's `task` behind `task(id:debounce:)`.
/// A Release build inlines a `package` function whose body is all public API into its callers, and
/// linking then fails with "opaque type descriptor … symbol(s) not found"; Debug does not show it.
private struct Debounced<ID: Equatable>: ViewModifier {
    let id: ID
    let delay: Duration
    let work: @MainActor () async -> Void

    func body(content: Content) -> some View {
        content.task(id: id) {
            do { try await Task.sleep(for: delay) } catch { return }
            await work()
        }
    }
}
