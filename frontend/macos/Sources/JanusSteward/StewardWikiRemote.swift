import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// The wiki's Git repository: whether the wiki syncs to one, and how it goes
// (docs/domains/20261206-steward_wiki.md#remote). Every word, tone and choice is the server's
// (`wiki.remote`, the lines of `POST /api/steward/wiki/remote`); these lay them out and send what
// the person does.

/// In the steward's settings: not connected, what it is for and a way to connect (an address, tested
/// line by line before it is kept; the form is the store's, `stewardWikiRemote`); connected, how
/// the sync goes, with a way to sync now and to disconnect.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_wiki
struct StewardWikiRemote: View {
    let store: AppStore
    let steward: StewardStore
    let remote: JSON

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 20) {
                TwoLines(L.text("同步到 Git 仓库"), remote["line"].str)
                Spacer(minLength: 0)
                if remote["connected"].truthy {
                    HStack(spacing: 8) {
                        AsyncButton(remote["sync"].str) { await steward.syncWikiNow() }.disabled(!remote["ask"].isNull)
                        Button(remote["disconnect"].str) { disconnect() }
                    }
                    .buttonStyle(.line).controlSize(.small)
                } else if steward.stewardWikiRemote == nil {
                    Button(remote["action"].str) { steward.stewardWikiRemote = WikiRemoteForm() }.buttonStyle(.line).controlSize(.small)
                }
            }
            if remote["connected"].truthy {
                if !remote["detail"].str.isEmpty, Problem(remote["problem"]) == nil {
                    Text(remote["detail"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                }
                WikiSyncNotes(store: store, steward: steward, remote: remote)
            } else if let f = steward.stewardWikiRemote {
                form(f)
            }
        }
        .settingLine()
    }

    private func disconnect() {
        guard confirm(L.text("不再同步 Wiki？"), remote["disconnectNote"].str, ok: remote["disconnect"].str) else { return }
        Task { await steward.disconnectWikiRemote() }
    }

    private func form(_ f: WikiRemoteForm) -> some View {
        let url = Binding(get: { steward.stewardWikiRemote?.url ?? "" }, set: { steward.stewardWikiRemote?.url = $0 })
        return VStack(alignment: .leading, spacing: 10) {
            Text(remote["note"].str).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                TextField(remote["placeholder"].str, text: url)
                    .font(.mono)
                    .field()
                    .onSubmit { Task { await steward.testWikiRemote() } }
                    .accessibilityLabel(remote["action"].str)
                if f.testing { ProgressView().controlSize(.small) }
                Button(remote["test"].str) { Task { await steward.testWikiRemote() } }.buttonStyle(.primary)
                    .disabled(f.testing || f.url.trimmingCharacters(in: .whitespaces).isEmpty)
                Button(L.text("取消")) { steward.stewardWikiRemote = nil }.disabled(f.testing)
            }
            ForEach(Array(f.checks.enumerated()), id: \.offset) { _, c in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Circle().fill(c.tone().color).frame(width: 7, height: 7).accessibilityHidden(true)
                    TwoLines(c["line"].str, c["detail"].str).selectable()
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// What about the sync needs the person: that it failed, what only they can decide, and the pages
/// whose both sides were kept for them. Nothing while it goes well.
struct WikiSyncNotes: View {
    let store: AppStore
    let steward: StewardStore
    let remote: JSON

    var body: some View {
        let problem = Problem(remote["problem"]), tidy = remote["tidy"].strings
        if problem != nil || !remote["ask"].isNull || !tidy.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                if let problem { ProblemNote(problem: problem, store: store) { await steward.syncWikiNow() } }
                if !remote["ask"].isNull {
                    Note(text: remote["ask"]["line"].str, tone: .amber) {
                        ForEach(remote["ask"]["choices"].array, id: \.["choice"].str) { c in
                            AsyncButton(c["label"].str) { await steward.answerWikiRemote(c["choice"].str) }
                        }
                    }
                }
                ForEach(tidy, id: \.self) { Note(text: $0, tone: .amber) }
            }
            .padding(.bottom, 12)
        }
    }
}
