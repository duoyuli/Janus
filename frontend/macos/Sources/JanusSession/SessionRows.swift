import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The rows of a conversation in turns (`Served.Session.rows`): the agent's line for each turn, its calls
// grouped, its text, the files it changed, and the preview of what it is writing right now.

/// The vertical rhythm of a conversation: a turn's blocks sit close, turns stand apart.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_turns
package enum SessionRhythm {
    /// Before what opens a turn or a section.
    static let round: CGFloat = 20
    /// Between the blocks of one turn: the agent's line, its text, its changed files.
    static let block: CGFloat = 12
    /// Between the lines of a turn's work.
    static let line: CGFloat = 4
    /// The width prose reads well at; wider windows leave the rest empty.
    package static let reading: CGFloat = 780
}

/// The agent's line at the top of its turn: who, and what the turn did. A turn with work folds
/// and opens here; while it runs, the line says what the agent is at, and in the summary the step
/// it is on (`Head.step`), as that call's line words it.
package struct TurnHead: View {
    let run: RecordModel
    let st: Served.Record
    let turn: Served.Session.Head
    /// Nil when the turn has no work to fold, only its reply.
    let open: Bool?
    let toggle: () -> Void

    package var body: some View {
        let w = run.who(turn.member)
        VStack(alignment: .leading, spacing: 6) {
        HStack(spacing: 8) {
            Avatar(initials: w.initials, color: w.color, size: 20, employee: w.employee)
            Text([w.name, w.model].filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 0)
        }
        if let open {
            FoldButton(open: open, action: toggle) {
                line
                Spacer(minLength: 0)
            }
            .accessibilityLabel(open ? L.text("收起这一轮的工作过程") : L.text("展开这一轮的工作过程"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
        } else if turn.running {
            // Just sent, nothing to fold yet: the line still says the agent is at it.
            HStack(spacing: 0) { line; Spacer(minLength: 0) }
        }
        }
    }

    @ViewBuilder private var line: some View {
        if turn.running {
            TimelineView(.periodic(from: .now, by: 1)) { ctx in
                Shimmer(text: summary(now: ctx.date.timeIntervalSince1970 * 1000))
            }
        } else {
            Text(verbatim: summary(now: 0)).font(.callout).foregroundStyle(.secondary).lineLimit(1)
        }
    }

    /// `工作了 2 分 13 秒 · 运行 3 条命令 · 改 1 个文件` as the server wrote it, or
    /// `正在工作 · 35 秒 · 运行 2 条命令 · 正在运行 git log` with the clock running while it runs.
    private func summary(now: Double) -> String {
        guard turn.running else { return turn.summary }
        let step = Self.step(run, st, turn)
        return ([L.text("正在工作 · \(L.dur(max(0, now - turn.start)))"), turn.stats, step].filter { !$0.isEmpty }).joined(separator: " · ")
    }

    /// The step a running turn's line names, as its call's line (or newest frame) words it.
    package static func step(_ run: RecordModel, _ st: Served.Record, _ turn: Served.Session.Head) -> String {
        guard let seq = turn.step, let e = st.event(seq), case .tool(let t)? = st.lines[seq] else { return "" }
        return ToolRow.words(run, t, e)
    }
}

/// Text that is in progress: a light passing over it, as Lody marks what is still happening,
/// instead of a spinner.
struct Shimmer: View {
    let text: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let label = Text(verbatim: text).font(.callout).lineLimit(1)
        if reduceMotion {
            label.foregroundStyle(.secondary)
        } else {
            // The light moves in Core Animation, not in SwiftUI: a frame redrawn by SwiftUI walks
            // the whole window's display list, and a light at 20 frames a second kept a busy run
            // page at a fifth of a core while nothing else changed.
            // The SwiftUI text, unseen, gives the size and the place, so the line lays out and
            // truncates as any other; the light is drawn over it, a little wider so that the
            // two typesetters never part by a fraction of a point.
            label.hidden()
                .overlay(alignment: .leading) { ShimmerLabel(text: text).padding(.trailing, -4) }
                .accessibilityElement().accessibilityLabel(text)
        }
    }
}

/// `Shimmer`'s moving light: the text in the secondary color, and over it the same text in the
/// primary color behind a gradient mask that Core Animation sweeps across, so no frame of it
/// runs on the main thread.
private struct ShimmerLabel: NSViewRepresentable {
    let text: String

    func makeNSView(context: Context) -> ShimmerView { ShimmerView() }

    func updateNSView(_ view: ShimmerView, context: Context) { view.text = text }

    /// The place `Shimmer`'s unseen text holds.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: ShimmerView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions()
    }
}

/// Layers this view owns (a layer-hosting view): the text twice, and the mask on the second.
final class ShimmerView: NSView {
    private let base = CATextLayer()
    private let lit = CATextLayer()
    private let band = CAGradientLayer()
    /// How long the light takes to cross (seconds).
    static let period: CFTimeInterval = 1.6

    var text = "" {
        didSet { if text != oldValue { paint() } }
    }

    init() {
        super.init(frame: .zero)
        layer = CALayer()
        wantsLayer = true
        for t in [base, lit] {
            t.truncationMode = .end
            t.isWrapped = false
            t.alignmentMode = .left
            layer?.addSublayer(t)
        }
        band.colors = [NSColor.clear.cgColor, NSColor.black.cgColor, NSColor.clear.cgColor]
        band.startPoint = CGPoint(x: 0, y: 0.5)
        band.endPoint = CGPoint(x: 1, y: 0.5)
        band.locations = [0, 0, 0]
        lit.mask = band
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    /// The text in the two colors of the appearance it shows in, at the screen's scale. The colors
    /// are resolved here, in that appearance: a system color left dynamic resolves when the layer
    /// draws, in the default light appearance, and drew the text black on a dark window.
    private func paint() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let font = NSFont.preferredFont(forTextStyle: .callout)
        let scale = window?.backingScaleFactor ?? 2
        for (t, color) in [(base, NSColor.secondaryLabelColor), (lit, NSColor.labelColor)] {
            var resolved = color.cgColor
            effectiveAppearance.performAsCurrentDrawingAppearance { resolved = color.cgColor }
            let fixed = NSColor(cgColor: resolved) ?? color
            t.string = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: fixed])
            t.contentsScale = scale
        }
        CATransaction.commit()
    }

    /// SwiftUI sizes the view without asking it to lay out: the layers follow here.
    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for l in [base, lit, band] { l.frame = bounds }
        CATransaction.commit()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        paint()
    }

    /// The sweep runs while the view is in a window; a layer leaving one drops its animations.
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        band.removeAllAnimations()
        guard window != nil else { return }
        paint()
        let sweep = CABasicAnimation(keyPath: "locations")
        sweep.fromValue = [-0.25, 0, 0.25]
        sweep.toValue = [0.75, 1, 1.25]
        sweep.duration = Self.period
        sweep.repeatCount = .infinity
        sweep.isRemovedOnCompletion = false
        band.add(sweep, forKey: "sweep")
    }
}

/// Calls and thinking in a row. More than one shows as a line of what they did that opens to
/// every call; one call is just its own line.
struct ActivityRow: View {
    let run: RecordModel
    let events: [Event]
    /// The calls drawn at first, the newest: at the detail level a session has many groups, some
    /// of hundreds of calls, and building them held the run page as it opened and as the person
    /// switched sessions (a subtask's twelve groups: 157 ms longest stall with 40, 96 ms with 6). A
    /// group only a couple longer shows whole rather than behind a button for two calls.
    static let shown = 6
    static let slack = 2

    /// How many of a group's `count` calls wait behind the button, unless the person asked for
    /// `all` of them.
    static func hidden(_ count: Int, all: Bool) -> Int {
        all || count <= shown + slack ? 0 : count - shown
    }
    @Local private var all = false
    /// Nil: every call shows, under no line of its own.
    let open: Bool?
    /// `运行 2 条命令 · 读 1 个文件 · 思考`, as the server wrote it.
    let summary: String
    let st: Served.Record
    let toggle: () -> Void

    var body: some View {
        if events.count == 1, let e = events.first {
            line(e)
        } else if open == nil {
            VStack(alignment: .leading, spacing: SessionRhythm.line) { calls }
        } else {
            let open = open ?? true
            VStack(alignment: .leading, spacing: SessionRhythm.line) {
                FoldButton(open: open, action: toggle) {
                    Text(verbatim: summary).font(.callout).foregroundStyle(.secondary).lineLimit(1)
                    Spacer(minLength: 0)
                }
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                if open {
                    VStack(alignment: .leading, spacing: SessionRhythm.line) { calls }
                    .padding(.leading, 12)
                    .overlay(alignment: .leading) { Rectangle().fill(Color.line).frame(width: 1).padding(.leading, 8) }
                }
            }
        }
    }

    /// Its calls, or while the view that brings them is on its way (just opened), a line saying so.
    @ViewBuilder private var calls: some View {
        if events.isEmpty {
            HStack(spacing: 6) {
                ProgressView().controlSize(.mini)
                Text(L.text("正在读取…")).font(.callout).foregroundStyle(.secondary)
            }
        } else {
            let hidden = Self.hidden(events.count, all: all)
            if hidden > 0 {
                Button(L.text("显示更早的 \(hidden) 次调用")) { all = true }.buttonStyle(.link).font(.callout)
            }
            ForEach(events[hidden...]) { line($0) }
        }
    }

    @ViewBuilder private func line(_ e: Event) -> some View {
        switch e.type {
        // A thought, and a skill the agent read, among its calls: as their lines say.
        case .memberThought, .skillUsed: SessionItem(run: run, st: st, e: e)
        default: ToolRow(run: run, st: st, e: e)
        }
    }

}

/// The agent's thinking once on record: one line, how long it thought (`想了 12 秒`, as the server
/// words it), all of it a click away. Stays open once the person opens it.
struct ThoughtLine: View {
    let text: String
    let label: String
    @Local private var open = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            FoldButton(open: open) { withAnimation(Motion.quick(reduceMotion)) { open.toggle() } } label: {
                Text(verbatim: label).font(.callout).foregroundStyle(.secondary)
                Spacer(minLength: 0)
            }
            .help(open ? L.text("收起思考") : L.text("展开思考"))
            .accessibilityLabel(L.text("思考"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                Text(verbatim: text.trimmingCharacters(in: .whitespacesAndNewlines))
                    .font(.callout).italic().foregroundStyle(.secondary)
                    .padding(.leading, 24)
                    .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
                    .selectable()
            }
        }
    }
}

/// The agent's own words: the reply that ended a turn in full colour, what it said along the
/// way quieter. Full width like a document, not a chat bubble.
struct TextRow: View {
    let events: [Event]
    let reply: Bool
    /// An earlier turn's long reply in the summary: its opening until the person opens it.
    var folded: Served.Session.Folded?
    var toggle: () -> Void = {}

    var body: some View {
        // Pieces keep their own whitespace (code blocks may be cut anywhere): join them as they came.
        let words = folded.flatMap { $0.open ? nil : $0.text }
            ?? events.map { $0.data["text"].str }.joined().trimmingCharacters(in: .whitespacesAndNewlines)
        if !words.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                MarkdownText(text: words)
                    .foregroundStyle(reply ? Color.primary : Color.aside)
                if let folded { WholeToggle(open: folded.open, action: toggle) }
            }
            .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
        }
    }
}

/// Under a reply or a result the summary shows in brief: 「显示全文」, and once open, 「收起」.
struct WholeToggle: View {
    let open: Bool
    let action: () -> Void

    var body: some View {
        Button(open ? L.text("收起") : L.text("显示全文"), action: action)
            .buttonStyle(.link).font(.callout)
            .help(open ? L.text("收回到开头一段") : L.text("显示完整内容"))
    }
}

/// While a session's turn runs, the last line of its conversation: a spinner, and while the agent
/// thinks, the newest of its thinking, at most `height` tall, its top fading out. Bounded so the
/// conversation moves by a few lines at most when the thought goes on record and folds to one
/// line (`ThoughtLine`), instead of jumping at every step of the agent's work.
// @project-doc docs/architecture/20261213-macos_session_card.md#live_preview
struct WorkingLine: View {
    let thought: String
    /// Four lines of the callout font.
    static let height: CGFloat = 72

    var body: some View {
        let t = thought.trimmingCharacters(in: .whitespacesAndNewlines)
        HStack(alignment: .top, spacing: 6) {
            ProgressView().controlSize(.mini).frame(height: 18)
            if !t.isEmpty {
                let words = Text(verbatim: t).font(.callout).italic().foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                // Whole while it fits; past that, its newest lines under a fade.
                ViewThatFits(in: .vertical) {
                    words
                    words.frame(height: Self.height, alignment: .bottom).clipped()
                        .mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black, location: 0.4)], startPoint: .top, endPoint: .bottom))
                }
                .frame(maxHeight: Self.height)
            }
        }
        .frame(maxWidth: SessionRhythm.reading, minHeight: 18, alignment: .leading)
    }
}

/// The files a turn changed, under its reply: each with its lines added and removed, the change
/// itself a click away.
struct EditsCard: View {
    let files: [Served.Session.EditedFile]
    /// The lines of each change, by event seq (`Served.Record.diffs`).
    let diffs: [Int: [ServedDiff]]
    let workdir: String
    @Local private var shown: Set<String> = []
    @Local private var all = false

    var body: some View {
        let added = files.reduce(0) { $0 + $1.added }, removed = files.reduce(0) { $0 + $1.removed }
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(verbatim: L.text("改了 \(files.count) 个文件")).font(.callout.weight(.medium))
                Spacer()
                Counts(added: added, removed: removed)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            ForEach(Array((all ? files : Array(files.prefix(4))).enumerated()), id: \.offset) { _, f in
                Divider()
                Button { if shown.contains(f.path) { shown.remove(f.path) } else { shown.insert(f.path) } } label: {
                    HStack(spacing: 8) {
                        let rel = L.inTeam(f.path, workdir)
                        Text(verbatim: (rel as NSString).lastPathComponent).font(.system(.callout, design: .monospaced)).lineLimit(1)
                        Text(verbatim: (rel as NSString).deletingLastPathComponent).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.head)
                        Spacer(minLength: 8)
                        Counts(added: f.added, removed: f.removed)
                    }
                    .padding(.horizontal, 12).padding(.vertical, 6)
                    .contentShape(Rectangle())
                    .hoverable(0)
                }
                .buttonStyle(.plain)
                .help(L.tilde(f.path))
                if shown.contains(f.path) {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(f.changes.enumerated()), id: \.offset) { _, c in
                            if let list = diffs[c.seq], c.index < list.count { InlineDiff(path: L.tilde(f.path), lines: list[c.index].lines) }
                        }
                    }
                    .padding(.horizontal, 12).padding(.bottom, 8)
                }
            }
            if files.count > 4 && !all {
                Divider()
                Button { all = true } label: {
                    Label(L.text("还有 \(files.count - 4) 个"), systemImage: "chevron.down").font(.caption).frame(maxWidth: .infinity).padding(.vertical, 6).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line))
        .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
    }
}

/// `+42 −10` in the colours of a diff.
struct Counts: View {
    let added: Int
    let removed: Int
    var body: some View {
        HStack(spacing: 4) {
            Text(verbatim: "+\(added)").foregroundStyle(Tone.green.color)
            Text(verbatim: "−\(removed)").foregroundStyle(Tone.red.color)
        }
        .font(.caption.monospacedDigit())
    }
}
