import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

// Handing work off: a goal the steward drafted, to send from the conversation, and a follow-up
// passed on from its row. Both say what is to be done, in which project and who does it. A draft in a
// project is for its 接口人 and in none for an Agent, as the server has it; a follow-up, which the
// person sends themselves, goes to anyone.

/// A goal the steward drafted, waiting in the conversation for the person's go: what it is, a
/// sentence that says where (changed in place) and who, and the person's own words, which go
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
            Text(verbatim: [L.text("草稿 #\(draft["code"].str)"), draft["at"].str, draft["hint"].str].filter { !$0.isEmpty }.joined(separator: L.text("，")))
                .font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            if editing {
                TextArea(text: Binding(get: { choice.goal }, set: { g in steward.changeDraft(draft) { $0.goal = g } }), minHeight: 72, maxHeight: 220, label: L.text("要做的事"))
            } else {
                goal(choice.goal)
            }
            sentence(choice).font(.heading.weight(.regular)).padding(.vertical, 2)
            if choice.project != nil, let problem = steward.liaisonProblem {
                Text(problem).font(.note).foregroundStyle(Color.you).selectable().fixedSize(horizontal: false, vertical: true)
            }
            Labelled(rows: [(L.text("你的原话"), draft["words"].str), (L.text("管家补充"), draft["context"].str)].filter { !$0.1.isEmpty })
            HStack(spacing: 8) {
                Button(L.text("派出")) { $busy.run { await steward.dispatchStewardDraft(id) } }.buttonStyle(.primary).disabled(empty)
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

    /// The goal in full: under its title (the server's) when the steward wrote more than that.
    @ViewBuilder private func goal(_ text: String) -> some View {
        if text == draft["goal"].str, text != draft["title"].str {
            Text(draft["title"].str).font(.heading).fixedSize(horizontal: false, vertical: true)
            Text(text).selectable().fixedSize(horizontal: false, vertical: true)
        } else {
            Text(text).font(.heading).selectable().fixedSize(horizontal: false, vertical: true)
        }
    }

    private func sentence(_ choice: DraftChoice) -> some View {
        let who = choice.who.map(store.name) ?? draft["whoName"].str
        let place = choice.project.map { store.project($0)?.name ?? draft["projectName"].str } ?? steward.view?["projects"]["temporary"].str ?? ""
        // The names' places in the sentence, which differ by language.
        let project = "\u{FFFC}", person = "\u{FFFD}"
        let line = choice.project != nil ? L.text("在 \(project) 里，交给 \(person)") : L.text("开一个 \(project)，和 \(person) 聊")
        return FlowLayout(spacing: 6, lines: 6) {
            ForEach(Array(pieces(line).enumerated()), id: \.offset) { _, piece in
                switch piece {
                case project:
                    NameToken(name: place, label: L.text("在哪里：\(place)")) { placing = true } lead: { EmptyView() }
                        .picker(isPresented: $placing, width: 290) {
                            ProjectList(store: store, steward: steward, project: choice.project) { p in
                                placing = false
                                steward.changeDraft(draft) {
                                    $0.who = steward.whoIn(p, was: $0.who)
                                    $0.project = p
                                }
                            }
                        }
                case person where choice.project != nil:
                    HStack(spacing: 6) {
                        Faces(choice.who.map(store.people) ?? [], size: 18, most: 4)
                        Text(who).fontWeight(.semibold).lineLimit(1)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(L.text("谁来做：\(who)"))
                case person:
                    NameToken(name: who, label: L.text("谁来做：\(who)")) { picking = true } lead: { Faces(choice.who.map(store.people) ?? [], size: 18, most: 4) }
                        .picker(isPresented: $picking, width: 330) {
                            AgentList(store: store, agent: choice.who?.one?.id) { a in
                                picking = false
                                steward.changeDraft(draft) { $0.who = .one(.agent(a)) }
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
