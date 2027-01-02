import JanusBase
import JanusDesign
import SwiftUI

/// The files of a message in a chat app, those the person sent and those the steward sent them there: a line for each.
struct MessageFiles: View {
    let files: [JSON]

    var body: some View {
        if !files.isEmpty {
            VStack(alignment: .leading, spacing: 6) { ForEach(files, id: \.["id"].str, content: MessageFile.init) }
        }
    }
}

/// One file: its name, which shows it in Finder while it is on this computer, how large it is, and what the service
/// says of it: how far it got, or why it is not there.
private struct MessageFile: View {
    let file: JSON
    @Environment(\.reveal) private var reveal
    @Local private var nameId = UUID()

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "doc").font(.icon(.small)).foregroundStyle(Color.faint).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if let path = file["path"].string {
                        let show = { reveal(URL(fileURLWithPath: path)) }
                        Button(action: show) { name }.buttonStyle(.textLink).help(L.text("在 Finder 中显示"))
                            .probedButton(file["name"].str, id: nameId, action: show)
                    } else {
                        name
                    }
                    if let size = file["size"].string { Text(size).font(.fine).foregroundStyle(Color.faint).fixedSize() }
                }
                if let note = file["note"].string {
                    Text(note).font(.fine).foregroundStyle(file["ok"].truthy ? Color.faint : .you).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// Shortened in the middle: how it ends says what it is.
    private var name: some View { Text(verbatim: file["name"].str).lineLimit(1).truncationMode(.middle) }
}
