import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// 「更新内容」: what a version changed, new things, improvements and fixes apart, each change by its
/// first sentence with the rest under it. With a newer version out it opens on that one, and the one
/// running is a click away.
// @project-doc docs/architecture/20261031-frontend.md#release_notes
package struct WhatsNewSheet: View {
    let store: AppStore
    let whatsNew: WhatsNew
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    package init(store: AppStore, whatsNew: WhatsNew) {
        self.store = store
        self.whatsNew = whatsNew
    }

    package var body: some View {
        let shown = whatsNew.versions[whatsNew.shown]
        SheetLayout(title: L.text("\(Updater.label(shown.version)) 更新了什么")) {
            EmptyView()
        } trailing: {
            if whatsNew.versions.count > 1 {
                Segmented(Array(whatsNew.versions.indices), selection: Binding(get: { whatsNew.shown }, set: { store.whatsNew?.shown = $0 }), label: L.text("看哪一版")) {
                    $0 == 0 ? L.text("新版本") : L.text("现在这一版")
                }
            }
        } content: {
            // Each version opens at its top.
            VersionChanges(notes: shown.notes).id(whatsNew.shown)
        } footer: {
            if let page = shown.page { Button(L.text("在 GitHub 上看")) { openURL(page) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim) }
            Spacer(minLength: 0)
            Button(L.text("关闭")) { dismiss() }.buttonStyle(.line).keyboardShortcut(.cancelAction)
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 420, idealHeight: 560)
    }
}

/// The changes of one version in the interface's language.
private struct VersionChanges: View {
    let notes: String

    var body: some View {
        let read = ReleaseNotes.grouped(ReleaseNotes.text(notes, english: L.serverLanguage == "en"))
        VStack(alignment: .leading, spacing: 28) {
            if read.text.isEmpty && read.groups.isEmpty {
                Text(L.text("这个版本没写更新内容。")).foregroundStyle(Color.faint)
            }
            if !read.text.isEmpty { markdown(read.text) }
            ForEach(read.groups.indices, id: \.self) { i in
                let group = read.groups[i]
                VStack(alignment: .leading, spacing: 12) {
                    HStack(alignment: .firstTextBaseline, spacing: 7) {
                        Text(group.kind?.title ?? L.text("其他")).font(.section).accessibilityAddTraits(.isHeader)
                        Text(verbatim: "\(group.changes.count)").font(.note).foregroundStyle(Color.faint).monospacedDigit()
                    }
                    ForEach(group.changes.indices, id: \.self) { n in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(verbatim: "•").foregroundStyle(Color.faint).accessibilityHidden(true)
                            VStack(alignment: .leading, spacing: 3) {
                                markdown(group.changes[n].title)
                                if !group.changes[n].detail.isEmpty { markdown(group.changes[n].detail).foregroundStyle(Color.dim) }
                            }
                        }
                    }
                }
            }
        }
        .selectable()
    }

    private func markdown(_ text: String) -> some View { MDBlocks(nodes: MD.blocks(text), base: nil, style: .page) }
}
