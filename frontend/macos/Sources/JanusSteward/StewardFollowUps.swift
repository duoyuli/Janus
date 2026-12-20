import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// What the steward puts before the person to act on (docs/domains/20261202-steward.md): the
// follow-ups it found, on a page of their own, each to mark done, take back, delete or pass to a
// team, a digital employee or an Agent once its goal was read, and its suggestions on what the person wrote in the wiki. Every
// word and state is the server's (`followUps`, `brief.send`, `wiki.suggestions`); these only lay
// it out and send what the person does.

/// The follow-ups page: what the server says it is for, the open follow-ups, and those settled
/// in the last 30 days (`followUps.open`, `followUps.settled`), each to mark, take back, delete,
/// pass on or open again.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_follow_ups
struct StewardFollowUpsPage: View {
    let store: AppStore
    let steward: StewardStore
    let followUps: JSON

    var body: some View {
        let open = followUps["open"].array
        let settled = followUps["settled"].array
        PageHeader(title: L.text("跟进"), subtitle: followUps["note"].str)
        SectionTitle(title: L.text("要跟进的"), count: open.isEmpty ? nil : open.count)
        Card {
            if open.isEmpty {
                Text(L.text("没有要跟进的事")).foregroundStyle(.secondary)
            }
            rows(open)
        }
        if !settled.isEmpty {
            SectionTitle(title: L.text("处理过的"), count: settled.count, subtitle: L.text("最近 30 天完成、撤销的，和管家关掉的"))
            Card { rows(settled) }
        }
    }

    private func rows(_ list: [JSON]) -> some View {
        ForEach(Array(list.enumerated()), id: \.element["id"].str) { i, f in
            if i > 0 { Divider() }
            StewardFollowUpRow(store: store, steward: steward, row: f, followUps: followUps, manage: true)
                .tourSpot(.followUp, store.tourStage, when: f["id"].str == store.tourStage?.followUp)
        }
    }
}

/// The conversation's way to the follow-ups page: the server's line (how many are open, how many
/// overdue), red while one is overdue.
struct StewardFollowUpsButton: View {
    let store: AppStore
    let followUps: JSON

    var body: some View {
        Button { store.stewardPage = .followUps } label: {
            Label(followUps["line"].str, systemImage: "checklist")
                .foregroundStyle(followUps["overdue"].truthy ? Tone.red.color : .secondary)
        }
        .buttonStyle(.borderless)
        .font(.callout)
        .help(L.text("打开跟进页"))
    }
}

/// One follow-up: what it is, when it is due (red once overdue), the wiki page it hangs on, and
/// once sent whom it went to and how that run or chat stands, with a way to it; until then a way
/// to pass it on. On the
/// follow-ups page (`manage`) an open one is marked done by its checkbox, taken back (not one to
/// follow up) or deleted; a settled one says how it was settled and opens again.
struct StewardFollowUpRow: View {
    let store: AppStore
    let steward: StewardStore
    /// A row of `followUps.open`, `followUps.settled` or `brief.send`.
    let row: JSON
    /// The follow-ups page's view: where one can go (`sendTo`, `chat`).
    let followUps: JSON
    var manage = false

    var body: some View {
        let id = row["id"].str
        let state = FollowUpState.of(row)
        let open = state == .open
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if manage {
                if open || state == .done {
                    Toggle(L.text("完成"), isOn: Binding(get: { state == .done }, set: { on in Task { await steward.markFollowUp(id, on ? .done : .open) } }))
                        .toggleStyle(.checkbox).labelsHidden()
                        .help(open ? L.text("做完了") : L.text("重新打开"))
                } else {
                    Image(systemName: state == .dismissed ? "arrow.uturn.backward" : "xmark.circle")
                        .font(.caption).foregroundStyle(.secondary).frame(width: 14).accessibilityHidden(true)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(row["text"].str).strikethrough(state == .done).foregroundStyle(open ? .primary : .secondary)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                HStack(spacing: 8) {
                    // Who noted it, for one Janus did.
                    if let source = row["sourceLabel"].string {
                        Text(source).foregroundStyle(.secondary)
                    }
                    if let due = row["due"].string {
                        Text(due).foregroundStyle(row["overdue"].truthy ? Tone.red.color : .secondary)
                    }
                    if let page = row["page"].string {
                        StewardPageLink(steward: steward, name: page)
                    }
                    let sent = row["sent"]
                    if sent.exists {
                        Text(verbatim: "\(sent["to"].str) · \(sent["line"].str)").foregroundStyle(.secondary)
                        Button(sent["open"].str) {
                            if let solo = sent["solo"].string { store.open(.solo(solo)) } else { store.open(.run(sent["run"].str)) }
                        }
                        .buttonStyle(.link)
                    }
                }
                .font(.caption)
                // How it was settled, in the server's words.
                if let closed = row["closed"].string {
                    Text(closed).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            if row["sendable"].truthy {
                StewardSendButton(steward: steward, row: row, followUps: followUps)
                    .tourSpot(.followUpSend, store.tourStage, when: manage && id == store.tourStage?.followUp)
            }
            if manage {
                if open {
                    Button(L.text(key: "撤销（跟进）", "撤销")) { Task { await steward.markFollowUp(id, .dismissed) } }
                        .controlSize(.small)
                        .help(L.text("这不是要跟进的事：管家以后不会再记它"))
                } else if state != .done {
                    Button(L.text("重新打开")) { Task { await steward.markFollowUp(id, .open) } }
                        .controlSize(.small)
                }
                IconButton(symbol: "xmark", label: L.text("删掉这条跟进"), size: 9, help: L.text("删掉：不再列出，管家以后也不会再记它")) {
                    Task { await steward.dropFollowUp(id) }
                }
            }
        }
    }
}

/// Passing a follow-up on: in one click to whom the server suggests (`suggest`, a digital employee
/// in a chat) or else the team the steward named, or from a menu to any team or to a chat (with
/// the suggested employee, else the Agent of the person's last chat, in a new empty folder, both
/// changed on the sheet). Either opens its goal first (`StewardFollowUpSendSheet`).
struct StewardSendButton: View {
    let steward: StewardStore
    let row: JSON
    let followUps: JSON

    var body: some View {
        let team = row["team"]
        let teams = followUps["sendTo"].array
        let suggest = row["suggest"]
        HStack(spacing: 6) {
            if let employee = suggest["employee"].string {
                Button(suggest["label"].str) { steward.prepareFollowUpSend(row, to: .chat(project: "", with: .employee(employee))) }
                    .buttonStyle(.primary).controlSize(.small)
                    .help(L.text("先看一眼要交出的目标，再开始对话"))
            } else if team["id"].string != nil {
                Button(L.text("派给 \(team["name"].str)")) { steward.prepareFollowUpSend(row, to: .team(id: team["id"].str, name: team["name"].str)) }
                    .buttonStyle(.primary).controlSize(.small)
                    .help(L.text("先看一眼要派的目标，再派出"))
            }
            Menu(L.text("交给…")) {
                if !teams.isEmpty {
                    Section(L.text("团队")) {
                        ForEach(teams, id: \.["id"].str) { w in
                            Button(w["name"].str) { steward.prepareFollowUpSend(row, to: .team(id: w["id"].str, name: w["name"].str)) }
                        }
                    }
                }
                Button(L.text("数字员工或 Agent…")) {
                    let with = suggest.exists ? suggest : followUps["chat"]["with"]
                    let who = with["employee"].string.map(ChatWith.employee) ?? with["agent"].string.map(ChatWith.agent) ?? .none
                    steward.prepareFollowUpSend(row, to: .chat(project: "", with: who))
                }
            }
            .controlSize(.small).fixedSize()
            .help(L.text("交给一个团队，或开一个和数字员工或 Agent 的对话；先看一眼目标再交出"))
        }
    }
}

/// The goal of a follow-up about to go, written by Janus from the follow-up and its background, to
/// read and edit; for a chat also where it works and who it is with. The primary button sends it
/// as it stands, Cancel (Esc) leaves it.
package struct StewardFollowUpSendSheet: View {
    let store: AppStore
    let steward: StewardStore
    @Local private var busy = false

    package init(store: AppStore, steward: StewardStore) {
        self.store = store
        self.steward = steward
    }

    package var body: some View {
        let goal = Binding(get: { steward.stewardSend?.goal ?? "" }, set: { steward.stewardSend?.goal = $0 })
        let to = steward.stewardSend?.to
        let chatGoesNowhere = if case .chat(_, .none) = to { true } else { false }
        let toTeam = if case .team = to { true } else { false }
        let title: String = switch to {
        case .team(_, let name): L.text("派给「\(name)」团队")
        default: L.text("开始对话")
        }
        SheetLayout(title: title, subtitle: L.text("要交出的目标，可以先改一下再交出"), scrolls: false) {
            VStack(alignment: .leading, spacing: 10) {
                if case .chat(let project, let with) = to {
                    let chat = followUps["chat"]
                    StewardChatPlace(
                        store: store,
                        project: Binding(get: { project }, set: { steward.stewardSend?.to = .chat(project: $0, with: with) }),
                        with: Binding(get: { with }, set: { steward.stewardSend?.to = .chat(project: project, with: $0) }),
                        offered: chat["projects"].array, ownFolder: chat["ownFolder"].str)
                }
                TextArea(text: goal, minHeight: 220, label: L.text("目标"))
            }
        } footer: {
            SheetActions(primary: toTeam ? L.text("派出") : L.text("开始对话"), busy: busy,
                         disabled: goal.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || chatGoesNowhere) {
                $busy.run { await steward.confirmFollowUpSend() }
            }
        }
        .frame(minWidth: 520, idealWidth: 560, minHeight: 340, idealHeight: 440)
    }

    /// The follow-ups page's view, for what a chat offers.
    private var followUps: JSON { steward.view?["followUps"] ?? .null }
}

/// A suggestion of the steward's on what the person wrote: what it would do, the page (a way to
/// it), what is there now and what it would be, and why; taken (「采纳」) or let go (「不用」).
struct StewardSuggestionRow: View {
    let steward: StewardStore
    let suggestion: JSON
    /// Off on the page itself.
    var showPage = true
    @Local private var busy = false

    var body: some View {
        let id = suggestion["id"].str
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(suggestion["line"].str).fontWeight(.semibold)
                if showPage { StewardPageLink(steward: steward, name: suggestion["page"].str).font(.caption) }
                Spacer(minLength: 8)
                Button(L.text("不用")) { answer(id, adopt: false) }.controlSize(.small).disabled(busy)
                Button(L.text("采纳")) { answer(id, adopt: true) }.buttonStyle(.primary).controlSize(.small).disabled(busy)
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

    private func answer(_ id: String, adopt: Bool) {
        $busy.run {
            await steward.answerSuggestion(id, adopt: adopt)
        }
    }
}

/// A wiki page named where something hangs on it: a link that opens it on the backstage page.
struct StewardPageLink: View {
    let steward: StewardStore
    let name: String

    var body: some View {
        // A page named by its path (a suggestion's) shows its title.
        Button { Task { await steward.openWikiPage(name) } } label: {
            Label(name.split(separator: "/").last.map(String.init) ?? name, systemImage: "book.closed")
        }
        .buttonStyle(.link)
        .help(L.text("打开 Wiki 里的这一页"))
    }
}
