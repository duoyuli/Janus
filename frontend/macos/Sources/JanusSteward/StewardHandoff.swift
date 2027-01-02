import JanusBase
import JanusDesign
import JanusPeople
import JanusSession
import JanusState
import JanusWire
import SwiftUI

// Handing work off: a goal the steward drafted, to send from the conversation, and a follow-up
// passed on from its row. Both say what is to be done, in which project and who does it. A draft goes to
// whom the person named, else to the project's 项目主控; a follow-up, which the person sends themselves, goes
// to anyone.

/// A goal the steward drafted, waiting in the conversation for the person's go: what it is, a
/// sentence that says whom it goes to and where, and the person's own words, which go
/// with it as they are.
struct DraftCard: View {
    let store: AppStore
    let steward: StewardStore
    let draft: JSON
    /// The person was just taken here.
    let sought: Bool
    @Local private var placing = false
    @Local private var picking = false
    @Local private var busy = false

    var body: some View {
        let id = draft["id"].str
        let choice = steward.draftChoice(draft)
        let editing = steward.stewardPanels.goalsOpen.contains(id)
        let empty = choice.goal.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        VStack(alignment: .leading, spacing: 8) {
            Text(verbatim: [L.text("草稿 \(draft["code"].str)"), draft["at"].str, draft["hint"].str].filter { !$0.isEmpty }.joined(separator: L.text("，")))
                .font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            if editing {
                TextArea(text: Binding(get: { choice.goal }, set: { g in steward.changeDraft(draft) { $0.goal = g } }), minHeight: 72, maxHeight: 220, label: L.text("要做的事"))
            } else {
                goal(choice.goal)
            }
            sentence(choice).font(.heading.weight(.regular)).padding(.vertical, 2)
            if let note = steward.draftNote(draft) {
                Text(verbatim: note.text).font(.note).foregroundStyle(note.waits ? Color.you : .faint).selectable().fixedSize(horizontal: false, vertical: true)
            }
            if let files = draft["files"].string { Text(verbatim: files).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true) }
            if !draft["words"].str.isEmpty { Labelled(rows: [(L.text("你的原话"), draft["words"].str)]) }
            FlowLayout(spacing: 8) {
                Button(L.text("派出")) { $busy.run { await steward.dispatchStewardDraft(id) } }.buttonStyle(.primary).disabled(empty || choice.who == nil)
                Button(editing ? L.text("改好了") : L.text("改目标")) {
                    if editing { steward.stewardPanels.goalsOpen.remove(id) } else { steward.stewardPanels.goalsOpen.insert(id) }
                }
                .buttonStyle(.line).disabled(empty)
                Button(L.text("不用了")) { $busy.run { await steward.declineStewardDraft(id) } }.buttonStyle(.line)
            }
            .padding(.top, 6)
            .disabled(busy)
        }
        .padding(.horizontal, 18).padding(.vertical, 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.box))
        .overlay(RoundedRectangle(cornerRadius: Radius.box).strokeBorder(Color.ink, lineWidth: 2).opacity(sought ? 1 : 0))
        .accessibilityElement(children: .contain)
    }

    /// The goal in full: under its title (the server's) when the steward wrote more than that, which its first
    /// line mostly is.
    @ViewBuilder private func goal(_ text: String) -> some View {
        if text == draft["goal"].str, text != draft["title"].str {
            let title = draft["title"].str
            let below = text.hasPrefix(title + "\n") ? text.dropFirst(title.count).trimmingCharacters(in: .whitespacesAndNewlines) : text
            Text(title).font(.heading).fixedSize(horizontal: false, vertical: true)
            Text(below).selectable().fixedSize(horizontal: false, vertical: true)
        } else {
            Text(text).font(.heading).selectable().fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Whom it goes to and where, both to change where they stand: 「交给 ledger 的 项目主控」, 「在 ledger 里交给
    /// Codex」, 「和 Codex 的 临时对话」. 项目主控 comes with the project.
    private func sentence(_ choice: DraftChoice) -> some View {
        let projectHub = steward.toProjectHub(choice)
        let who = choice.who.map(store.name) ?? (choice.project == draft["project"].string ? draft["whoName"].str : L.text("选一个"))
        let place = steward.draftPlace(draft)
        // The names' places in the sentence, which differ by language.
        let project = "\u{FFFC}", person = "\u{FFFD}"
        let line = steward.sentence(choice, place: project, who: person)
        return FlowLayout(spacing: 6, lines: 6) {
            ForEach(Array(pieces(line).enumerated()), id: \.offset) { _, piece in
                switch piece {
                case project:
                    NameToken(name: place, label: L.text("在哪里：\(place)")) { placing = true } lead: { EmptyView() }
                        .picker(isPresented: $placing, width: 290) {
                            ProjectList(store: store, steward: steward, project: choice.project) { p in
                                placing = false
                                steward.moveDraft(draft, to: p)
                            }
                        }
                case person where projectHub:
                    HStack(spacing: 6) {
                        Faces(choice.who.map(store.people) ?? [], size: 18, most: 4)
                        Text(who).fontWeight(.semibold).lineLimit(1)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(L.text("谁来做：\(who)"))
                case person:
                    NameToken(name: who, label: L.text("谁来做：\(who)")) { picking = true } lead: { Faces(choice.who.map(store.people) ?? [], size: 18, most: 4) }
                        .picker(isPresented: $picking, width: 330) {
                            DoerList(store: store, who: choice.who, teams: choice.project != nil) { w in
                                picking = false
                                steward.changeDraft(draft) { $0.who = w }
                            }
                        }
                default: Text(piece)
                }
            }
        }
    }

    /// `line` cut at the places of the names.
    private func pieces(_ line: String) -> [String] {
        line.reduce(into: [""]) { parts, c in
            if c == "\u{FFFC}" || c == "\u{FFFD}" { parts += [String(c), ""] } else { parts[parts.count - 1].append(c) }
        }
        .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }
}

/// Who can be named for a draft: a team where there is a project for it to work in, or an Agent.
private struct DoerList: View {
    let store: AppStore
    let who: Who?
    let teams: Bool
    let pick: (Who) -> Void

    var body: some View {
        if teams, !store.presets.isEmpty {
            PickSection(L.text("团队"))
            ForEach(store.presets) { p in
                PickRow(title: p.name, detail: p.line, on: who == .preset(p.id)) { pick(.preset(p.id)) } lead: {
                    Faces(p.crew.people.map { store.person($0.who) }, size: 20, most: 3)
                }
            }
            PickDivider()
        }
        AgentList(store: store, agent: who?.one?.id) { pick(.one(.agent($0))) }
    }
}

/// A draft the person let go, where it was: it can still be sent for.
struct DeclinedDraft: View {
    let steward: StewardStore
    let id: String
    let title: String
    @Local private var probe = UUID()

    var body: some View {
        HStack(spacing: 6) {
            Text(verbatim: L.text("没有派出「\(title)」")).lineLimit(1)
            Text(verbatim: "·")
            AsyncButton(L.text("还是要做"), action: again).buttonStyle(.textLink).foregroundStyle(Color.dim).fixedSize()
                .probedButton(L.text("还是要做"), id: probe) { Task { await again() } }
        }
        .font(.note).foregroundStyle(Color.faint)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func again() async { await steward.reopenStewardDraft(id) }
}

/// A question, an approval or a form of some work, in the conversation: answered right there while it waits
/// on the person, with the card the work's own page has (`cards`).
struct StewardAsked: View {
    let store: AppStore
    let steward: StewardStore
    let asked: Shown.Asked
    /// The work it is of: what is written on the card, and where the answer goes.
    @Local private var work: RecordModel?

    var body: some View {
        let card = steward.card(of: asked)
        Group {
            if let work, let card {
                RequestCard(run: work, st: work.shown, card: card)
            } else {
                AskedCard(asked: asked, person: asked.face, doors: steward.doors)
            }
        }
        .task(id: card?.key) {
            work?.close()
            work = card?.of.map { RecordModel(id: $0.ref.id, owner: $0.ref.owner, store: store) }
        }
        .onDisappear { work?.close() }
    }
}

extension StewardStore {
    /// What the person answers `asked` with, while it waits for them: the card of that request of that work.
    func card(of asked: Shown.Asked) -> ServedCard? {
        guard asked.you, let view else { return nil }
        let works = asked.from.compactMap { s -> String? in if case .record(let id, _)? = s.open { id } else { nil } }
        return view["cards"].array.lazy.map(ServedCard.init).first { c in
            asked.asks(c) && c.of.map { works.contains($0.ref.id) } == true
        }
    }

    /// Whether the conversation shows work as it stands now: a card of it, or what one asks.
    var showsWork: Bool {
        view?["messages"].array.contains { !$0["dispatched"].array.isEmpty || !$0["acts"].array.isEmpty || !$0["asked"].array.isEmpty } == true
    }

    /// From the steward's conversation: work opens on its own page.
    var doors: WorkDoors {
        WorkDoors(store: root) { [weak self] place in
            if case .record(let id, let owner) = place { self?.root.open(.record(id, owner)) }
        } stop: { [weak self] ref, told in
            guard let self else { return }
            root.stopWork(ref, told: told ?? stewardName) { await self.loadSteward() }
        }
    }
}

/// Where a piece of work is done: one of the projects, or a chat in none. The ones the steward may
/// not start work in are there too, since here the person decides.
struct ProjectList: View {
    let store: AppStore
    let steward: StewardStore
    let project: String?
    let pick: (String?) -> Void

    var body: some View {
        ForEach(store.projects) { p in
            PickRow(title: p.name, detail: L.tilde(p.path), on: p.id == project) { pick(p.id) }
        }
        if !store.projects.isEmpty { PickDivider() }
        PickRow(title: steward.view?["projects"]["temporary"].str ?? "", detail: L.text("不放进任何项目"), on: project == nil) { pick(nil) }
    }
}

/// A follow-up passed on: what is to be done, written by Janus from it and its background, the
/// project and who does it.
package struct StewardFollowUpSendSheet: View {
    let store: AppStore
    let steward: StewardStore
    @Local private var busy = false
    @Local private var placing = false

    package init(store: AppStore, steward: StewardStore) {
        self.store = store
        self.steward = steward
    }

    package var body: some View {
        if let send = steward.stewardSend {
            let place = send.project.map { store.project($0)?.name ?? $0 } ?? steward.view?["projects"]["temporary"].str ?? ""
            SheetLayout(title: L.text("交给谁做"), scrolls: false) {
                VStack(alignment: .leading, spacing: 18) {
                    FormField(L.text("要做的事")) {
                        TextArea(text: Binding(get: { send.goal }, set: { steward.stewardSend?.goal = $0 }), minHeight: 110, label: L.text("要做的事"))
                    }
                    FormField(L.text("在哪个项目")) {
                        Button(place) { placing = true }
                            .buttonStyle(.fieldChoice)
                            .accessibilityLabel(L.text("在哪里：\(place)"))
                            .picker(isPresented: $placing, width: 290) {
                                ProjectList(store: store, steward: steward, project: send.project) { p in
                                    placing = false
                                    steward.stewardSend?.who = steward.whoIn(p, was: send.who)
                                    steward.stewardSend?.project = p
                                }
                            }
                    }
                    FormField(L.text("谁来做")) {
                        WhoField(store: store, who: Binding(get: { send.who }, set: { steward.stewardSend?.who = $0 }), teams: send.project != nil, label: L.text("谁来做"))
                    }
                }
            } footer: {
                SheetActions(primary: L.text("派出"), busy: busy, disabled: !send.ready) {
                    $busy.run { await steward.confirmFollowUpSend() }
                }
            }
            .frame(minWidth: 520, idealWidth: 560, minHeight: 380, idealHeight: 420)
        }
    }
}
