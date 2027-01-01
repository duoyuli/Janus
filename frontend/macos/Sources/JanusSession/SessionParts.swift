import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The agent's own plan above the composer: one line, the step it is on, that opens to every step.
/// Gone once there is nothing left to do.
struct PlanStrip: View {
    let steps: [Served.Session.Step]
    /// Whether anything of it is left to do, as the server says.
    let left: Bool
    @Local private var open = false

    var body: some View {
        let done = steps.filter { $0.status == .completed }.count
        if left {
            VStack(alignment: .leading, spacing: 6) {
                FoldLine(open: open) { open.toggle() } label: {
                    Text(verbatim: L.text("计划 \(done)/\(steps.count)"))
                    if !open, let now = steps.first(where: { $0.status == .inProgress }) { Text(now.content).lineLimit(1) }
                }
                // A long plan scrolls in its place, below the conversation's share of the page.
                if open { Yielding { PlanSteps(steps: steps).padding(.leading, 17) } }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// The steps an agent set itself, each with a mark for how far it is.
package struct PlanSteps: View {
    let steps: [Served.Session.Step]
    package init(steps: [Served.Session.Step]) { self.steps = steps }

    package var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(steps.enumerated()), id: \.offset) { _, s in
                let now = s.status == .inProgress
                let mark = PlanSteps.mark(s.status)
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: mark.symbol)
                        .font(.icon(.small, .medium)).foregroundStyle(now ? Color.ink : .faint).frame(width: 14)
                        .accessibilityLabel(mark.label)
                    Text(s.content).foregroundStyle(now ? Color.ink : s.over ? .faint : .dim).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    package static func mark(_ status: PlanStepStatus?) -> (symbol: String, label: String) {
        switch status {
        case .completed: ("checkmark", L.text("已完成"))
        case .inProgress: ("circle.dotted", L.text("进行中"))
        case .skipped: ("minus", L.text("已跳过"))
        case .failed: ("xmark", L.text("失败"))
        case .pending, nil: ("circle", L.text("未开始"))
        }
    }
}

/// What the suggestions above a composer offer now and which one the keys are on. The composer
/// hands it the arrows, Tab, ↩ and Esc while it is open (`ComposerNav`).
@Observable package final class SuggestionPicker {
    var rows: [Served.Session.Suggestions.Row] = []
    var index = 0
    /// What is shown was offered a letter ago, and what there is for the draft now is on its way.
    var waiting = false
    /// The person took the first one there will be (↩ or Tab while `waiting`).
    @ObservationIgnored var taking = false
    /// The draft the person closed the list on: it stays closed until the draft changes.
    var closedAt: String?

    package init() {}

    func open(for draft: String) -> Bool { !rows.isEmpty && closedAt != draft }

    /// A key from the composer; true when the list took it. Taking a row writes it into the draft.
    package func handle(_ nav: ComposerNav, draft: Binding<String>, caret: Binding<DraftCaret?>) -> Bool {
        guard open(for: draft.wrappedValue) else { return false }
        switch nav {
        case .up: index = (index + rows.count - 1) % rows.count
        case .down: index = (index + 1) % rows.count
        case .accept where waiting: taking = true
        case .accept: take(rows[min(index, rows.count - 1)], draft: draft, caret: caret)
        case .dismiss: closedAt = draft.wrappedValue
        }
        return true
    }

    /// What picking a Janus command does: open its panel over the composer.
    @ObservationIgnored var opened: (Served.Session.JanusCommand) -> Void = { _ in }

    /// Take `row`: a Janus command opens its panel and leaves the draft empty, nothing to send;
    /// anything else is written into the draft.
    func take(_ row: Served.Session.Suggestions.Row, draft: Binding<String>, caret: Binding<DraftCaret?>) {
        if let j = row.janus {
            draft.wrappedValue = ""
            opened(j)
        } else {
            // First: what is offered for the draft then depends on it.
            caret.wrappedValue = DraftCaret(row.completion, at: row.caret)
            draft.wrappedValue = row.completion
        }
    }

    /// The list now shows `rows`.
    func show(_ rows: [Served.Session.Suggestions.Row], waiting: Bool, draft: Binding<String>, caret: Binding<DraftCaret?>) {
        if rows != self.rows { index = 0 }
        self.rows = rows
        self.waiting = waiting
        guard taking, !waiting else { return }
        taking = false
        if let first = rows.first, open(for: draft.wrappedValue) { take(first, draft: draft, caret: caret) }
    }
}

/// Above a composer while typing: the agent's slash commands after `/`, the project's files after `@`,
/// as the server offers them for the draft. ↑ ↓ move, Tab or ↩ takes one, Esc closes the list; a click
/// takes one too.
package struct Suggestions: View {
    let offered: Served.Session.Suggestions?
    @Binding var draft: String
    @Binding var caret: DraftCaret?
    let picker: SuggestionPicker

    package init(offered: Served.Session.Suggestions?, draft: Binding<String>, caret: Binding<DraftCaret?>, picker: SuggestionPicker) {
        self.offered = offered
        _draft = draft
        _caret = caret
        self.picker = picker
    }

    /// What the list is made of.
    private struct Shown: Equatable {
        var rows: [Served.Session.Suggestions.Row] = []
        var note: String?
        var waiting = false
    }

    private var shown: Shown {
        guard let offered else { return Shown() }
        let fits = offered.fits(draft, at: caret)
        // An answer for what was typed before is stale.
        return fits || offered.leads(to: draft, at: caret) ? Shown(rows: offered.rows, note: offered.note, waiting: !fits) : Shown()
    }

    package var body: some View {
        let shown = shown, rows = shown.rows
        let open = !rows.isEmpty && picker.closedAt != draft
        VStack(alignment: .leading, spacing: 0) {
            if open {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 0) {
                            if let note = shown.note {
                                Text(note).font(.note).foregroundStyle(Color.faint).padding(.horizontal, 9).padding(.top, 6).padding(.bottom, 2)
                            }
                            ForEach(Array(rows.enumerated()), id: \.offset) { i, r in
                                if let g = r.group {
                                    Text(g).font(.note).foregroundStyle(Color.faint).padding(.horizontal, 9).padding(.top, i == 0 ? 6 : 10).padding(.bottom, 2)
                                }
                                Button { picker.take(r, draft: $draft, caret: $caret) } label: {
                                    HStack(spacing: 10) {
                                        // A long path is told by its end, a command by its start.
                                        Text(r.label).font(.mono).lineLimit(1).truncationMode(r.from == nil ? .middle : .tail)
                                        if let from = r.from { Text(from).font(.fine).foregroundStyle(Color.faint(on: i == picker.index)).lineLimit(1) }
                                        Text(r.detail).font(.note).foregroundStyle(Color.dim).lineLimit(1)
                                        Spacer(minLength: 0)
                                    }
                                    .padding(.horizontal, 9).padding(.vertical, 6)
                                    .background(i == picker.index ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                                    .contentShape(Rectangle())
                                    .hoverable(Radius.control)
                                }
                                .buttonStyle(.plain)
                                .id(i)
                                .accessibilityAddTraits(i == picker.index ? .isSelected : [])
                            }
                        }
                        .padding(6)
                    }
                    .frame(maxHeight: 260).fixedSize(horizontal: false, vertical: true)
                    .onChange(of: picker.index) { proxy.scrollTo(picker.index) }
                }
            }
        }
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
        .overlay(RoundedRectangle(cornerRadius: Radius.pane).strokeBorder(open ? Color.line2 : .clear))
        .onChange(of: shown, initial: true) { picker.show(rows, waiting: shown.waiting, draft: $draft, caret: $caret) }
        .onChange(of: draft) { if picker.closedAt != nil && picker.closedAt != draft { picker.closedAt = nil } }
    }
}

/// The controls the agent offers for its session (model, effort, mode …), switched while it runs,
/// in the agent's own terms.
struct SessionControls: View {
    let run: RecordModel
    let target: SessionTarget
    let controls: [Served.Session.Control]
    /// The session is open to switch them; otherwise they show greyed while it opens.
    var ready = true

    /// One menu each, laid out by the row they are in.
    var body: some View {
        ForEach(controls) { c in
            ControlMenu(control: c) { value in
                Task { await run.act(.control(target, id: c.id, value: value, via: c.via)) }
            }
            .disabled(!ready)
            .help(ready ? L.text("切换这个会话的\(c.name)，立即生效") : L.text("会话正在打开，打开后可以切换"))
        }
    }
}

/// One session control as a menu: its current choice (a long one, such as a model's full name, ends
/// in "…"), what it is in the hover help, the current one checked in the menu; `set` gets another choice.
package struct ControlMenu: View {
    let control: Served.Session.Control
    let set: (String) -> Void

    package init(control: Served.Session.Control, set: @escaping (String) -> Void) {
        self.control = control
        self.set = set
    }

    package var body: some View {
        OptionMenu(L.short(control.value, 24), help: control.label) {
            Section(control.name) {
                ForEach(control.options, id: \.value) { o in
                    Button { if o.value != control.current { set(o.value) } } label: {
                        if o.value == control.current { Label(o.name, systemImage: "checkmark") } else { Text(o.name) }
                    }
                }
            }
        }
        .accessibilityLabel(control.label)
    }
}

/// A file change an event carries, as removed and added lines with a little context, as the
/// server worked them out (`ServedDiff`); its path over them where nothing above says it.
struct InlineDiff: View {
    var path: String?
    let lines: [(mark: String, text: String)]

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let path { Text(path).font(.mono).foregroundStyle(Color.dim).lineLimit(1).truncationMode(.head).padding(.horizontal, 10).padding(.vertical, 5) }
            ForEach(Array(lines.enumerated()), id: \.offset) { _, l in
                Text(verbatim: "\(l.mark)\(l.text)")
                    .font(.mono)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 10).padding(.vertical, 1)
                    .background((l.mark == "+" ? Color.add : l.mark == "-" ? Color.del : .clear).opacity(0.12))
            }
        }
        .padding(.vertical, 4)
        .background(Color.base, in: RoundedRectangle(cornerRadius: Radius.control))
        .clipShape(RoundedRectangle(cornerRadius: Radius.control))
        .selectable()
    }
}

/// This session's context in the composer's row, as a ring and a number: how full it is, or the
/// last turn's tokens when the agent does not say. Its own numbers, apart from the run's total.
struct ContextMeter: View {
    let usage: Served.Session.Usage
    /// The ring alone, where the row is narrow; the numbers are in its help.
    var ring = false

    var body: some View {
        let u = usage
        HStack(spacing: 5) {
            if let p = u.percent {
                ZStack {
                    Circle().stroke(Color.line2, lineWidth: 2)
                    Circle().trim(from: 0, to: CGFloat(p) / 100).stroke(u.tone.color, style: StrokeStyle(lineWidth: 2, lineCap: .round)).rotationEffect(.degrees(-90))
                }
                .frame(width: 12, height: 12)
            }
            if !ring || u.percent == nil { Text(verbatim: u.meter) }
        }
        .font(.monoFine).foregroundStyle(Color.faint).lineLimit(1).fixedSize()
        .help(u.help)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(u.labels)
    }
}

/// The name of a part inside a panel or a card, over what it holds.
package struct PartTitle: View {
    let text: String
    package init(_ text: String) { self.text = text }

    package var body: some View {
        Text(text).font(.note).foregroundStyle(Color.faint).padding(.top, 6).accessibilityAddTraits(.isHeader)
    }
}
