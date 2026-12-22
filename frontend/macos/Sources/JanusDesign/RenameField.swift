import JanusBase
import SwiftUI

/// A title edited in place, as Finder renames a file: it opens with the title in it and the cursor
/// there; ↩ or clicking elsewhere keeps what was typed, Esc puts the title back. Keeping the title
/// as it was sends nothing.
package struct RenameField: View {
    let title: String
    /// In a bar: the title's own type, with no box round it.
    let bare: Bool
    let commit: (String) -> Void
    let cancel: () -> Void
    @Local private var text: String
    @Local private var done = false
    @FocusState private var focused: Bool

    package init(title: String, bare: Bool = false, commit: @escaping (String) -> Void, cancel: @escaping () -> Void) {
        self.title = title
        self.bare = bare
        self.commit = commit
        self.cancel = cancel
        _text = Local(initialValue: title)
    }

    package var body: some View {
        Group {
            if bare {
                TextField(L.text("标题"), text: $text).textFieldStyle(.plain).font(.ui(14, .semibold))
            } else {
                TextField(L.text("标题"), text: $text).field()
            }
        }
            .labelsHidden()
            .focused($focused)
            .onAppear { focused = true }
            .onSubmit { finish(keep: true) }
            .onExitCommand { finish(keep: false) }
            .onChange(of: focused) { _, now in if !now { finish(keep: true) } }
            .accessibilityLabel(L.text("新标题"))
    }

    private func finish(keep: Bool) {
        guard !done else { return }
        done = true
        if keep && text != title { commit(text) } else { cancel() }
    }
}
