import SwiftUI

// The wiki's Git repository: whether the wiki syncs to one, and how it goes
// (docs/domains/20261206-steward_wiki.md#remote). Every word, tone and choice is the server's
// (`wiki.remote`, the lines of `POST /api/steward/wiki/remote`); this lays them out and sends what
// the person does.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward

/// Under the wiki's header: not connected, one line and a way to connect (an address, tested line
/// by line before it is kept; the form is the store's, `stewardWikiRemote`); connected, how the sync goes with 「立即同步」 and 「断开」 (asked
/// inline), what only the person can decide, and the pages whose both sides were kept for them.
struct StewardWikiRemote: View {
    let store: AppStore
    let remote: JSON
    @Local private var disconnecting = false
    @Local private var syncing = false

    var body: some View {
        if remote["connected"].truthy {
            connected
        } else {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(remote["line"].str).foregroundStyle(.secondary)
                    if store.stewardWikiRemote == nil {
                        Button(remote["action"].str) { store.stewardWikiRemote = WikiRemoteForm() }
                            .buttonStyle(.link)
                    }
                }
                .font(.caption)
                if let f = store.stewardWikiRemote { form(f) }
            }
        }
    }

    private func form(_ f: WikiRemoteForm) -> some View {
        let url = Binding(get: { store.stewardWikiRemote?.url ?? "" }, set: { store.stewardWikiRemote?.url = $0 })
        let test = { Task { await store.testWikiRemote() } }
        return Card(padding: 12, spacing: 10) {
            Text(remote["note"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                TextField(remote["placeholder"].str, text: url)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .onSubmit { _ = test() }
                    .accessibilityLabel(remote["action"].str)
                if f.testing { ProgressView().controlSize(.small) }
                Button(remote["test"].str) { _ = test() }.buttonStyle(.primary)
                    .disabled(f.testing || f.url.trimmingCharacters(in: .whitespaces).isEmpty)
                Button(L.text("取消")) { store.stewardWikiRemote = nil }
                    .disabled(f.testing)
            }
            if !f.checks.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(f.checks.enumerated()), id: \.offset) { _, c in checkRow(c) }
                }
            }
        }
    }

    private func checkRow(_ c: JSON) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Circle().fill((Tone(rawValue: c["tone"].str) ?? .gray).color).frame(width: 7, height: 7).accessibilityHidden(true)
            Text(c["line"].str)
            if !c["detail"].str.isEmpty {
                Text(c["detail"].str).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
        }
        .font(.callout)
        .accessibilityElement(children: .combine)
    }

    private var connected: some View {
        let tone = Tone(rawValue: remote["tone"].str) ?? .gray
        return VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Circle().fill(tone.color).frame(width: 7, height: 7).accessibilityHidden(true)
                Text(remote["line"].str).foregroundStyle(tone == .red ? tone.color : .secondary)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                Spacer(minLength: 8)
                if syncing { ProgressView().controlSize(.mini) }
                Button(remote["sync"].str) {
                    syncing = true
                    Task {
                        await store.syncWikiNow()
                        syncing = false
                    }
                }
                .buttonStyle(.link)
                .disabled(syncing || remote["ask"] != .null)
                Button(remote["disconnect"].str) { disconnecting = true }.buttonStyle(.link)
            }
            .font(.caption)
            if let p = Problem(remote["problem"]) {
                ProblemNote(problem: p, store: store) { await store.syncWikiNow() }
            } else if !remote["detail"].str.isEmpty {
                Text(remote["detail"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if disconnecting {
                Note(text: remote["disconnectNote"].str) {
                    Button(L.text("取消")) { disconnecting = false }
                    Button(remote["disconnect"].str) {
                        disconnecting = false
                        Task { await store.disconnectWikiRemote() }
                    }
                    .buttonStyle(.primary)
                }
            }
            if remote["ask"] != .null {
                Note(text: remote["ask"]["line"].str, tone: .amber) {
                    ForEach(remote["ask"]["choices"].array, id: \.["choice"].str) { c in
                        Button(c["label"].str) { Task { await store.answerWikiRemote(c["choice"].str) } }
                    }
                }
            }
            ForEach(remote["tidy"].strings, id: \.self) { line in
                Note(text: line, tone: .amber)
            }
        }
    }
}
