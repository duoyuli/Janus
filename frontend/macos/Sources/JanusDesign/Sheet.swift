import JanusBase
import SwiftUI

/// Every editor sheet looks and closes the same way: a title (and at most one line under it), the
/// form scrolling between two hairlines, and one footer with what removes the thing at the leading
/// edge and Cancel (Esc) and the main action (↩) at the trailing edge. What went wrong in it shows
/// over the end of the form until it is closed (`NoticeCards`).
package struct SheetLayout<Lead: View, Trailing: View, Content: View, Footer: View>: View {
    let title: String
    var subtitle = ""
    /// False for a form that fills the sheet itself (a text editor that grows with the sheet).
    var scrolls = true
    /// The row (by its `.id`) the form opens scrolled to, at the top: what the person came to edit.
    var opensAt: AnyHashable?
    /// Before the title: what the sheet edits, as a picture (an avatar, an icon).
    @ViewBuilder var lead: Lead
    /// After the title: a switch of how the sheet edits it (form or JSON).
    @ViewBuilder var trailing: Trailing
    @ViewBuilder var content: Content
    @ViewBuilder var footer: Footer
    @Environment(\.noticeHost) private var notices
    /// How tall what is said over the form's end is.
    @Local private var told: CGFloat = 0
    package init(title: String, subtitle: String = "", scrolls: Bool = true, opensAt: AnyHashable? = nil, @ViewBuilder lead: () -> Lead, @ViewBuilder trailing: () -> Trailing, @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) {
        self.title = title
        self.subtitle = subtitle
        self.scrolls = scrolls
        self.opensAt = opensAt
        self.lead = lead()
        self.trailing = trailing()
        self.content = content()
        self.footer = footer()
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                lead
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.paneTitle).lineLimit(1)
                    if !subtitle.isEmpty {
                        Text(subtitle).font(.note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
                trailing
            }
            .padding(.horizontal, Sheet.inset).padding(.top, 18).padding(.bottom, 14)
            Color.line.frame(height: 1)
            Group {
                if scrolls {
                    ScrollViewReader { proxy in
                        ScrollView {
                            content.frame(maxWidth: .infinity, alignment: .leading).padding(Sheet.inset)
                                // Clear of what is said over the form's end.
                                .padding(.bottom, notices?.sheetProblems.isEmpty == false ? told : 0)
                        }
                        .onAppear { if let opensAt { proxy.scrollTo(opensAt, anchor: .top) } }
                    }
                } else {
                    content.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).padding(Sheet.inset)
                }
            }
            // Over the form, not beside it: a sheet does not grow once it is open, and what it says
            // would push its buttons out of it.
            .overlay(alignment: .bottom) {
                if let notices {
                    NoticeCards(store: notices, problems: notices.sheetProblems)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { told = $0 }
                        .padding(12)
                }
            }
            Color.line.frame(height: 1)
            HStack(spacing: 10) { footer }
                .padding(.horizontal, Sheet.inset).padding(.vertical, 14)
        }
        .overlay(alignment: .topTrailing) {
            if let notices, let t = notices.toast { Toast(text: t) { notices.hideToast() }.padding(12) }
        }
        .background(Color.pane)
        .janusLook()
    }
}

extension SheetLayout where Trailing == EmptyView {
    package init(title: String, subtitle: String = "", scrolls: Bool = true, @ViewBuilder lead: () -> Lead,
         @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) {
        self.init(title: title, subtitle: subtitle, scrolls: scrolls, lead: lead, trailing: { EmptyView() }, content: content, footer: footer)
    }
}

extension SheetLayout where Lead == EmptyView, Trailing == EmptyView {
    package init(title: String, subtitle: String = "", scrolls: Bool = true, opensAt: AnyHashable? = nil,
         @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) {
        self.init(title: title, subtitle: subtitle, scrolls: scrolls, opensAt: opensAt, lead: { EmptyView() }, trailing: { EmptyView() },
                  content: content, footer: footer)
    }
}

enum Sheet {
    /// The inset of a sheet's title, form and footer.
    static let inset: CGFloat = 20
}

/// One field of a sheet's form: its label over it, something that belongs to the label (a link,
/// a menu) at the trailing end of that line, and a hint under it. The MCP editor's two-column form
/// is the one form laid out otherwise.
package struct FormField<Accessory: View, Content: View>: View {
    let label: String
    var hint = ""
    @ViewBuilder var accessory: Accessory
    @ViewBuilder var content: Content
    package init(label: String, hint: String = "", @ViewBuilder accessory: () -> Accessory, @ViewBuilder content: () -> Content) {
        self.label = label
        self.hint = hint
        self.accessory = accessory()
        self.content = content()
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                Text(label).font(.note.weight(.semibold))
                Spacer(minLength: 8)
                accessory
            }
            content
            if !hint.isEmpty { Text(hint).font(.fine).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

extension FormField where Accessory == EmptyView {
    package init(_ label: String, hint: String = "", @ViewBuilder content: () -> Content) {
        self.init(label: label, hint: hint, accessory: { EmptyView() }, content: content)
    }
}

/// The trailing end of a sheet's footer: Cancel (Esc), which asks before edits that were not saved
/// go, and the main action (↩), which says it is at work while it saves.
package struct SheetActions: View {
    let primary: String
    var dirty = false
    var busy = false
    var disabled = false
    /// Why the main action can't run yet, or what it does.
    var help = ""
    /// A second way to finish, between Cancel and the main action (「只创建」 beside 「创建并马上开工」).
    var secondary: (title: String, action: () -> Void)?
    let action: () -> Void
    package init(primary: String, dirty: Bool = false, busy: Bool = false, disabled: Bool = false, help: String = "", secondary: (title: String, action: () -> Void)? = nil, action: @escaping () -> Void) {
        self.primary = primary
        self.dirty = dirty
        self.busy = busy
        self.disabled = disabled
        self.help = help
        self.secondary = secondary
        self.action = action
    }
    @Environment(\.dismiss) private var dismiss
    @Local private var id = UUID()

    package var body: some View {
        Spacer(minLength: 0)
        Button(L.text("取消")) { if !dirty || confirmDiscard() { dismiss() } }
            .buttonStyle(.line)
            .keyboardShortcut(.cancelAction)
        if let secondary {
            Button(secondary.title, action: secondary.action).buttonStyle(.line).disabled(busy || disabled)
        }
        Button(busy ? L.text("正在保存…") : primary, action: action)
            .buttonStyle(.primary)
            .keyboardShortcut(.defaultAction)
            .disabled(busy || disabled)
            .help(help)
            .probedButton(primary, id: id, enabled: !busy && !disabled, action: action)
    }
}

/// What removes the thing a sheet edits: the leading end of its footer, in red, asking first
/// through its own action. One look in every sheet.
package struct SheetDelete: View {
    let title: String
    let action: () -> Void
    package init(title: String, action: @escaping () -> Void) {
        self.title = title
        self.action = action
    }

    package var body: some View {
        Button(title, role: .destructive, action: action).buttonStyle(.line)
    }
}

/// The inside of a popover: one inset and one of three widths, so every popover reads as one family.
/// Popovers open under what they belong to (`arrowEdge: .bottom`).
package enum Popover {
    package static let width: CGFloat = 360
    /// For text to read, such as the shared context or a log.
    package static let wide: CGFloat = 420
    /// For rows of numbers with their labels and a list of what they add up from: the run's usage.
    package static let table: CGFloat = 560
}

extension View {
    /// A popover of the app's own: what is in it laid out by `PopoverBody`, a type of this module
    /// for the same reason as `Debounced`.
    package func popover<Content: View>(isPresented: Binding<Bool>, width: CGFloat, height: CGFloat? = nil, arrowEdge: Edge = .bottom,
                                @ViewBuilder content: @escaping () -> Content) -> some View {
        popover(isPresented: isPresented, arrowEdge: arrowEdge) { PopoverBody(width: width, height: height, content: content) }
    }
}

/// What a popover shows: the same inset and one of the three widths (`Popover`), with `height` a
/// scroll view that tall. The width is set here, never left to what is in it: text that sizes to
/// its content measures itself on one line when no width is given, and one character a line at none.
struct PopoverBody<Content: View>: View {
    let width: CGFloat
    var height: CGFloat?
    @ViewBuilder var content: Content

    var body: some View {
        if let height {
            ScrollView { inset }.frame(height: height)
        } else {
            inset
        }
    }

    private var inset: some View {
        content.padding(14).frame(width: width, alignment: .leading).background(Color.pane).janusLook()
    }
}

/// A multi-line text box: the same inset well as the composers (darker than a card, a hairline
/// round it), red round it when what is in it can't be saved, and grey text in it while empty.
package struct TextArea: View {
    @Binding var text: String
    var placeholder = ""
    var minHeight: CGFloat = 120
    var maxHeight: CGFloat = .infinity
    var mono = false
    var invalid = false
    /// What VoiceOver calls it.
    var label = ""
    /// Turned on, the caret goes into it, and it is off again.
    var typing: Binding<Bool>
    @FocusState private var focused: Bool
    /// An input method is composing here: what it shows is not in `text` yet, and the grey text
    /// makes way for it.
    @Local private var composing = false
    package init(text: Binding<String>, placeholder: String = "", minHeight: CGFloat = 120, maxHeight: CGFloat = .infinity, mono: Bool = false, invalid: Bool = false, label: String = "", typing: Binding<Bool> = .constant(false)) {
        _text = text
        self.placeholder = placeholder
        self.minHeight = minHeight
        self.maxHeight = maxHeight
        self.mono = mono
        self.invalid = invalid
        self.label = label
        self.typing = typing
    }

    package var body: some View {
        let font: Font = mono ? .mono : .text
        ZStack(alignment: .topLeading) {
            TextEditor(text: $text)
                .font(font)
                .scrollContentBackground(.hidden)
                .accessibilityLabel(label.isEmpty ? placeholder : label)
                .focused($focused)
                .onChange(of: typing.wrappedValue, initial: true) { _, on in
                    guard on else { return }
                    // On the next turn: a view does not take the focus while it is being put in the window.
                    DispatchQueue.main.async { focused = true; typing.wrappedValue = false }
                }
                // Each step of a composition moves the caret, though the text may not say it changed.
                .onReceive(NotificationCenter.default.publisher(for: NSTextView.didChangeSelectionNotification)) { composes($0) }
                .onReceive(NotificationCenter.default.publisher(for: NSText.didChangeNotification)) { composes($0) }
            if text.isEmpty && !composing && !placeholder.isEmpty {
                // TextEditor insets its text by 5 points; the hint starts where typing does.
                Text(verbatim: placeholder).font(font).foregroundStyle(.tertiary)
                    .padding(.leading, 5)
                    .fixedSize(horizontal: false, vertical: true)
                    .allowsHitTesting(false).accessibilityHidden(true)
            }
        }
        .padding(8)
        .frame(minHeight: minHeight, maxHeight: maxHeight)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
        .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(invalid ? Color.del : Color.line2))
    }

    private func composes(_ told: Notification) {
        guard focused, let field = told.object as? NSTextView else { return }
        // Asked once this step is over: a composition given up is still marked while the caret moves.
        DispatchQueue.main.async { composing = field.hasMarkedText() }
    }
}

/// The actions of a thing that don't need a button of their own: one quiet 「…」 in a fixed place,
/// a native menu (Tab reaches it, Space opens it, Esc closes it). What removes the thing goes last,
/// under a separator.
package struct MoreMenu<Items: View>: View {
    /// What VoiceOver and the hover help call it, such as 「团队操作」.
    var label = L.text("更多操作")
    /// Quieter in every row of a list than over a page.
    var color = Color.dim
    @ViewBuilder var items: Items
    package init(label: String = L.text("更多操作"), color: Color = .dim, @ViewBuilder items: () -> Items) {
        self.label = label
        self.color = color
        self.items = items()
    }

    package var body: some View {
        Menu { items } label: {
            Image(systemName: "ellipsis")
                .font(.icon(.regular, .medium))
                .foregroundStyle(color)
                .frame(width: 26, height: 26)
                .contentShape(Rectangle())
        }
        .quietMenu(hover: Radius.control)
        .help(label)
        .accessibilityLabel(label)
    }
}

extension View {
    /// A `Menu` drawn as its label alone: no button chrome, no indicator, its own size, lit under
    /// the pointer with corners of `hover`.
    package func quietMenu(hover: CGFloat) -> some View {
        menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .fixedSize()
            .hoverable(hover)
    }
}
