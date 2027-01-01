import AppKit
import JanusBase
import SwiftUI

/// A text field that grows with its content, sent with the key chosen in Settings › 通用
/// (`SendKey`, ⌘↩ unless changed). Given `images`, it also takes
/// images: ⌘V pastes a screenshot or image files copied in Finder, images can be dropped on it,
/// and the paperclip picks files. They show as thumbnails above the text until sent. Given a
/// `footer` (the page's send button), the box ends in a bar: the paperclip at its start, the
/// footer after it.
package struct Composer<Footer: View>: View {
    @Binding var text: String
    var images: Binding<[PastedImage]>?
    var placeholder: String
    var disabled: Bool
    var minHeight: CGFloat
    /// Each change puts the cursor here (and scrolls to it).
    var focus: Int
    /// Takes the keyboard as it first appears, so the person can type at once.
    var focusOnAppear: Bool
    var onSubmit: () -> Void
    /// Where the caret is in what is written, for who offers something for the word it is in.
    var caret: Binding<DraftCaret?>
    /// Arrow keys, Tab, ↩ and Esc while a list of suggestions is open; true when it took the key.
    var onNavigate: ((ComposerNav) -> Bool)?
    /// Grey text after what is typed, such as a command's arguments still to write.
    var ghost: String?
    /// The start page's size: rounder and roomier than in a conversation.
    var large: Bool
    var footer: Footer
    @Local private var height: CGFloat = 0
    /// An input method is composing: what it shows is not in `text` yet, and nothing grey goes
    /// under it.
    @Local private var composing = false
    /// The cursor is in it.
    @Local private var editing = false
    @Environment(\.sendKey) private var sendKey

    package init(text: Binding<String>, images: Binding<[PastedImage]>? = nil, placeholder: String, disabled: Bool = false, minHeight: CGFloat = 60,
         focus: Int = 0, focusOnAppear: Bool = false, caret: Binding<DraftCaret?> = .constant(nil), onNavigate: ((ComposerNav) -> Bool)? = nil, ghost: String? = nil,
         large: Bool = false, onSubmit: @escaping () -> Void, @ViewBuilder footer: () -> Footer) {
        _text = text
        self.large = large
        self.caret = caret
        self.onNavigate = onNavigate
        self.ghost = ghost
        self.images = images
        self.placeholder = placeholder
        self.disabled = disabled
        self.minHeight = minHeight
        self.focus = focus
        self.focusOnAppear = focusOnAppear
        self.onSubmit = onSubmit
        self.footer = footer()
    }

    private var radius: CGFloat { large ? Radius.box : Radius.pane }

    package var body: some View {
        VStack(alignment: .leading, spacing: large ? 10 : 8) {
            if let images, !images.wrappedValue.isEmpty { AttachmentStrip(images: images) }
            if Footer.self == EmptyView.self {
                HStack(alignment: .bottom, spacing: 6) {
                    field
                    clip
                }
            } else {
                field
                HStack(spacing: 8) {
                    clip
                    footer
                }
            }
        }
        .padding(large ? EdgeInsets(top: 14, leading: 16, bottom: 12, trailing: 14) : EdgeInsets(top: 10, leading: 10, bottom: 10, trailing: 10))
        .background(Color.up, in: RoundedRectangle(cornerRadius: radius))
        .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(editing ? Color.lineOn : .line2))
    }

    private var field: some View {
        ZStack(alignment: .topLeading) {
            if composing {
                EmptyView()
            } else if text.isEmpty {
                Text(placeholder).font(.text).foregroundStyle(Color.faint).lineLimit(1).padding(.leading, 5).allowsHitTesting(false).accessibilityHidden(true)
            } else if let ghost, !text.contains("\n") {
                // Laid out like the field's own line: what is typed, invisible, then the grey rest.
                (Text(verbatim: text).foregroundStyle(.clear) + Text(verbatim: ghost).foregroundStyle(Color.faint))
                    .font(.text).lineLimit(1)
                    .padding(.leading, 5).allowsHitTesting(false).accessibilityHidden(true)
            }
            ComposerField(text: $text, height: $height, composing: $composing, editing: $editing, disabled: disabled, sendKey: sendKey, focus: focus, focusOnAppear: focusOnAppear, caret: caret, onImages: images.map { b in { add($0, to: b) } }, onNavigate: onNavigate, onSubmit: onSubmit)
                .frame(height: max(minHeight, min(max(height, 18), 240)))
                .accessibilityLabel(placeholder)
        }
        // Not the footer: it may offer what to do about it.
        .opacity(disabled ? 0.6 : 1)
    }

    @ViewBuilder private var clip: some View {
        if let images {
            IconButton(symbol: "paperclip", label: L.text("添加图片"), help: L.text("添加图片（也可以直接 ⌘V 粘贴截图，或把图片拖进来）")) { pick(into: images) }
                .disabled(disabled || images.wrappedValue.count >= Attach.maxImages)
        }
    }

    private func add(_ new: [PastedImage], to images: Binding<[PastedImage]>) {
        let room = Attach.maxImages - images.wrappedValue.count
        images.wrappedValue.append(contentsOf: new.prefix(max(0, room)))
        if new.count > room { NSSound.beep() }
    }

    private func pick(into images: Binding<[PastedImage]>) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.allowsMultipleSelection = true
        panel.message = L.text("选择要附上的图片")
        guard panel.runModal() == .OK else { return }
        add(panel.urls.compactMap { Attach.prepare(try? Data(contentsOf: $0), name: $0.lastPathComponent) }, to: images)
    }
}

extension Composer where Footer == EmptyView {
    package init(text: Binding<String>, images: Binding<[PastedImage]>? = nil, placeholder: String, disabled: Bool = false, minHeight: CGFloat = 60,
         focus: Int = 0, onNavigate: ((ComposerNav) -> Bool)? = nil, ghost: String? = nil, onSubmit: @escaping () -> Void) {
        self.init(text: text, images: images, placeholder: placeholder, disabled: disabled, minHeight: minHeight, focus: focus, onNavigate: onNavigate, ghost: ghost, onSubmit: onSubmit) { EmptyView() }
    }
}

/// The keys a composer hands to the suggestions open above it.
/// `enter` takes a suggestion as `accept` does; where there is none it is the field's own key again.
package enum ComposerNav { case up, down, accept, enter, dismiss }

/// Thumbnails of the images about to be sent, each shown large on a click and with a way to
/// take it out.
struct AttachmentStrip: View {
    @Binding var images: [PastedImage]
    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(images) { img in
                    AttachmentThumb(image: img) { images.removeAll { $0.id == img.id } }
                }
            }
            .padding(.top, 5).padding(.trailing, 5)
        }
    }
}

private struct AttachmentThumb: View {
    let image: PastedImage
    let remove: () -> Void

    @Local private var thumb: NSImage?

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Thumb(image: thumb, size: 56)
                .showsLarge(.attachment(image.id), label: L.text("图片 \(image.name)")) { [data = image.data] in data }
                .task(id: image.id) { thumb = await Thumbnails.make(image.data, side: 56) }
            Button(action: remove) {
                Image(systemName: "xmark.circle.fill").symbolRenderingMode(.palette).foregroundStyle(.white, .black.opacity(0.6))
            }
            .buttonStyle(.plain).offset(x: 5, y: -5).help(L.text("移除这张图片")).accessibilityLabel(L.text("移除 \(image.name)"))
        }
    }
}

/// The editable text of a `Composer`: an NSTextView, so that paste and drop can take images
/// (a SwiftUI text field only takes text), sent with `sendKey`.
package struct ComposerField: NSViewRepresentable {
    @Binding var text: String
    @Binding var height: CGFloat
    @Binding var composing: Bool
    @Binding var editing: Bool
    var disabled: Bool
    var sendKey: SendKey
    var focus = 0
    var focusOnAppear = false
    var caret: Binding<DraftCaret?> = .constant(nil)
    var onImages: (([PastedImage]) -> Void)?
    var onNavigate: ((ComposerNav) -> Bool)?
    var onSubmit: () -> Void
    package init(text: Binding<String>, height: Binding<CGFloat>, composing: Binding<Bool> = .constant(false), editing: Binding<Bool> = .constant(false), disabled: Bool, sendKey: SendKey, focus: Int = 0, focusOnAppear: Bool = false, caret: Binding<DraftCaret?> = .constant(nil), onImages: (([PastedImage]) -> Void)? = nil, onNavigate: ((ComposerNav) -> Bool)? = nil, onSubmit: @escaping () -> Void) {
        _text = text
        _height = height
        _composing = composing
        _editing = editing
        self.disabled = disabled
        self.sendKey = sendKey
        self.focus = focus
        self.focusOnAppear = focusOnAppear
        self.caret = caret
        self.onImages = onImages
        self.onNavigate = onNavigate
        self.onSubmit = onSubmit
    }

    package final class TextView: NSTextView {
        var onImages: (([PastedImage]) -> Void)?
        var onNavigate: ((ComposerNav) -> Bool)?
        var onSubmit: () -> Void = {}
        var sendKey = SendKey.standard
        /// Take the keyboard once, when first shown in a window.
        var focusWhenShown = false
        /// Not covered or otherwise out of reach: only then does it take the cursor.
        package internal(set) var reached = true

        package override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard focusWhenShown, let window else { return }
            focusWhenShown = false
            DispatchQueue.main.async { [weak self] in
                // Not from under a sheet, nor from a field the person is already typing in.
                guard let self, window.attachedSheet == nil, !(window.firstResponder is NSTextView) else { return }
                window.makeFirstResponder(self)
            }
        }
        package override func becomeFirstResponder() -> Bool {
            let took = reached && super.becomeFirstResponder()
            if took { (delegate as? Coordinator)?.edits(true) }
            return took
        }
        package override func resignFirstResponder() -> Bool {
            let left = super.resignFirstResponder()
            if left { (delegate as? Coordinator)?.edits(false) }
            return left
        }
        /// An input method began or ended a composition: not every such step is a change of text.
        package override func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
            super.setMarkedText(string, selectedRange: selectedRange, replacementRange: replacementRange)
            (delegate as? Coordinator)?.composes(hasMarkedText())
        }
        package override func unmarkText() {
            super.unmarkText()
            (delegate as? Coordinator)?.composes(hasMarkedText())
        }

        /// Where ⌘V and Edit > Paste read from; a test gives it a pasteboard of its own.
        var pasteboard: NSPasteboard = .general

        package override func keyDown(with event: NSEvent) {
            // Suggestions above the field take the arrows, Tab, a bare ↩ and Esc while open.
            if !hasMarkedText(), let onNavigate, let nav = Self.nav(event), onNavigate(nav) { return }
            // The send key sends; anything else edits as usual. An input method's composition is
            // not in the draft yet: ⌘↩ waits for it to be committed, and a bare ↩ goes to the
            // input method, which commits the composition with it.
            guard sendKey.sends(keyCode: event.keyCode, modifiers: event.modifierFlags) else { return super.keyDown(with: event) }
            if !hasMarkedText() { onSubmit() }
            else if !event.modifierFlags.contains(.command) { super.keyDown(with: event) }
        }

        /// What a key does to open suggestions: ↑ ↓ move, Tab and a bare ↩ take one, Esc closes them.
        static func nav(_ event: NSEvent) -> ComposerNav? {
            let mods = event.modifierFlags.intersection([.command, .shift, .option, .control])
            switch event.keyCode {
            case 126 where mods.isEmpty: return .up
            case 125 where mods.isEmpty: return .down
            case 48 where mods.isEmpty: return .accept
            case 36 where mods.isEmpty, 76 where mods.isEmpty: return .enter
            case 53: return .dismiss
            default: return nil
            }
        }

        /// Applies text from SwiftUI, except while an input method is composing. The marked
        /// text is already in `string` but has not reached the bindings yet; writing the old
        /// text back would end the composition and drop what the person is typing.
        func syncText(_ text: String, caret: DraftCaret? = nil) {
            guard string != text, !hasMarkedText() else { return }
            let length = (text as NSString).length, at = selectedRange().location
            // Whoever wrote it says where to go on; else what was written to its end goes on at the end, as do
            // words put into an empty field (a message taken back).
            let to = caret.flatMap { $0.text == text ? $0.at : nil } ?? (at >= (string as NSString).length ? length : at)
            string = text
            setSelectedRange(NSRange(location: min(to, length), length: 0))
        }

        package override func paste(_ sender: Any?) {
            if takeImages(from: pasteboard) { return }
            pasteAsPlainText(sender)
        }

        /// A text view alone refuses an image-only pasteboard, which leaves the Edit > Paste
        /// item disabled, so ⌘V never reaches `paste(_:)`. This field does take images.
        package override func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
            if takesImages(item) { return true }
            return super.validateUserInterfaceItem(item)
        }

        package override func validateMenuItem(_ item: NSMenuItem) -> Bool {
            if takesImages(item) { return true }
            return super.validateMenuItem(item)
        }

        private func takesImages(_ item: any NSValidatedUserInterfaceItem) -> Bool {
            item.action == #selector(paste(_:)) && onImages != nil && isEditable && Attach.hasImages(pasteboard)
        }

        /// What ⌘V does with a pasteboard holding images; false leaves it to the text paste.
        @discardableResult
        package func takeImages(from pb: NSPasteboard) -> Bool {
            guard let onImages, isEditable else { return false }
            let images = Attach.images(from: pb)
            if images.isEmpty { return false }
            onImages(images)
            return true
        }

        package override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
            if onImages != nil, isEditable, Attach.hasImages(sender.draggingPasteboard) { return .copy }
            return super.draggingEntered(sender)
        }

        package override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
            if onImages != nil, isEditable, Attach.hasImages(sender.draggingPasteboard) { return .copy }
            return super.draggingUpdated(sender)
        }

        package override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
            if let onImages, isEditable, Attach.hasImages(sender.draggingPasteboard) {
                let images = Attach.images(from: sender.draggingPasteboard)
                if !images.isEmpty { onImages(images); return true }
            }
            return super.performDragOperation(sender)
        }
    }

    package final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: ComposerField
        /// The `focus` already acted on.
        var focused: Int
        init(_ parent: ComposerField) { self.parent = parent; focused = parent.focus }
        package func textDidChange(_ n: Notification) {
            guard let tv = n.object as? NSTextView else { return }
            // Only committed text goes into the draft; a composition belongs to the input method.
            if !tv.hasMarkedText() {
                // Before the text: what is asked for the draft depends on it.
                stands(tv)
                parent.text = tv.string
            }
            composes(tv.hasMarkedText())
            measure(tv)
        }
        package func textViewDidChangeSelection(_ n: Notification) {
            // As part of a change of text it comes before the text does.
            guard let tv = n.object as? NSTextView, !tv.hasMarkedText(), tv.string == parent.text else { return }
            stands(tv)
        }
        private func stands(_ tv: NSTextView) {
            let now = DraftCaret(tv.string, at: tv.selectedRange().location)
            if parent.caret.wrappedValue != now { parent.caret.wrappedValue = now }
        }
        func composes(_ now: Bool) { if parent.composing != now { parent.composing = now } }
        /// Later: the cursor may move while SwiftUI is updating.
        func edits(_ now: Bool) { DispatchQueue.main.async { if self.parent.editing != now { self.parent.editing = now } } }
        func measure(_ tv: NSTextView) {
            guard let lm = tv.layoutManager, let tc = tv.textContainer else { return }
            lm.ensureLayout(for: tc)
            let h = ceil(lm.usedRect(for: tc).height)
            if abs(h - parent.height) > 0.5 { DispatchQueue.main.async { self.parent.height = h } }
        }
    }

    package func makeCoordinator() -> Coordinator { Coordinator(self) }

    package func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        let tv = TextView()
        tv.delegate = context.coordinator
        tv.isRichText = false
        tv.importsGraphics = false
        tv.allowsUndo = true
        tv.drawsBackground = false
        tv.font = Typeface.text
        tv.textColor = .labelColor
        tv.textContainerInset = .zero
        tv.isAutomaticQuoteSubstitutionEnabled = false
        tv.isAutomaticDashSubstitutionEnabled = false
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        tv.textContainer?.widthTracksTextView = true
        tv.textContainer?.containerSize = NSSize(width: 0, height: CGFloat.greatestFiniteMagnitude)
        tv.registerForDraggedTypes([.fileURL, .png, .tiff])
        tv.focusWhenShown = focusOnAppear
        scroll.documentView = tv
        return scroll
    }

    package func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let tv = scroll.documentView as? TextView else { return }
        tv.syncText(text, caret: caret.wrappedValue)
        tv.isEditable = !disabled
        tv.isSelectable = !disabled
        tv.reached = context.environment.isEnabled
        // What is typed goes nowhere the person cannot see (`PanelBeside`).
        if !tv.reached, let window = tv.window, window.firstResponder === tv { window.makeFirstResponder(nil) }
        tv.onImages = onImages
        tv.onSubmit = onSubmit
        tv.onNavigate = onNavigate
        tv.sendKey = sendKey
        context.coordinator.measure(tv)
        if focus != context.coordinator.focused {
            context.coordinator.focused = focus
            DispatchQueue.main.async {
                tv.window?.makeFirstResponder(tv)
                scroll.scrollToVisible(scroll.bounds)
            }
        }
    }
}
