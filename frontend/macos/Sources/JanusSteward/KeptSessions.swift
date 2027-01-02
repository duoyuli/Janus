import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The agent sessions kept whole for the steward to look up (`sessions` of the source's row, and
/// `GET /api/steward/sessions`): how many, a field to find one, and each to delete. Every line is the
/// server's.
struct KeptSessions: View {
    let steward: StewardStore
    let kept: JSON

    /// What the list is read again for: other words, another number of sessions kept, or another language.
    private struct Asked: Equatable {
        let words: String
        let count: Int?
        let language: String
    }

    var body: some View {
        let read = steward.keptSessions
        let rows = read.value?["rows"].array ?? []
        VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(kept["line"].str)
                Text(kept["note"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            }
            if (kept["count"].int ?? 0) > 0 {
                TextField(L.text("在存下的会话里找"), text: Binding(get: { steward.stewardPanels.keptWords }, set: { steward.stewardPanels.keptWords = $0 }))
                    .field().frame(maxWidth: 320)
                if let problem = read.problem { ProblemNote(problem: problem, store: steward.root) { await steward.loadKeptSessions() } }
                if let empty = read.value?["empty"].string { Text(empty).font(.note).foregroundStyle(Color.faint) }
                ForEach(rows, id: \.["n"].int) { row in
                    HStack(spacing: 10) {
                        TwoLines(row["title"].str, row["sub"].str)
                        Spacer(minLength: 6)
                        AsyncButton(L.text("删除")) { await steward.dropKeptSession(row) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint)
                    }
                }
                if let next = read.value?["next"].int {
                    AsyncButton(L.text("显示更多")) { await steward.loadKeptSessions(most: next) }.buttonStyle(.line).controlSize(.small)
                }
            }
        }
        .task(id: Asked(words: steward.stewardPanels.keptWords, count: kept["count"].int, language: L.serverLanguage)) {
            // While the person types, only the last of it is asked.
            if !steward.stewardPanels.keptWords.isEmpty {
                do { try await Task.sleep(for: .milliseconds(250)) } catch { return }
            }
            await steward.loadKeptSessions(most: rows.count)
        }
    }
}
