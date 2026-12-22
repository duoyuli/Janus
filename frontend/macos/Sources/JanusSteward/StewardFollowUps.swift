import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// 跟进: the open follow-ups, the due ones first, then those settled in the last 30 days, each as the
/// server gives it (`followUps.open`, `followUps.settled`).
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_follow_ups
struct StewardFollowUps: View {
    let store: AppStore
    let steward: StewardStore
    let followUps: JSON

    var body: some View {
        let open = followUps["open"].array, settled = followUps["settled"].array
        BlockTitle(L.text("要跟进的")) {
            IconButton(symbol: "questionmark.circle", label: L.text("跟进怎么用"), size: 12, help: followUps["note"].str) {}
        }
        .padding(.bottom, 6)
        if open.isEmpty { EmptyNote(followUps["line"].str) }
        ForEach(open, id: \.["id"].str) { FollowUpRow(store: store, steward: steward, row: $0) }
        if !settled.isEmpty {
            BlockTitle(L.text("处理过的")).padding(.top, 26).padding(.bottom, 6)
                .help(L.text("最近 30 天完成、撤销的，和管家关掉的"))
            ForEach(settled, id: \.["id"].str) { FollowUpRow(store: store, steward: steward, row: $0) }
        }
    }
}

/// One follow-up: a box to tick it off, what it is, when it is due (said out once it is late), who
/// noted it and the wiki page it hangs on; until it went out a way to pass it on, after that how that
/// stands and a way to it. A settled one says how it was settled and can be opened again.
struct FollowUpRow: View {
    let store: AppStore
    let steward: StewardStore
    /// A row of `followUps.open`, `followUps.settled` or `brief.send`.
    let row: JSON

    var body: some View {
        let id = row["id"].str
        let state = FollowUpState.of(row)
        let open = state == .open
        Line {
            CheckBox(on: !open, label: open ? L.text("做完了") : L.text("重新打开")) { Task { await steward.markFollowUp(id, open ? .done : .open) } }
        } content: {
            VStack(alignment: .leading, spacing: 1) {
                Text(row["text"].str).strikethrough(state == .done).foregroundStyle(open ? Color.ink : .faint)
                    .selectable().fixedSize(horizontal: false, vertical: true)
                detail
            }
        } trail: {
            if open {
                if row["sent"].exists {
                    Button { store.openHandedOff(row["sent"]) } label: { Text(row["sent"]["line"].str) }
                        .buttonStyle(.textLink).font(.note)
                        .help("\(row["sent"]["open"].str)：\(row["sent"]["to"].str)")
                }
                if row["sendable"].truthy {
                    Button(L.text("交给…")) { steward.prepareFollowUpSend(row) }
                        .buttonStyle(.line).controlSize(.small)
                        .tourSpot(.followUpSend, store.tourStage, when: id == store.tourStage?.followUp)
                }
            }
            MoreMenu {
                if open { Button(L.text("不算跟进，以后不再记")) { Task { await steward.markFollowUp(id, .dismissed) } } }
                Button(L.text("删除")) { Task { await steward.dropFollowUp(id) } }
            }
        }
        .tourSpot(.followUp, store.tourStage, when: id == store.tourStage?.followUp)
    }

    @ViewBuilder private var detail: some View {
        if let closed = row["closed"].string {
            Text(closed).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
        } else {
            let project = row["project"]["name"].string, source = row["sourceLabel"].string
            if row["due"].string != nil || project != nil || source != nil || row["page"].string != nil {
                FlowLayout(spacing: 8, lines: 2) {
                    if let due = row["due"].string { Text(due).foregroundStyle(row["overdue"].truthy ? Color.you : .faint) }
                    if let project { Text(project) }
                    if let source { Text(source) }
                    if let page = row["page"].string { WikiPageLink(steward: steward, name: page) }
                }
                .font(.note).foregroundStyle(Color.faint)
            }
        }
    }
}

/// A suggestion of the steward's on what the person wrote, which it never changes itself: the lines
/// as they are and as they would be, and why; taken (「采纳」) or let go (「不用」).
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_wiki
struct WikiSuggestion: View {
    let steward: StewardStore
    let suggestion: JSON
    /// Off on the page itself.
    var showPage = true

    var body: some View {
        let id = suggestion["id"].str
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(suggestion["line"].str).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                if showPage { WikiPageLink(steward: steward, name: suggestion["page"].str).font(.note) }
            }
            VStack(alignment: .leading, spacing: 0) {
                change("−", suggestion["was"].str, Color.del)
                change("+", suggestion["text"].str, Color.add)
            }
            .clipShape(RoundedRectangle(cornerRadius: Radius.field))
            if !suggestion["why"].str.isEmpty {
                Text(suggestion["why"].str).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                AsyncButton(L.text("采纳")) { await steward.answerSuggestion(id, adopt: true) }.buttonStyle(.primary)
                AsyncButton(L.text("不用")) { await steward.answerSuggestion(id, adopt: false) }.buttonStyle(.fill)
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 16).padding(.vertical, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.youGround, in: RoundedRectangle(cornerRadius: Radius.pane))
    }

    @ViewBuilder private func change(_ sign: String, _ text: String, _ color: Color) -> some View {
        if !text.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(verbatim: sign)
                Text(text).selectable().fixedSize(horizontal: false, vertical: true)
            }
            .font(.note)
            .padding(.horizontal, 10).padding(.vertical, 4)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(color.opacity(0.15))
        }
    }
}

/// A wiki page named where something hangs on it: a link that opens it in the panel.
struct WikiPageLink: View {
    let steward: StewardStore
    let name: String

    var body: some View {
        // A page named by its path (a suggestion's) shows its title.
        Button(name.split(separator: "/").last.map(String.init) ?? name) { Task { await steward.openWikiPage(name) } }
            .buttonStyle(.textLink)
            .help(L.text("打开 Wiki 里的这一页"))
    }
}
