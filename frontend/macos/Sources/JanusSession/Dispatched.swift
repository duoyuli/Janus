import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// What a conversation handed out to others, in that conversation: a card where each piece was handed
// out, a line where it came back, and over all of it how much is under way.

/// A piece of work handed out, where it was: what it is, who does it, how it stands now.
package struct DispatchedCard: View {
    let item: DispatchedItem
    let doors: WorkDoors
    @Local private var openId = UUID()
    @Local private var stopId = UUID()

    package init(item: DispatchedItem, doors: WorkDoors) {
        self.item = item
        self.doors = doors
    }

    package var body: some View {
        let ref = item.ref
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Button(action: open) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        if let first = ref.people.first { Face(first, size: 20).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 5 } }
                        Text(verbatim: ref.title).font(.strong).lineLimit(2).multilineTextAlignment(.leading)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                Spacer(minLength: 8)
                WorkState(item: item).layoutPriority(1)
            }
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 14) { about.lineLimit(1).fixedSize(); Spacer(minLength: 8); links }
                VStack(alignment: .leading, spacing: 6) { about.lineLimit(2); links }
            }
            .font(.note).padding(.leading, ref.people.isEmpty ? 0 : 30)
        }
        .slab(waits: false)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(ref.title) · \(item.to) · \(item.state.0)")
    }

    /// Where it went, where it changes files when not in a copy of its own, and what it is at.
    private var about: some View {
        Text(verbatim: [item.to, item.place, item.detail].filter { !$0.isEmpty }.joined(separator: " · ")).foregroundStyle(Color.dim)
    }

    private var links: some View {
        HStack(spacing: 14) {
            Button(L.text("打开"), action: open).accessibilityLabel(L.text("打开「\(item.ref.title)」"))
                .probedButton(L.text("打开「\(item.ref.title)」"), id: openId, action: open)
            if item.canStop {
                Button(L.text("停止"), action: stop).accessibilityLabel(L.text("停止「\(item.ref.title)」"))
                    .probedButton(L.text("停止「\(item.ref.title)」"), id: stopId, action: stop)
            }
        }
        .buttonStyle(.textLink).foregroundStyle(Color.dim).fixedSize()
    }

    private func open() { doors.open(item.ref) }
    private func stop() { doors.stop(item.ref, nil) }
}

/// How a piece of work stands, as the server words it: what waits on the person stands out.
private struct WorkState: View {
    let item: DispatchedItem

    var body: some View {
        Text(verbatim: item.state.0).font(.note).fontWeight(item.waiting ? .semibold : .regular)
            .foregroundStyle(item.waiting || item.state.1 == .red ? Color.you : .faint).lineLimit(1).fixedSize()
    }
}

/// What an agent was asked: said by the person, or handed over by the conversation or the steward that handed
/// the work out, which is never drawn as the person's words: those it passed on stand apart under it.
package struct Said: View {
    let run: RecordModel
    let st: Served.Record
    let text: String
    let images: [String]
    let via: String
    let by: HandedOut?
    @Local private var id = UUID()

    package init(run: RecordModel, st: Served.Record, text: String, images: [String] = [], via: String = "", by: HandedOut?) {
        self.run = run
        self.st = st
        self.text = text
        self.images = images
        self.via = via
        self.by = by
    }

    package var body: some View {
        if let by {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    if let first = by.people.first { Face(first, size: 20) }
                    // On the work's own page it leads back; in the panel that conversation is right beside it.
                    if by.back, let from = st.page.from, run.store.run === run {
                        Button(by.line) { back(to: from) }.buttonStyle(.textLink).help(from.title)
                            .probedButton(by.line, id: id) { back(to: from) }
                    } else {
                        Text(verbatim: by.line)
                    }
                }
                .font(.note).foregroundStyle(Color.dim)
                VStack(alignment: .leading, spacing: 8) {
                    StoredImages(run: run, paths: images)
                    if !text.isEmpty { Text(text).lineSpacing(Reading.lineSpacing).selectable().fixedSize(horizontal: false, vertical: true) }
                    if !by.words.isEmpty {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(L.text("你的原话")).font(.fine).foregroundStyle(Color.faint)
                            Text(by.words).lineSpacing(Reading.lineSpacing).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                .slab(waits: false)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            UserBubble(run: run, text: text, images: images, via: via)
        }
    }

    private func back(to from: DispatchedFrom) { run.store.open(.record(from.id, from.owner)) }
}

/// What came back from a piece of work: a line with the face of who did it, all of it once opened.
/// On the side of what the agents say, never as something the person said.
struct HandedBackRow: View {
    let run: RecordModel
    let st: Served.Record
    let back: HandedBack
    @Local private var open = false
    @Local private var foldId = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: open, action: fold) {
                if let first = back.people.first { Face(first, size: 16) }
                // Opened, it names the work: what it says is right under it.
                Text(verbatim: open ? L.text("\(back.who)：\(back.title)") : back.line).lineLimit(1)
            }
            .probedButton(back.line, id: foldId, action: fold)
            if open {
                VStack(alignment: .leading, spacing: 8) {
                    MarkdownText(text: back.text)
                    if let ref = st.page.dispatched?.item(back.id)?.ref { OpenWork(run: run, work: ref) }
                }
                .padding(.leading, 17)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .help(back.title)
    }

    private func fold() { open.toggle() }
}

/// 「打开这件活」, from something it asked or handed back.
struct OpenWork: View {
    let run: RecordModel
    let work: RecordRef
    @Local private var id = UUID()

    var body: some View {
        Button(L.text("打开这件活")) { run.openWork(work) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
            .probedButton(L.text("打开这件活"), id: id) { run.openWork(work) }
    }
}

/// Over a conversation, while any of what it handed out is under way: how much, and how much of it
/// waits on the person; opened, each piece in a row. Gone once all is done.
struct DispatchedBar: View {
    let run: RecordModel
    let work: Dispatched
    @Local private var open = false
    @Local private var foldId = UUID()

    var body: some View {
        if !(work.line.isEmpty && work.waitingLine.isEmpty) {
            VStack(alignment: .leading, spacing: 0) {
                FoldLine(open: open, action: fold) { words.lineLimit(1) }
                    .probedButton(L.text("派出的活"), id: foldId, action: fold)
                    .help(open ? L.text("收起派出的活") : L.text("展开派出的活"))
                    .padding(.vertical, 8)
                if open {
                    Yielding {
                        VStack(spacing: 0) { ForEach(work.items) { WorkRow(run: run, item: $0) } }
                    }
                    .padding(.bottom, 6)
                }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
        }
    }

    private var words: Text {
        let rest = Text(verbatim: work.line).foregroundStyle(Color.dim)
        guard !work.waitingLine.isEmpty else { return rest }
        let waits = Text(verbatim: work.waitingLine).foregroundStyle(Color.you).fontWeight(.semibold)
        return work.line.isEmpty ? waits : Text("\(rest)\(Text(verbatim: L.text("，")).foregroundStyle(Color.dim))\(waits)")
    }

    private func fold() { open.toggle() }
}

/// One piece of work in the list over the conversation; a click opens it.
private struct WorkRow: View {
    let run: RecordModel
    let item: DispatchedItem
    @Local private var id = UUID()

    var body: some View {
        Button(action: open) {
            HStack(spacing: 8) {
                if let first = item.ref.people.first { Face(first, size: 20) }
                HStack(spacing: 14) {
                    Text(verbatim: item.ref.title).truncationMode(.tail)
                    Text(verbatim: item.who).foregroundStyle(Color.faint).layoutPriority(1)
                }
                Spacer(minLength: 8)
                WorkState(item: item)
            }
            .lineLimit(1)
            .padding(.horizontal, 4).padding(.vertical, 7)
            .contentShape(Rectangle())
            .overlay(alignment: .top) { Color.line.frame(height: 1) }
        }
        .buttonStyle(.plain)
        .hoverable(0)
        .probedButton("\(item.ref.title) · \(item.who)", id: id, action: open)
        .accessibilityLabel("\(item.ref.title) · \(item.who) · \(item.state.0)")
    }

    private func open() { run.openWork(item.ref) }
}
