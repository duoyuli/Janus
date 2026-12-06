import SwiftUI

// What the steward puts before the person to act on (docs/domains/20261202-steward.md): the
// follow-ups it found, each to pass to a team once its goal was read, and its suggestions on what
// the person wrote in the wiki. Every word and state is the server's (`today.followUps`,
// `brief.send`, `wiki.suggestions`); these only lay it out and send what the person does.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward

/// One follow-up: what it is, when it is due (red once overdue), the wiki page it hangs on, and
/// once sent the run's state with a way to it; until then a way to send it to a team. In the
/// conversation's list (`manage`) it can also be ticked off and deleted.
struct StewardFollowUpRow: View {
    let store: AppStore
    /// A row of `today.followUps` or `brief.send`.
    let row: JSON
    /// The teams it can go to (`today.sendTo`), when the steward did not name one.
    let sendTo: [JSON]
    var manage = false

    var body: some View {
        let done = row["done"].truthy
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if manage {
                Toggle(L.text("做完了"), isOn: Binding(get: { done }, set: { on in Task { await store.tickFollowUp(row["id"].str, done: on) } }))
                    .toggleStyle(.checkbox).labelsHidden()
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(row["text"].str).strikethrough(done).foregroundStyle(done ? .secondary : .primary)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                HStack(spacing: 8) {
                    if let due = row["due"].string {
                        Text(due).foregroundStyle(row["overdue"].truthy ? Tone.red.color : .secondary)
                    }
                    if let page = row["page"].string {
                        StewardPageLink(store: store, name: page)
                    }
                    if let run = row["run"]["id"].string {
                        Text(row["run"]["line"].str).foregroundStyle(.secondary)
                        Button(L.text("看任务")) { store.open(.run(run)) }.buttonStyle(.link)
                    }
                }
                .font(.caption)
                // Closed by the steward, with what it rests on (the server's words).
                if let closed = row["closed"].string {
                    Text(closed).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            if row["sendable"].truthy {
                StewardSendButton(store: store, row: row, sendTo: sendTo)
            }
            if manage {
                IconButton(symbol: "xmark", label: L.text("删掉这条跟进"), size: 9, color: .secondary) {
                    Task { await store.dropFollowUp(row["id"].str) }
                }
            }
        }
    }
}

/// Passing a follow-up to a team: to the team the steward named, or one picked from the teams
/// it can go to. Either opens its goal first (`StewardFollowUpSendSheet`).
struct StewardSendButton: View {
    let store: AppStore
    let row: JSON
    let sendTo: [JSON]

    var body: some View {
        let team = row["team"]
        if team["id"].string != nil {
            Button(L.text("派给 \(team["name"].str)")) { store.prepareFollowUpSend(row, team: team) }
                .buttonStyle(.primary).controlSize(.small)
                .help(L.text("先看一眼要派的目标，再派出"))
        } else {
            Menu(L.text("派给团队…")) {
                ForEach(sendTo, id: \.["id"].str) { w in
                    Button(w["name"].str) { store.prepareFollowUpSend(row, team: w) }
                }
            }
            .controlSize(.small).fixedSize()
            .disabled(sendTo.isEmpty)
            .help(sendTo.isEmpty ? L.text("还没有可以派的团队") : L.text("先看一眼要派的目标，再派出"))
        }
    }
}

/// The goal of a follow-up about to go to a team, written by Janus from the follow-up and its
/// background, to read and edit; 「派出」 sends it as it stands, Cancel (Esc) leaves it.
struct StewardFollowUpSendSheet: View {
    let store: AppStore
    @Local private var busy = false

    var body: some View {
        let goal = Binding(get: { store.stewardSend?.goal ?? "" }, set: { store.stewardSend?.goal = $0 })
        SheetLayout(title: L.text("派给「\(store.stewardSend?.teamName ?? "")」团队"), subtitle: L.text("要派的目标，可以先改一下再派出"), scrolls: false) {
            TextArea(text: goal, minHeight: 220, label: L.text("目标"))
        } footer: {
            SheetActions(primary: L.text("派出"), busy: busy, disabled: goal.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) {
                Task { busy = true; await store.confirmFollowUpSend(); busy = false }
            }
        }
        .frame(minWidth: 520, idealWidth: 560, minHeight: 340, idealHeight: 420)
    }
}

/// A suggestion of the steward's on what the person wrote: what it would do, the page (a way to
/// it), what is there now and what it would be, and why; taken (「采纳」) or let go (「不用」).
struct StewardSuggestionRow: View {
    let store: AppStore
    let suggestion: JSON
    /// Off on the page itself.
    var showPage = true
    @Local private var busy = false

    var body: some View {
        let id = suggestion["id"].str
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(suggestion["line"].str).fontWeight(.semibold)
                if showPage { StewardPageLink(store: store, name: suggestion["page"].str).font(.caption) }
                Spacer(minLength: 8)
                Button(L.text("不用")) { answer(id, accept: false) }.controlSize(.small).disabled(busy)
                Button(L.text("采纳")) { answer(id, accept: true) }.buttonStyle(.primary).controlSize(.small).disabled(busy)
            }
            if !suggestion["was"].str.isEmpty {
                Text(suggestion["was"].str).strikethrough().foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
            if !suggestion["text"].str.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Image(systemName: "arrow.turn.down.right").font(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
                    Text(suggestion["text"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                }
            }
            if !suggestion["why"].str.isEmpty {
                Text(suggestion["why"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func answer(_ id: String, accept: Bool) {
        busy = true
        Task {
            await store.answerSuggestion(id, accept: accept)
            busy = false
        }
    }
}

/// A wiki page named where something hangs on it: a link that opens it on the context page.
struct StewardPageLink: View {
    let store: AppStore
    let name: String

    var body: some View {
        // A page named by its path (a suggestion's) shows its title.
        Button { Task { await store.openWikiPage(name) } } label: {
            Label(name.split(separator: "/").last.map(String.init) ?? name, systemImage: "book.closed")
        }
        .buttonStyle(.link)
        .help(L.text("打开 Wiki 里的这一页"))
    }
}
