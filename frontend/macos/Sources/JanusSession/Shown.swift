import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// What was done with the collaboration tools, in the conversation it was done in: a line for something
// done to work that is there already, a card for a question, a result, what a critique found and what was
// brought to a branch. A task's conversation, a chat's and the steward's draw them alike; what they say
// is the server's (`Shown`).

/// What the places in a line open and what stops a piece of work, from the page they are on.
@MainActor
package struct WorkDoors {
    let open: (Shown.Open) -> Void
    /// Asks the person first; who hears of it, when that is not whose page it is.
    let stop: (RecordRef, String?) -> Void
    let copy: (String) -> Void

    package init(store: AppStore, open: @escaping (Shown.Open) -> Void, stop: @escaping (RecordRef, String?) -> Void) {
        self.open = open
        self.stop = stop
        copy = { [weak store] in
            store?.services.effects.copy($0)
            store?.show(L.text("已复制"))
        }
    }

    func open(_ ref: RecordRef) { open(.record(id: ref.id, owner: ref.owner)) }
}

extension RecordModel {
    /// From this conversation: work opens beside it, a subtask or an issue in its panel.
    var doors: WorkDoors {
        WorkDoors(store: store) { [weak self] place in
            guard let self else { return }
            switch place {
            case .record(let id, let owner): openWork(RecordRef(id: id, owner: owner, title: "", people: []))
            case .subtask(let id): showSubtask(id)
            // On the subtask it was found in, where its result lists it; one not on any is on the critique's.
            case .issue(let id):
                let st = shown
                showSubtask(st.orderedSubtasks.first { st.page.subtasks[$0.id]?.issues.contains { $0.id == id } == true }?.id)
            }
        } stop: { [weak self] ref, told in
            if let self { stopWork(ref, told: told ?? who("lead").name, from: self) }
        }
    }
}

/// Something done to work that is there already, in one line; what was said whole, or what was changed,
/// a click away: what does not fit the line too. Work it left going is listed under it as it is.
package struct ActLine: View {
    let act: Shown.Act
    let doors: WorkDoors
    /// Who did it, when that is not plain from where the line stands, and the subtask it is about.
    var who: RecordModel.Who?
    var subtask: String?
    @Local private var open = false
    @Local private var foldId = UUID()
    /// What was said does not fit in the line.
    @Local private var cut = false

    package init(act: Shown.Act, doors: WorkDoors, who: RecordModel.Who? = nil, subtask: String? = nil) {
        self.act = act
        self.doors = doors
        self.who = who
        self.subtask = subtask
    }

    /// The most a name takes of the line: the rest of it says what was done. In a narrow one the name and what was
    /// said share the room.
    static let name = 26

    package var body: some View {
        let color = act.tone?.needsPerson == true ? Color.you : Color.faint
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                chevron
                Image(systemName: act.icon).font(.icon(.small)).frame(width: 14).allowsHitTesting(false).accessibilityHidden(true)
                HStack(alignment: .firstTextBaseline, spacing: 0) {
                    if let who {
                        Face(who.person, size: 16).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 4 }.allowsHitTesting(false)
                        words(" \(who.name) ").layoutPriority(2)
                    }
                    if let subtask { place(subtask, .subtask(subtask)); words(" ") }
                    ForEach(Array(act.spans.enumerated()), id: \.offset) { i, s in
                        if let to = s.open { place(s.text, to) } else { words(s.text).lineLimit(act.said.isEmpty && act.spans.count == 1 ? 3 : 1).layoutPriority(Shown.Span.priority(i)) }
                    }
                    if !act.said.isEmpty { words(act.said).foregroundStyle(color == .you ? color : .dim).lineLimit(1).cutShort(act.said, $cut).layoutPriority(1) }
                    if !act.tail.isEmpty { words(" · \(act.tail)").lineLimit(1).layoutPriority(3) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.note).foregroundStyle(color)
            .background { ground }
            .help(act.line)
            .accessibilityElement(children: .contain)
            .accessibilityLabel([who?.name, subtask, act.line].compactMap { $0 }.joined(separator: " "))
            if open, cut, !behind { Text(verbatim: act.said).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true).quoted().padding(.leading, 38) }
            if open || !behind, let body = act.body { opened(body).padding(.leading, 38) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Whether there is more to read than the line shows.
    private var folds: Bool { behind || cut }

    /// Whether what the line opens to is behind it: work it left going is in view as it is.
    private var behind: Bool {
        switch act.body {
        case .text, .change: true
        case .work, nil: false
        }
    }

    /// Under the whole line, so a click anywhere on it does what the arrow does; its links are above.
    @ViewBuilder private var ground: some View {
        if folds {
            Button { open.toggle() } label: { Color.clear.contentShape(Rectangle()) }.buttonStyle(.plain).focusable(false).accessibilityHidden(true)
        }
    }

    /// Words of the line: a click on them goes to `ground`.
    private func words(_ text: String) -> some View { Text(verbatim: text).allowsHitTesting(false) }

    @ViewBuilder private var chevron: some View {
        if folds {
            Button { open.toggle() } label: {
                Image(systemName: "chevron.right").font(.icon(.mini, .semibold)).rotationEffect(.degrees(open ? 90 : 0))
                    .frame(width: 10).contentShape(Rectangle().inset(by: -5))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(act.line)
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            .probedButton(act.line, id: foldId) { open.toggle() }
        } else {
            Color.clear.frame(width: 10, height: 1).accessibilityHidden(true)
        }
    }

    private func place(_ text: String, _ to: Shown.Open) -> some View {
        PlaceLink(text: text.count > Self.name ? text.prefix(Self.name - 1) + "…" : text, whole: text) { doors.open(to) }.kept(to)
    }

    @ViewBuilder private func opened(_ body: Shown.Body) -> some View {
        switch body {
        case .text(let text): MarkdownText(text: text).quoted()
        case .change(let parts):
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 7) {
                ForEach(parts, id: \.label) { p in
                    GridRow {
                        Text(verbatim: p.label).font(.note).foregroundStyle(Color.faint).fixedSize()
                        MarkdownText(text: p.text).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            .quoted()
        case .work(let title, let items):
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: title).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                VStack(spacing: 0) { ForEach(items) { LeftRow(item: $0, doors: doors) } }
                    .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
            }
        }
    }
}

/// Tells whether `words`, held to one line by what this is on, take more room than they got.
private struct CutShort: ViewModifier {
    let words: String
    @Binding var cut: Bool
    @Local private var room: CGFloat = 0
    @Local private var whole: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
            .background {
                Text(verbatim: words).fixedSize().hidden().accessibilityHidden(true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { whole = $0 }
            }
            .onChange(of: whole > room + 1, initial: true) { _, now in cut = now }
    }
}

extension View {
    fileprivate func cutShort(_ words: String, _ cut: Binding<Bool>) -> some View { modifier(CutShort(words: words, cut: cut)) }
}

/// A name in a line that opens what it names.
struct PlaceLink: View {
    let text: String
    /// The name in full, where the line shows part of it.
    var whole: String?
    let action: () -> Void
    @Local private var id = UUID()

    var body: some View {
        Button(action: action) { Text(verbatim: text).lineLimit(1) }
            .buttonStyle(.textLink)
            .help(whole ?? text)
            .accessibilityLabel(L.text("打开「\(whole ?? text)」"))
            .probedButton(L.text("打开「\(whole ?? text)」"), id: id, action: action)
    }
}

extension Shown.Span {
    /// Of the words of one line without room for all of them, the later ones are cut first.
    fileprivate static func priority(_ i: Int) -> Double { 2 - Double(i) * 0.01 }
}

extension PlaceLink {
    /// In a line without room for all of it, a name is cut before the words around it; the number of a subtask or an
    /// issue is not: what is left of one says nothing.
    fileprivate func kept(_ to: Shown.Open) -> some View {
        let number = if case .record = to { false } else { true }
        return fixedSize(horizontal: number, vertical: false).layoutPriority(1)
    }
}

/// The places and the words of a line that wraps, one after another as they are.
struct PlaceLine: View {
    let spans: [Shown.Span]
    let doors: WorkDoors

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            ForEach(Array(spans.enumerated()), id: \.offset) { i, s in
                if let to = s.open { PlaceLink(text: s.text) { doors.open(to) }.kept(to) } else { Text(verbatim: s.text).lineLimit(1).layoutPriority(Shown.Span.priority(i)) }
            }
        }
    }
}

/// Work that goes on after what handed it out was stopped, with its own Stop.
private struct LeftRow: View {
    let item: Shown.Left
    let doors: WorkDoors
    @Local private var stopId = UUID()

    var body: some View {
        HStack(spacing: 10) {
            if let first = item.ref.people.first { Face(first, size: 16) }
            PlaceLink(text: item.ref.title) { doors.open(item.ref) }
            Spacer(minLength: 8)
            Text(verbatim: item.state.0).font(.note).foregroundStyle(item.state.1.needsPerson ? Color.you : .faint).fixedSize()
            if item.canStop {
                Button(L.text("停止"), action: stop).buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim).fixedSize()
                    .accessibilityLabel(L.text("停止「\(item.ref.title)」"))
                    .probedButton(L.text("停止「\(item.ref.title)」"), id: stopId, action: stop)
            }
        }
        .padding(.vertical, 7)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
    }

    private func stop() { doors.stop(item.ref, item.told) }
}

/// A question, an approval or a form to read: who asks whom, what, and who settled it with what. One that waits
/// on the person is answered on its `RequestCard`, here or on the delivery's card.
package struct AskedCard: View {
    let asked: Shown.Asked
    /// Whoever asks; none where the page does not know them.
    let person: Person?
    let doors: WorkDoors

    package init(asked: Shown.Asked, person: Person?, doors: WorkDoors) {
        self.asked = asked
        self.person = person
        self.doors = doors
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let person { Face(person, size: 20).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 5 } }
                Text(verbatim: asked.line).foregroundStyle(Color.dim).lineLimit(2)
                if !asked.code.isEmpty { Text(verbatim: asked.code).font(.mono).foregroundStyle(Color.faint).fixedSize() }
                Spacer(minLength: 8)
                Text(verbatim: asked.state.0).foregroundStyle(asked.state.1.needsPerson && asked.you ? Color.you : .faint).fixedSize()
            }
            .font(.note)
            if !asked.from.isEmpty { PlaceLine(spans: asked.from, doors: doors).font(.note).foregroundStyle(Color.dim) }
            if !asked.text.isEmpty { Written(text: asked.text, markdown: asked.markdown).fontWeight(asked.plan ? nil : .medium) }
            if !asked.command.isEmpty { CodeBlock(text: asked.command, maxHeight: 160) }
            if asked.answer.isEmpty, !asked.options.isEmpty {
                Text(verbatim: L.text("可选：\(asked.options.map { $0 == asked.recommend ? L.text("\($0)（建议）") : $0 }.joined(separator: " / "))"))
                    .font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
            ForEach([asked.why, asked.came].filter { !$0.isEmpty }, id: \.self) {
                Text(verbatim: $0).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            }
            if !asked.answer.isEmpty { Text(verbatim: asked.answer).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            if !asked.note.isEmpty { Text(verbatim: asked.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
        }
        .selectable()
        .slab(waits: false)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(asked.line) · \(asked.state.0)")
    }
}

/// A question or an approval where it was asked, in a record's conversation: answered right there while it
/// waits on the person, or over the composer or on the delivery's card when that is where its card is.
struct AskedRow: View {
    let run: RecordModel
    let st: Served.Record
    let asked: Shown.Asked
    /// Who asks, when that is nobody of this record's.
    var person: Person?
    /// The requests answered over the composer, by key.
    let docked: [String]

    enum Place {
        /// Only read here: it waits on nobody or on someone else, or the delivery's card has it to answer.
        case read
        case here(ServedCard), docked(ServedCard)
    }

    static func place(_ asked: Shown.Asked, in st: Served.Record, docked: [String]) -> Place {
        guard asked.you, let card = st.cards.first(where: asked.asks), !st.deliveryAsks(card) else { return .read }
        return docked.contains(card.key) ? .docked(card) : .here(card)
    }

    var body: some View {
        switch Self.place(asked, in: st, docked: docked) {
        case .docked where asked.plan: AskedCard(asked: asked, person: person ?? run.who(asked.by).person, doors: run.doors)
        case .docked(let card):
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                Image(systemName: "hand.point.down").font(.icon(.small)).accessibilityHidden(true)
                Text(verbatim: L.text("\(asked.line)：\(asked.what.isEmpty ? card.title : asked.what)")).lineLimit(1)
                Text(verbatim: "· \(L.text("在输入框上方回答"))").fixedSize()
            }
            .font(.note).foregroundStyle(Color.you)
            .frame(maxWidth: .infinity, alignment: .leading)
            .help(card.title)
        case .here(let card):
            RequestCard(run: run, st: st, card: card)
        case .read:
            AskedCard(asked: asked, person: person ?? run.who(asked.by).person, doors: run.doors)
        }
    }
}

/// A result as a collaborator handed it in, in its own conversation.
struct SubmittedCard: View {
    let submitted: Shown.Submitted
    let who: RecordModel.Who

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Face(who.person, size: 20)
                Text(verbatim: submitted.title).foregroundStyle(Color.dim).lineLimit(1)
                if !submitted.again.isEmpty { Tag(submitted.again) }
            }
            .font(.note)
            SubmittedText(submitted: submitted)
        }
        .slab(waits: false)
    }
}

/// What a result says: its words, what it says is missing, what it left as it was.
struct SubmittedText: View {
    let submitted: Shown.Submitted

    var body: some View {
        if !submitted.text.isEmpty { MarkdownText(text: submitted.text) }
        if !submitted.gaps.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(submitted.gaps.indices, id: \.self) { i in
                    MarkdownLine(submitted.gaps[i]).fixedSize(horizontal: false, vertical: true).selectable()
                        .padding(.vertical, 7).frame(maxWidth: .infinity, alignment: .leading)
                        .overlay(alignment: .top) { Color.line.frame(height: 1) }
                }
            }
            .font(.note)
        }
        if !submitted.unchanged.isEmpty { Text(verbatim: submitted.unchanged).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true) }
    }
}

/// What a critique came back with, in its own conversation.
struct FoundCard: View {
    let found: Shown.Found
    let who: RecordModel.Who
    let doors: WorkDoors

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Face(who.person, size: 20)
                Text(verbatim: who.name).font(.note).foregroundStyle(Color.dim).lineLimit(1)
            }
            Text(verbatim: found.title).font(.strong)
            FoundIssues(found: found, doors: doors)
        }
        .slab(waits: false)
    }
}

/// The issues a critique raised, one under another, and those it saw resolved.
struct FoundIssues: View {
    let found: Shown.Found
    let doors: WorkDoors

    var body: some View {
        if !found.issues.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(found.issues.indices, id: \.self) { i in
                    let issue = found.issues[i]
                    IssueRow(issue: issue, open: issue.id.isEmpty ? nil : { doors.open(.issue(issue.id)) })
                        .padding(.vertical, 7)
                        .overlay(alignment: .top) { Color.line.frame(height: 1) }
                }
            }
        }
        ForEach([found.still, found.resolved].filter { !$0.isEmpty }, id: \.self) { said in
            Text(verbatim: said).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Something found wrong: its number, what it is and rests on, how it stands.
package struct IssueRow: View {
    let issue: IssueLine
    /// Shows it where it is listed; none where it is there already, or on no list yet.
    let open: (() -> Void)?

    package init(issue: IssueLine, open: (() -> Void)? = nil) {
        self.issue = issue
        self.open = open
    }

    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if !issue.id.isEmpty {
                if let open { PlaceLink(text: issue.id, action: open).font(.mono).foregroundStyle(Color.faint).fixedSize() } else { SubtaskId(issue.id) }
            }
            VStack(alignment: .leading, spacing: 2) {
                MarkdownLine(issue.text).fixedSize(horizontal: false, vertical: true)
                if !issue.detail.isEmpty { MarkdownLine(issue.detail).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            }
            .selectable()
            Spacer(minLength: 4)
            Text(verbatim: issue.pill.0).font(.note).foregroundStyle(issue.pill.1.needsPerson ? Color.you : .faint).fixedSize()
        }
    }
}

/// What was brought to a branch: by whom and where to, from which work, and how it is taken back.
struct BroughtCard: View {
    let brought: Shown.Brought
    let doors: WorkDoors
    /// Shows the changes, where this page has them.
    var changes: (() -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "arrow.triangle.merge").font(.icon(.regular)).foregroundStyle(Color.dim).frame(width: 20).accessibilityHidden(true)
                Text(verbatim: brought.title).font(.strong).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                if !brought.files.isEmpty { Text(verbatim: brought.files).font(.note).foregroundStyle(Color.faint).fixedSize() }
            }
            VStack(alignment: .leading, spacing: 6) {
                if !brought.work.isEmpty || changes != nil {
                    HStack(spacing: 14) {
                        if !brought.work.isEmpty { PlaceLine(spans: brought.work, doors: doors) }
                        if let changes { Button(L.text("看改动"), action: changes).buttonStyle(.textLink).fixedSize() }
                    }
                }
                if !brought.why.isEmpty { Text(verbatim: brought.why).fixedSize(horizontal: false, vertical: true) }
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    // One text, so the command wraps after the words as they would.
                    Text("\(Text(verbatim: brought.undoLine)) \(Text(verbatim: brought.undo).font(.mono))").fixedSize(horizontal: false, vertical: true)
                    if !brought.undo.isEmpty { IconButton(symbol: "doc.on.doc", label: L.text("复制命令"), size: .small) { doors.copy(brought.undo) } }
                }
                .foregroundStyle(Color.faint)
            }
            .font(.note).foregroundStyle(Color.dim).padding(.leading, 28)
        }
        .selectable()
        .slab(waits: false)
        .accessibilityElement(children: .contain)
        .accessibilityLabel([brought.title, brought.files].filter { !$0.isEmpty }.joined(separator: " · "))
    }
}

extension View {
    /// The ground of what an agent said, opened from its line.
    fileprivate func quoted() -> some View {
        padding(.horizontal, 12).padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.control))
    }
}
