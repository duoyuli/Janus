import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 快捷键: the one that can be chosen, and under 「全部快捷键」 every one the app has (`Shortcut`), to look up.
struct ShortcutsBlock: View {
    let store: AppStore
    @Local private var open = false

    var body: some View {
        let sendKey = store.services.sendKey
        SettingsBlock(L.text("快捷键")) {
            SettingsRow(L.text("发送消息"), sendKey.value.note) {
                Segmented(SendKey.allCases.reversed(), selection: Bindable(sendKey).value, label: L.text("发送消息"), title: \.title)
            }
            OpenRow(L.text("全部快捷键"), L.text("应用里已有的，点开查看"), open: open, last: !open) { open.toggle() }
            if open { ShortcutList() }
        }
    }
}

private struct ShortcutList: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Shortcut.Part.allCases, id: \.self) { part in
                let lines = Shortcut.lines(part)
                Text(part.title).font(.note.weight(.medium)).foregroundStyle(Color.faint).padding(.top, 14).padding(.bottom, 2)
                    .accessibilityAddTraits(.isHeader)
                ForEach(lines) { one in row(one, last: one.id == lines.last?.id) }
            }
        }
        .padding(.leading, 16)
    }

    private func row(_ one: Shortcut.Line, last: Bool) -> some View {
        HStack(spacing: 20) {
            VStack(alignment: .leading, spacing: 1) {
                Text(one.title)
                if !one.when.isEmpty { Text(one.when).font(.note).foregroundStyle(Color.faint) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            HStack(spacing: 14) {
                ForEach(one.keys, id: \.self) { key in
                    HStack(spacing: 4) { ForEach(key.caps, id: \.self) { KeyCap($0) } }
                }
            }
            .fixedSize()
        }
        .padding(.vertical, 7)
        .overlay(alignment: .bottom) { if !last { Color.line.frame(height: 1) } }
        .accessibilityElement(children: .combine)
    }
}

/// One key as it is on the keyboard.
private struct KeyCap: View {
    let name: String
    init(_ name: String) { self.name = name }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.control)
        Text(verbatim: name).font(.note).foregroundStyle(Color.dim)
            .padding(.horizontal, 6).frame(minWidth: 26, minHeight: 24)
            .background(Color.up, in: shape)
            .overlay(shape.strokeBorder(Color.line2))
    }
}
