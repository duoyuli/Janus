import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// The conversation with the steward: the person's messages and its replies by day, each reply with
/// what it noted (to take back right there), what Janus wrote between them (a run's question, the
/// day's brief, a follow-up come due), then the drafts and what it proposes to write waiting for the person's go, and the box to
/// write in. A reply takes as long as the steward's work; the box stays open meanwhile, and what is
/// sent then goes into that work.
package struct StewardConversation: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON

    /// What the conversation says while the steward is at work, and for how long so far, counted
    /// from when the server says it began; none while it is at nothing.
    package static func workingLine(_ view: JSON, now: Date) -> String? {
        guard let w = view["working"].string else { return nil }
        guard let since = view["workingSince"].double else { return w }
        return "\(w) · \(L.dur(now.timeIntervalSince1970 * 1000 - since))"
    }

    package var body: some View {
        VStack(spacing: 0) {
            StewardThread(store: store, steward: steward, view: view)
            VStack(alignment: .leading, spacing: 8) {
                if view["messages"].array.isEmpty { examples }
                composer
            }
            .frame(maxWidth: 752)
            .padding(.horizontal, 16).padding(.top, 6).padding(.bottom, 14)
        }
    }

    /// Before the first message, the kinds of thing to say to it. One picked goes into the box, to
    /// be made the person's own before it is sent.
    private var examples: some View {
        FlowLayout(spacing: 6) {
            ForEach([L.text("这周我答应过谁什么？"), L.text("有什么在等我处理？"), L.text("记一下：周五下午不安排会"), L.text("以后每周五帮我写一份周报草稿")], id: \.self) { e in
                Button(e) { steward.write(e) }
                .buttonStyle(.line).controlSize(.small)
            }
        }
    }

    private var composer: some View {
        let talkable = view["talkable"].truthy
        return Composer(text: Binding(get: { steward.stewardDraft }, set: { steward.stewardDraft = $0 }),
                        images: Binding(get: { steward.stewardImages }, set: { steward.stewardImages = $0 }),
                        placeholder: L.text("问它知道的事，或说一件要做的事"),
                        disabled: !talkable, minHeight: 42, focus: steward.stewardPanels.writes, large: true) { send() } footer: {
            if !view["messages"].array.isEmpty { clearing }
            Spacer(minLength: 10)
            SendButton(label: L.text("发送"), enabled: drafting && talkable) { send() }
        }
    }

    /// Next to where the next thing is written: a new subject is when to start afresh.
    private var clearing: some View {
        let working = view["working"].string != nil
        return Button { clear() } label: { Label(L.text("清空对话"), systemImage: "eraser") }
            .buttonStyle(.option).disabled(working)
            .help(working ? L.text("它正在做事，做完才能清空") : L.text("聊完一件事、要换个话题时用：之后问它时不再带上前面的对话，它记下的都留着"))
    }

    private func clear() {
        if confirm(L.text("清空和管家的对话？"), L.text("对话里的消息都删掉，之后问它时不再带上；它已经写下的 Wiki、跟进和简报都留着。"), ok: L.text("清空")) {
            Task { await steward.clearStewardMessages() }
        }
    }

    private var drafting: Bool {
        !steward.stewardDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !steward.stewardImages.isEmpty
    }

    private func send() {
        let text = steward.stewardDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let images = steward.stewardImages
        guard !text.isEmpty || !images.isEmpty else { return }
        steward.stewardDraft = ""
        steward.stewardImages = []
        Task {
            // Not answered: what was written comes back to the box, unless something new is there.
            if !(await steward.askSteward(text, images: images)) && steward.stewardDraft.isEmpty && steward.stewardImages.isEmpty {
                steward.stewardDraft = text
                steward.stewardImages = images
            }
        }
    }
}

/// The messages and what waits under them, apart from the box so a key pressed there leaves them alone.
private struct StewardThread: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    /// The first message built, by id; none for the newest few (`StewardWindow`).
    @Local private var from: String?
    @Local private var position = ScrollPosition(edge: .bottom)
    /// The end is in view.
    @Local private var atEnd = true
    /// Messages were put above what is seen and are not laid out yet.
    @Local private var adding = false
    /// Where the view is being taken, until it is there. Not looked at by the phase of the person's scroll: with
    /// that watched, a swipe going on lost a step to the place the view was last put at.
    @Local private var heading: Heading?
    /// How many times it was sent there: the last one ends it a moment later, as a view that already was at the
    /// end does not say it came there.
    @Local private var sent = 0

    private enum Heading: Equatable {
        case end, draft(String)
    }

    private func arrived() {
        if heading != nil { heading = nil }
    }

    private func go(_ proxy: ScrollViewProxy) {
        sent += 1
        switch heading {
        case .end: withAnimation(Motion.quick) { proxy.scrollTo("end", anchor: .bottom) }
        case .draft(let id): withAnimation(Motion.quick) { proxy.scrollTo(JSON.draftPlace(id), anchor: .center) }
        case nil: break
        }
    }

    var body: some View {
        let messages = view["messages"].array
        let start = StewardWindow.start(messages, from: from)
        let drafts = view["projects"]["drafts"].array
        let proposals = view["routines"]["proposals"].array
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    if view["sources"].array.isEmpty {
                        EmptyState(title: L.text("还没有信息源"), detail: L.text("打开几个它能读的地方：编码会话、文件夹、通知、日历或邮箱。")) {
                            Button(L.text("去打开")) { store.stewardTab = .sources }.buttonStyle(.primary)
                        }
                    }
                    ForEach(Array(messages.enumerated())[start...], id: \.element["id"].str) { i, m in
                        if i == 0 || messages[i - 1]["day"] != m["day"] { DaySplit(day: m["day"].str) }
                        StewardMessage(store: store, steward: steward, message: m)
                    }
                    ForEach(drafts, id: \.draftPlace) { d in
                        DraftCard(store: store, steward: steward, draft: d, sought: steward.stewardPanels.draftSought == d["id"].str)
                    }
                    ForEach(steward.stewardPanels.declined, id: \.id) { DeclinedDraft(steward: steward, id: $0.id, title: $0.title) }
                    ForEach(proposals, id: \.["n"].int) { RoutineProposal(steward: steward, proposal: $0) }
                    if view["working"].string != nil {
                        HStack(spacing: 8) {
                            StewardFace(size: 20)
                            TimelineView(.periodic(from: .now, by: 1)) { ctx in
                                Text(verbatim: StewardConversation.workingLine(view, now: ctx.date) ?? "").font(.note.monospacedDigit()).foregroundStyle(Color.dim)
                            }
                            ProgressView().controlSize(.mini)
                        }
                    } else if let f = Problem(view["failure"]) {
                        ProblemNote(problem: f, store: store)
                    }
                }
                .frame(maxWidth: 720, alignment: .leading)
                .padding(.horizontal, 24).padding(.top, 22).padding(.bottom, 12)
                .frame(maxWidth: .infinity)
                Color.clear.frame(height: 1).id("end")
            }
            // A long conversation opens at its end; a short one starts at the top.
            .scrollPosition($position)
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            // Only at the end, as in `SessionScroll`: further up, what is read stays where it is.
            .defaultScrollAnchor(atEnd || heading != nil ? .bottom : nil, for: .sizeChanges)
            // Whatever brings the top of what is built within a view's height of what is seen (opening, the
            // person scrolling up, VoiceOver going there) builds the messages before it, a batch at a time.
            // They come in above, so the view goes down by as much as they are tall: what is read stays.
            .onScrollGeometryChange(for: StewardWindow.Seen.self) { StewardWindow.Seen($0) } action: { was, now in
                if now.height != was.height, heading != nil {
                    // On its way, to a place that just moved: it goes on to where that is now.
                    adding = false
                    go(proxy)
                } else if adding, now.height != was.height {
                    adding = false
                    if let top = now.kept(from: was) { position.scrollTo(y: top); return }
                }
                if !adding, now.wantsMore, start > 0 {
                    adding = true
                    // Once what is there is drawn: the page opens on its newest without waiting for these.
                    let next = StewardWindow.earlier(messages, from: from)
                    DispatchQueue.main.async { from = next }
                }
            }
            // Back at the end after reading far up, the messages up there are let go.
            .onScrollGeometryChange(for: Bool.self) { g in g.contentSize.height - g.visibleRect.maxY < 1 } action: { _, end in
                atEnd = end
                if end, heading == .end { arrived() }
                if end, messages.count - start > StewardWindow.kept { from = nil }
            }
            // What is built holds as more is said: a new message takes none away at the top.
            .onChange(of: messages.count) { was, _ in from = StewardWindow.held(messages, from: from, was: was) }
            .onChange(of: messages.count + drafts.count + proposals.count) {
                heading = .end
                go(proxy)
            }
            .task(id: sent) {
                try? await Task.sleep(for: .seconds(0.5))
                if !Task.isCancelled { arrived() }
            }
            .task(id: steward.stewardPanels.draftSought) {
                guard let id = steward.stewardPanels.draftSought else { return }
                heading = .draft(id)
                go(proxy)
                try? await Task.sleep(for: .seconds(1.2))
                guard !Task.isCancelled else { return }
                withAnimation(Motion.quick) { steward.stewardPanels.draftSought = nil }
            }
        }
    }
}

private extension JSON {
    /// What a draft's card is found by among the messages: the `ForEach`'s own id, as the reader does not find
    /// one put on a view inside it.
    var draftPlace: String { Self.draftPlace(self["id"].str) }
    static func draftPlace(_ id: String) -> String { "draft-" + id }
}

/// Which messages of the conversation are built. Each costs its layout and a share of every look for
/// what the pointer is over, and a week of long replies held the main thread for seconds, so only
/// those near what is seen are built, all of them measured, as in `SessionWindow`.
enum StewardWindow {
    /// How many are built at once: the newest when the page opens, then the ones before them.
    static let batch = 4
    /// More than this many built are let go once the person is back at the end.
    static let kept = 40

    /// Where the view is in what is built.
    struct Seen: Equatable {
        /// How tall all that is built is, how tall the view, and how far down its top.
        let height, view, top: CGFloat

        init(_ g: ScrollGeometry) {
            height = g.contentSize.height
            view = g.containerSize.height
            top = g.contentOffset.y
        }

        init(height: CGFloat, view: CGFloat, top: CGFloat) { (self.height, self.view, self.top) = (height, view, top) }

        /// Where the view goes to keep what is read in place, `was` before more came in above; nil when it is
        /// there. The person may have scrolled on in the same moment, which stays; a view that is further off
        /// was taken there by the scroll view (to the end, while nobody has scrolled since it went there).
        func kept(from was: Seen) -> CGFloat? {
            let more = height - was.height
            if abs(top - was.top - more) < 1 { return nil }
            return (abs(top - was.top) < view ? top : was.top) + more
        }

        /// Less than a view's height is built above what is seen.
        var wantsMore: Bool { view > 0 && top < view }
    }

    /// Where the messages built start: at `from` while it is there, else at the newest `batch`.
    static func start(_ messages: [JSON], from: String?) -> Int {
        if let from, let i = messages.lastIndex(where: { $0["id"].str == from }) { return i }
        return max(0, messages.count - batch)
    }

    /// The first message built when there were `was` of them, to hold on to as more is said; nil when there are none,
    /// and when more than a batch came at once (read for the first time, or after a while away): that opens anew.
    static func held(_ messages: [JSON], from: String?, was: Int) -> String? {
        guard messages.count - was <= batch else { return nil }
        if let from, messages.contains(where: { $0["id"].str == from }) { return from }
        return messages.isEmpty ? nil : messages[max(0, min(was, messages.count) - batch)]["id"].str
    }

    /// The first message built once a batch more is, or `from` when all are.
    static func earlier(_ messages: [JSON], from: String?) -> String? {
        let start = start(messages, from: from)
        return start > 0 ? messages[max(0, start - batch)]["id"].str : from
    }
}

private struct DaySplit: View {
    let day: String

    var body: some View {
        HStack(spacing: 12) {
            Color.line2.frame(height: 1)
            Text(day).font(.note).foregroundStyle(Color.dim).fixedSize()
            Color.line2.frame(height: 1)
        }
    }
}

/// One message: the person's in a bubble on the right; a reply under the steward's name, across the
/// conversation; what a run or a chat said back; a draft a routine wrote; the day's brief, a follow-up come due and trouble with Janus itself as a line;
/// the older conversation folded into one.
private struct StewardMessage: View {
    let store: AppStore
    let steward: StewardStore
    let message: JSON
    /// Whether what its calls came to is listed.
    @Local private var callsOpen = false
    @Local private var callsId = UUID()

    var body: some View {
        switch StewardMessageKind.of(message) {
        case .summary: SummaryRow(message: message)
        case .team where !message["parts"].isNull: NewsCard(store: store, steward: steward, message: message).help(message["at"].str)
        case .routine: RoutineDraftCard(steward: steward, message: message)
        case .brief, .due, .trouble, .upgrade: notice
        case .user: mine
        case .reply, .team, nil: reply
        }
    }

    @ViewBuilder private var images: some View {
        let images = message["images"].array
        if !images.isEmpty {
            HStack(spacing: 6) {
                ForEach(Array(images.enumerated()), id: \.offset) { i, img in
                    ServedImage(url: img["url"].str, size: 96, label: L.text("第 \(i + 1) 张图片")) { [store, url = img["url"].str] in await store.picture(url) }
                }
            }
        }
    }

    private var mine: some View {
        VStack(alignment: .trailing, spacing: 6) {
            VStack(alignment: .trailing, spacing: 6) {
                images
                if !message["text"].str.isEmpty { Text(message["text"].str).lineSpacing(Reading.lineSpacing).selectable() }
            }
            .padding(.horizontal, 14).padding(.vertical, 9)
            .background(Color.said, in: RoundedRectangle(cornerRadius: Radius.pane))
            .help(message["at"].str)
            if let via = message["viaLabel"].string {
                Text(L.text("来自\(via)")).font(.fine).foregroundStyle(Color.faint)
            }
            DeliveryLine(delivery: message["delivery"])
        }
        .frame(maxWidth: 560, alignment: .trailing)
        .padding(.leading, 60)
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    private var reply: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                StewardFace(size: 20)
                Text(verbatim: steward.stewardName).font(.note).foregroundStyle(Color.dim)
            }
            .help(message["at"].str)
            images
            if !message["text"].str.isEmpty { MarkdownText(text: message["text"].str) }
            work
            let kept = message["kept"].array, looked = message["looked"].array, pages = message["pages"]["pages"].array
            if !kept.isEmpty {
                FlowLayout(spacing: 6) { ForEach(kept, id: \.["id"].str, content: noted) }
            }
            let calls = message["calls"]
            if !looked.isEmpty || !pages.isEmpty || !calls.isNull {
                FlowLayout(spacing: 6) {
                    if let line = calls["line"].string { counted(line) }
                    // Where it looked while answering: 「查了 GitHub 2 次」.
                    ForEach(looked, id: \.self) { x in
                        HStack(spacing: 6) {
                            SourceMark(kind: .connector, preset: ConnectorPreset(rawValue: x["preset"].str), size: 13)
                            Text(x["line"].str)
                        }
                        .mark()
                    }
                    // The wiki pages it was given by the names the person said: 「参考了 张三」.
                    if !pages.isEmpty {
                        HStack(spacing: 6) {
                            Text(message["pages"]["line"].str)
                            ForEach(pages, id: \.self) { WikiPageLink(steward: steward, name: $0["page"].str) }
                        }
                        .mark()
                        .help(message["pages"]["help"].str)
                    }
                }
            }
            if callsOpen { lines(calls["acts"].array) }
            DeliveryLine(delivery: message["delivery"])
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// What it did with the work it hands out, as in any conversation: a line for what was done to a piece
    /// there already, a card for each piece handed out.
    @ViewBuilder private var work: some View {
        lines(message["acts"].array)
        ForEach(message["dispatched"].array.compactMap(DispatchedItem.init)) { DispatchedCard(item: $0, doors: steward.doors) }
    }

    private func lines(_ acts: [JSON]) -> some View {
        ForEach(Array(acts.enumerated()), id: \.offset) { _, a in ActLine(act: Shown.Act(a), doors: steward.doors) }
    }

    /// How often it looked at how things stand and was turned back, which opens to each: 「看进展 2 次」.
    private func counted(_ line: String) -> some View {
        Button { callsOpen.toggle() } label: {
            HStack(spacing: 6) {
                Image(systemName: "chevron.right").font(.icon(.mini, .semibold)).rotationEffect(.degrees(callsOpen ? 90 : 0))
                Text(line)
            }
            .mark()
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(line)
        .accessibilityValue(callsOpen ? L.text("已展开") : L.text("已收起"))
        .probedButton(line, id: callsId) { callsOpen.toggle() }
    }

    /// Something the steward did while answering, to take back where it stands.
    private func noted(_ k: JSON) -> some View {
        let undone = k["undone"].truthy
        return HStack(spacing: 8) {
            Text(verbatim: "\(k["label"].str) · \(k["text"].str)").strikethrough(undone).lineLimit(2)
            if undone {
                Text(k["undo"]["done"].str)
            } else if k["canUndo"].truthy {
                AsyncButton(k["undo"]["do"].str) { await steward.undoSteward(k["id"].str) }.buttonStyle(.textLink).foregroundStyle(Color.ink)
            }
        }
        .mark()
        .opacity(undone ? 0.6 : 1)
        // The whole command where the mark shows part of it.
        .help(k["detail"].str)
    }

    /// A line Janus wrote without the model: the day's brief, which opens in the panel, a
    /// follow-up whose time came, trouble with Janus itself, or what an upgrade changed.
    private var notice: some View {
        let kind = StewardMessageKind.of(message)
        let waits = kind == .due || kind == .trouble
        let symbol = switch kind {
        case .due: "alarm"
        case .trouble: "exclamationmark.circle"
        case .upgrade: "info.circle"
        default: "doc.text"
        }
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).foregroundStyle(waits ? Color.you : .faint).accessibilityHidden(true)
            Text(message["text"].str).selectable().fixedSize(horizontal: false, vertical: true)
            if let open = message["parts"]["open"].string {
                Button(open) { Task { await steward.showStewardBrief(message["parts"]["brief"].str) } }.buttonStyle(.textLink).foregroundStyle(Color.ink).fixedSize()
            }
        }
        .font(.note).foregroundStyle(kind == .brief ? Color.faint : .ink)
        .help(message["at"].str)
    }
}

/// How a message went back to WeChat, in the server's words.
private struct DeliveryLine: View {
    let delivery: JSON

    var body: some View {
        if let text = delivery["text"].string {
            Text(text).font(.fine).foregroundStyle(delivery["ok"].truthy ? Color.faint : .you)
        }
    }
}

/// What a run or a chat the steward passes on asked, delivered or said, written by Janus: what it is
/// about over the card, a way to it, and its words. Several caught up at once in one message have no
/// one title, nor one page to open. What it asks is a card of its own, which says all of one asked alone.
private struct NewsCard: View {
    let store: AppStore
    let steward: StewardStore
    let message: JSON
    @Local private var openId = UUID()

    var body: some View {
        let parts = message["parts"], asked = message["asked"].array.map(Shown.Asked.init)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(parts["head"].str).fixedSize()
                if let open = parts["open"].string {
                    Button(parts["title"].str) { store.openHandedOff(parts) }.buttonStyle(.textLink).help(open).lineLimit(1)
                }
            }
            .font(.note).foregroundStyle(Color.faint)
            if asked.isEmpty || !parts["words"].str.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text(parts["src"].str).font(.strong)
                    if parts["markdown"].truthy {
                        MarkdownText(text: parts["words"].str)
                    } else if !parts["words"].str.isEmpty {
                        Text(parts["words"].str).selectable().fixedSize(horizontal: false, vertical: true)
                    }
                    if let open = parts["open"].string {
                        Button(open) { store.openHandedOff(parts) }.buttonStyle(.textLink).font(.note)
                            .probedButton(open, id: openId) { store.openHandedOff(parts) }
                    }
                    DeliveryLine(delivery: parts["delivery"])
                }
                .padding(.horizontal, 16).padding(.vertical, 14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            } else {
                DeliveryLine(delivery: parts["delivery"])
            }
            ForEach(Array(asked.enumerated()), id: \.offset) { _, a in StewardAsked(store: store, steward: steward, asked: a) }
        }
    }
}

extension AppStore {
    /// Open what the steward handed off (`run` or `solo` of `row`): the task, or the chat.
    func openHandedOff(_ row: JSON) {
        if let solo = row["solo"].string { open(.solo(solo)) } else { open(.run(row["run"].str)) }
    }
}

/// Where the conversation was folded into a summary: one quiet line across it, opening into what
/// the service wrote about it (`detail`) and the summary itself.
private struct SummaryRow: View {
    let message: JSON
    @Local private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            FoldButton(open: open) { open.toggle() } label: {
                Text(message["line"].str).font(.note).foregroundStyle(Color.dim)
            }
            .help(open ? L.text("收起摘要") : L.text("展开摘要"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                VStack(alignment: .leading, spacing: 8) {
                    Text(message["detail"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                    MarkdownText(text: message["text"].str)
                }
                .padding(.horizontal, 16).padding(.vertical, 14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            }
        }
    }
}
