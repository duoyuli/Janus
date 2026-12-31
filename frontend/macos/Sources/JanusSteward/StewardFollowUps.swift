import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// 跟进: the open follow-ups, the due ones first, then those settled in the last 30 days, each as the
/// server gives it (`followUps.open`, `followUps.settled`). 「选择」 turns the rows into ones to pick,
/// to ignore or delete together (`PickBar`).
struct StewardFollowUps: View {
    let store: AppStore
    let steward: StewardStore
    let followUps: JSON
    @Local private var pickId = UUID()

    var body: some View {
        let open = followUps["open"].array, settled = followUps["settled"].array
        let picks = steward.stewardPanels.picking
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("要跟进的")) {
                IconButton(symbol: "questionmark.circle", label: L.text("跟进怎么用"), size: .regular, help: followUps["note"].str) {}
                if picks == nil {
                    if !open.isEmpty || !settled.isEmpty {
                        Button(L.text("选择"), action: pick).buttonStyle(.line).controlSize(.small)
                            .help(L.text("选几条，一起忽略或删除"))
                            .probedButton(L.text("选择"), id: pickId, action: pick)
                    }
                } else if !open.isEmpty {
                    PickAll(steward: steward, part: open.map(\.["id"].str))
                }
            }
            .padding(.bottom, 6)
            if open.isEmpty { EmptyNote(followUps["line"].str) }
            rows(open, picks)
            if !settled.isEmpty {
                BlockTitle(L.text("处理过的")) {
                    if picks != nil { PickAll(steward: steward, part: settled.map(\.["id"].str)) }
                }
                .padding(.top, 26).padding(.bottom, 6)
                .help(L.text("最近 30 天完成、忽略的，和管家关掉的"))
                rows(settled, picks)
            }
        }
        .onDisappear { steward.stewardPanels.picking = nil }
    }

    private func rows(_ rows: [JSON], _ picks: FollowUpPicks?) -> some View {
        ForEach(rows, id: \.["id"].str) { row in
            if let picks {
                PickableFollowUp(row: row, on: picks.ids.contains(row["id"].str)) { steward.turnFollowUp(row["id"].str, range: $0) }
            } else {
                FollowUpRow(store: store, steward: steward, row: row)
            }
        }
    }

    private func pick() {
        steward.stewardPanels.picking = FollowUpPicks()
        // ⌘A is for the rows now, not for the box the cursor was in.
        NSApp.keyWindow?.makeFirstResponder(nil)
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
            FollowUpWords(row: row, steward: steward)
        } trail: {
            if open {
                if row["sent"].exists {
                    Button { store.openHandedOff(row["sent"]) } label: { Text(row["sent"]["line"].str) }
                        .buttonStyle(.textLink).font(.note)
                        .help(L.text("\(row["sent"]["open"].str)：\(row["sent"]["to"].str)"))
                }
                if row["sendable"].truthy {
                    Button(L.text("交给…")) { steward.prepareFollowUpSend(row) }
                        .buttonStyle(.line).controlSize(.small)
                        .tourSpot(.followUpSend, store.tourStage, when: id == store.tourStage?.followUp)
                }
            }
            MoreMenu {
                if open { Button(L.text("忽略")) { Task { await steward.settleFollowUps([row], as: .dismissed) } } }
                Button(L.text("删除")) { Task { await steward.settleFollowUps([row], as: .deleted) } }
            }
        }
        .tourSpot(.followUp, store.tourStage, when: id == store.tourStage?.followUp)
    }
}

/// What a follow-up is, over how it was settled or when it is due, its project, who noted it and its page.
struct FollowUpWords: View {
    let row: JSON
    /// Whose wiki the page is opened in; nil where nothing in the row can be pressed or selected.
    var steward: StewardStore?
    /// It is on the ground of what is picked.
    var lit = false

    var body: some View {
        let state = FollowUpState.of(row)
        let words = Text(row["text"].str).strikethrough(state == .done).foregroundStyle(state == .open ? Color.ink : .faint(on: lit))
        VStack(alignment: .leading, spacing: 1) {
            Group { if steward == nil { words } else { words.selectable() } }.fixedSize(horizontal: false, vertical: true)
            detail
        }
    }

    @ViewBuilder private var detail: some View {
        if let closed = row["closed"].string {
            Text(closed).font(.note).foregroundStyle(Color.faint(on: lit)).fixedSize(horizontal: false, vertical: true)
        } else {
            let project = row["project"]["name"].string, source = row["sourceLabel"].string
            if row["due"].string != nil || project != nil || source != nil || row["page"].string != nil {
                FlowLayout(spacing: 8, lines: 2) {
                    if let due = row["due"].string { Text(due).foregroundStyle(row["overdue"].truthy ? Color.you : .faint(on: lit)) }
                    if let project { Text(project) }
                    if let source { Text(source) }
                    if let page = row["page"].string {
                        if let steward { WikiPageLink(steward: steward, name: page) } else { Text(WikiPageLink.title(page)) }
                    }
                }
                .font(.note).foregroundStyle(Color.faint(on: lit))
            }
        }
    }
}

/// A suggestion of the steward's on what the person wrote, which it never changes itself: the lines
/// as they are and as they would be, and why; taken (「采纳」) or let go (「不用」).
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
        Button(Self.title(name)) { Task { await steward.openWikiPage(name) } }
            .buttonStyle(.textLink)
            .help(L.text("打开 Wiki 里的这一页"))
    }

    /// A page named by its path (a suggestion's) shows its title.
    static func title(_ name: String) -> String { name.split(separator: "/").last.map(String.init) ?? name }
}
