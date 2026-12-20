import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The agent's plan, as its own interface shows it: a checklist above the conversation, folded
/// to one line once every step is done.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_view
struct PlanStrip: View {
    let steps: [Served.Session.Step]
    @Local private var open = true

    var body: some View {
        if !steps.isEmpty {
            let done = steps.filter { $0.status == .completed }.count
            VStack(alignment: .leading, spacing: 4) {
                FoldButton(open: open) { open.toggle() } label: {
                    Text(L.text("计划")).font(.caption.weight(.semibold))
                    Text(verbatim: "\(done)/\(steps.count)").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                    if !open, let now = steps.first(where: { $0.status == .inProgress }) { Text(now.content).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                    Spacer()
                }
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                // A long plan scrolls in its place, below the conversation's share of the card.
                if open {
                    Yielding {
                        VStack(alignment: .leading, spacing: 4) {
                            ForEach(Array(steps.enumerated()), id: \.offset) { _, s in
                                HStack(alignment: .firstTextBaseline, spacing: 7) {
                                    let done = s.status == .completed, now = s.status == .inProgress
                                    Image(systemName: done ? "checkmark.circle.fill" : now ? "circle.dotted" : "circle")
                                        .font(.caption).foregroundStyle(done ? Color.secondary : now ? Color.accent : Color.secondary.opacity(0.6))
                                        .accessibilityLabel(done ? L.text("已完成") : now ? L.text("进行中") : L.text("未开始"))
                                    Text(s.content).font(.callout)
                                        .strikethrough(done, color: .secondary)
                                        .foregroundStyle(done ? Color.secondary : Color.primary)
                                }
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.soft)
            .onAppear { open = done < steps.count }
            Divider()
        }
    }
}

/// What the suggestions above a composer offer now and which one the keys are on. The composer
/// hands it the arrows, Tab, ↩ and Esc while it is open (`ComposerNav`).
@Observable final class SuggestionPicker {
    var rows: [Served.Session.Suggestions.Row] = []
    var index = 0
    /// The draft the person closed the list on: it stays closed until the draft changes.
    var closedAt: String?

    func open(for draft: String) -> Bool { !rows.isEmpty && closedAt != draft }

    /// A key from the composer; true when the list took it. Taking a row writes it into the draft.
    func handle(_ nav: ComposerNav, draft: Binding<String>) -> Bool {
        guard open(for: draft.wrappedValue) else { return false }
        switch nav {
        case .up: index = (index + rows.count - 1) % rows.count
        case .down: index = (index + 1) % rows.count
        case .accept: take(rows[min(index, rows.count - 1)], draft: draft)
        case .dismiss: closedAt = draft.wrappedValue
        }
        return true
    }

    /// What picking a Janus command does: open its panel over the composer.
    @ObservationIgnored var opened: (Served.Session.JanusCommand) -> Void = { _ in }

    /// Take `row`: a Janus command opens its panel and leaves the draft empty, nothing to send;
    /// anything else is written into the draft.
    func take(_ row: Served.Session.Suggestions.Row, draft: Binding<String>) {
        if let j = row.janus {
            draft.wrappedValue = ""
            opened(j)
        } else {
            draft.wrappedValue = row.completion
        }
    }
}

/// Above the composer while typing: the agent's slash commands after `/`, working-directory files after `@`,
/// as the server offers them for the draft (`GET /api/runs/{id}/suggest`). ↑ ↓ move, Tab or ↩
/// takes one, Esc closes the list; a click takes one too.
struct Suggestions: View {
    let run: RecordModel
    let target: SessionTarget
    @Binding var draft: String
    let picker: SuggestionPicker

    var body: some View {
        // Only what was offered for this very draft: an answer for an earlier one is stale.
        let offered = run.suggestions[target].flatMap { $0.draft == draft ? $0 : nil }
        let rows = offered?.rows ?? []
        let open = !rows.isEmpty && picker.closedAt != draft
        VStack(alignment: .leading, spacing: 0) {
            if open {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 0) {
                            if let note = offered?.note {
                                Text(note).font(.caption).foregroundStyle(.secondary).padding(.horizontal, 10).padding(.top, 6).padding(.bottom, 2)
                            }
                            ForEach(Array(rows.enumerated()), id: \.offset) { i, r in
                                if let g = r.group {
                                    Text(g).font(.caption2.weight(.semibold)).foregroundStyle(.secondary).padding(.horizontal, 10).padding(.top, i == 0 ? 6 : 10).padding(.bottom, 2)
                                }
                                Button { picker.take(r, draft: $draft) } label: {
                                    HStack(spacing: 10) {
                                        Text(r.label).font(.system(.callout, design: .monospaced)).lineLimit(1)
                                        if let from = r.from { Text(from).font(.caption2).foregroundStyle(.secondary).lineLimit(1) }
                                        Text(r.detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                        Spacer()
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 6)
                                    .background(i == picker.index ? Color.accentColor.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                                    .contentShape(Rectangle())
                                    .hoverable(Radius.control)
                                }
                                .buttonStyle(.plain)
                                .id(i)
                                .accessibilityAddTraits(i == picker.index ? .isSelected : [])
                            }
                        }
                        .padding(4)
                    }
                    .frame(maxHeight: 260)
                    .onChange(of: picker.index) { proxy.scrollTo(picker.index) }
                }
            }
        }
        .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
        .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(open ? Color.line : .clear))
        .onChange(of: rows, initial: true) {
            picker.rows = rows
            picker.index = 0
        }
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

/// One session control as a menu: its name in grey and its current choice (a long one, such as a
/// model's full name, ends in "…"), the current one checked in the menu; `set` gets another choice.
package struct ControlMenu: View {
    let control: Served.Session.Control
    let set: (String) -> Void

    package init(control: Served.Session.Control, set: @escaping (String) -> Void) {
        self.control = control
        self.set = set
    }

    package var body: some View {
        Menu {
            ForEach(control.options, id: \.value) { o in
                Button { if o.value != control.current { set(o.value) } } label: {
                    if o.value == control.current { Label(o.name, systemImage: "checkmark") } else { Text(o.name) }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Text(verbatim: control.name).foregroundStyle(.secondary)
                Text(verbatim: control.value).foregroundStyle(.primary).truncationMode(.tail).frame(maxWidth: 120, alignment: .leading)
                Image(systemName: "chevron.down").font(.system(size: 8, weight: .semibold)).foregroundStyle(.secondary)
            }
            .font(.system(size: 12)).lineLimit(1)
            .padding(.horizontal, 5).padding(.vertical, 3)
            .hoverGround()
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
        .accessibilityLabel(control.label)
    }
}

/// A file change an event carries, as removed and added lines with a little context, as the
/// server worked them out (`ServedDiff`).
struct InlineDiff: View {
    let path: String
    let lines: [(mark: String, text: String)]

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(path).font(.system(size: 11, design: .monospaced).weight(.semibold)).padding(.horizontal, 8).padding(.vertical, 4)
            ForEach(Array(lines.enumerated()), id: \.offset) { _, l in
                Text(verbatim: "\(l.mark)\(l.text)")
                    .font(.system(size: 11, design: .monospaced))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 8)
                    .background((l.mark == "+" ? Tone.green.color : l.mark == "-" ? Tone.red.color : .clear).opacity(0.1))
            }
        }
        .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
        .clipShape(RoundedRectangle(cornerRadius: Radius.control))
        .selectable()
    }
}

/// This session's context in the composer's row, as a ring and a number: how full it is, or the
/// last turn's tokens when the agent does not say. Its own numbers, apart from the run's total.
struct ContextMeter: View {
    let usage: Served.Session.Usage

    var body: some View {
        let u = usage
        HStack(spacing: 5) {
            if let p = u.percent {
                ZStack {
                    Circle().stroke(Color.secondary.opacity(0.25), lineWidth: 2)
                    Circle().trim(from: 0, to: CGFloat(p) / 100).stroke(u.tone.color, style: StrokeStyle(lineWidth: 2, lineCap: .round)).rotationEffect(.degrees(-90))
                }
                .frame(width: 12, height: 12)
            }
            Text(verbatim: u.meter)
        }
        .font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(1)
        .help(u.help)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(u.labels)
    }
}
