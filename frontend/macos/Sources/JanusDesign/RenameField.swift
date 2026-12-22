import AppKit
import JanusBase
import SwiftUI

/// A title edited in place, for as long as the cursor is in it: ↩ keeps what was typed, Esc puts
/// the title back. Going anywhere else ends it too, and asks first whether to keep a title that was
/// changed. Keeping the title as it was sends nothing.
package struct RenameField: View {
    /// Where it stands in for the title.
    package enum Place {
        /// A page's list: a field of its own.
        case list
        /// The sidebar: as high as the row it replaces.
        case sidebar
        /// The title bar: the title's own type, with no box round it.
        case bar
    }

    let title: String
    let place: Place
    let ask: @MainActor (String) -> Bool
    let commit: (String) -> Void
    let cancel: () -> Void
    @Local private var text: String
    @Local private var done = false
    @FocusState private var focused: Bool

    /// `ask` says whether to keep a changed title the person left without ↩.
    package init(title: String, in place: Place = .list, ask: @escaping @MainActor (String) -> Bool = confirmRename, commit: @escaping (String) -> Void, cancel: @escaping () -> Void) {
        self.title = title
        self.place = place
        self.ask = ask
        self.commit = commit
        self.cancel = cancel
        _text = Local(initialValue: title)
    }

    package var body: some View {
        Group {
            let field = TextField(L.text("标题"), text: $text)
            switch place {
            case .list: field.field()
            case .sidebar:
                let shape = RoundedRectangle(cornerRadius: Radius.control)
                field.textFieldStyle(.plain).padding(.horizontal, 8).frame(height: 32)
                    .background(Color.up, in: shape).overlay(shape.strokeBorder(Color.line2))
            case .bar: field.textFieldStyle(.plain).font(.ui(14, .semibold))
            }
        }
        .labelsHidden()
        .focused($focused)
        .background(PressElsewhere { typed in
            guard changed(typed) else { leave(typed); return false }
            // Once the press is over: the question runs its own event loop.
            DispatchQueue.main.async { leave(typed) }
            return true
        })
        .onAppear { focused = true }
        .onSubmit { finish(keep: true, text) }
        .onExitCommand { finish(keep: false, text) }
        .onChange(of: focused) { _, now in if !now { leave(text) } }
        .accessibilityLabel(L.text("新标题"))
    }

    private func changed(_ typed: String) -> Bool {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        return !typed.isEmpty && typed != title
    }

    /// The person went elsewhere without saying what becomes of it.
    private func leave(_ typed: String) {
        guard !done else { return }
        // Asking takes the focus, which comes back here.
        done = true
        if changed(typed) && ask(typed) { commit(typed) } else { cancel() }
    }

    private func finish(keep: Bool, _ typed: String) {
        guard !done else { return }
        done = true
        if keep && typed != title { commit(typed) } else { cancel() }
    }
}

/// Asks whether a title that was changed is kept.
@MainActor
package func confirmRename(_ title: String) -> Bool {
    confirm(L.text("保存新标题？"), L.text("改成「\(title)」。"), ok: L.text("保存"), no: L.text("不保存"), destructive: false)
}

/// Hears a press anywhere in the window but on the field it is behind: most of what is pressed
/// does not take the cursor, so the field would not know. `pressed` is given what is in the field
/// and says whether the press ends there, or still does what it does.
struct PressElsewhere: NSViewRepresentable {
    let pressed: (String) -> Bool

    func makeNSView(context: Context) -> Listener { Listener() }
    func updateNSView(_ view: Listener, context: Context) { view.pressed = pressed }

    final class Listener: NSView {
        var pressed: (String) -> Bool = { _ in false }
        private var monitor: Any?

        override func viewDidMoveToWindow() {
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = window == nil ? nil : NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] event in
                MainActor.assumeIsolated { self?.takes(event) ?? false } ? nil : event
            }
        }

        /// Whether the press ends here. The words come from the cursor's own editor, which has what
        /// an input method is still composing.
        func takes(_ event: NSEvent) -> Bool {
            guard let window, event.window === window, !bounds.contains(convert(event.locationInWindow, from: nil)),
                  let editor = window.firstResponder as? NSTextView,
                  // The cursor may have gone to another field already.
                  bounds.intersects(convert(editor.bounds, from: editor)) else { return false }
            return pressed(editor.string)
        }
    }
}
