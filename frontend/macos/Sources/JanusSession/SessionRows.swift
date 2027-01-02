import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The rows of a conversation in turns (`Served.Session.rows`): the agent's line for each turn, its calls
// grouped, its text, the files it changed, and the preview of what it is writing right now.

/// The vertical rhythm of a conversation: a turn's blocks sit close, turns stand apart.
package enum SessionRhythm {
    /// Before what opens a turn or a section.
    static let round: CGFloat = 20
    /// Between the blocks of one turn: the agent's line, its text, its changed files.
    static let block: CGFloat = 10
    /// Between the lines of a turn's work.
    static let line: CGFloat = 4
    /// The width a conversation reads well at, in the middle of a wider window.
    package static let reading: CGFloat = 720
}

/// The top of an agent's turn: who it is, and one line of what the turn did, which folds and opens
/// its work. While it runs, the line says what the agent is at, and in the summary the step it is on
/// (`Head.step`), as that call's line words it.
package struct TurnHead: View {
    let run: RecordModel
    let st: Served.Record
    let target: SessionTarget
    let turn: Served.Session.Head
    /// Since when a running turn has sent nothing.
    var quiet: SessionQuiet?
    /// Nil when the turn has no work to fold, only its reply.
    let open: Bool?
    /// The person reads further up (`RecordModel.hold`): the line stays once the turn is over, so that what is under it does not move.
    var held = false
    let toggle: () -> Void

    package var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Speaker(who: run.who(turn.member))
            if let open {
                FoldLine(open: open, action: toggle) { line }
                    .accessibilityLabel(open ? L.text("收起这一轮的工作过程") : L.text("展开这一轮的工作过程"))
            } else if turn.running || held {
                // Just sent, nothing to fold yet: the line still says the agent is at it.
                line
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// `工作了 2 分 13 秒 · 运行 3 条命令 · 改 1 个文件` as the server wrote it, or how far a running turn is.
    @ViewBuilder private var line: some View {
        if turn.running {
            RunningLine(run: run, st: st, target: target, turn: turn, quiet: quiet, open: open == true)
        } else {
            Text(verbatim: turn.summary).font(.note).lineLimit(1)
        }
    }

    /// The step a running turn's line names, as its call's line (or newest frame) words it, and whose approval it
    /// waits for, empty for none.
    static func at(_ run: RecordModel, _ st: Served.Record, _ turn: Served.Session.Head) -> (words: String, waits: String) {
        guard let seq = turn.step, let e = st.event(seq) else { return ("", "") }
        switch st.lines[seq] {
        case .tool(let t)?: return (ToolRow.words(run, t, e), t.asks)
        case .subagent(let s)?: return (SubagentRow.words(run, s), s.state == .asking ? s.badge?.text ?? "" : "")
        default: return ("", "")
        }
    }

    /// Both in one.
    package static func step(_ run: RecordModel, _ st: Served.Record, _ turn: Served.Session.Head) -> String {
        let at = at(run, st, turn)
        return [at.words, at.waits].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// What a running turn is at, the clock running: `正在工作 · 35 秒 · 运行 2 条命令 · 正在运行 git log`, or what the agent
/// calls its thinking where its steps are in view under it (`open`) or there is none to name, and since when nothing came. At the top of the turn (`TurnHead`), and without its counts at the end of the page once
/// that is out of view (`LiveRow`).
struct RunningLine: View {
    let run: RecordModel
    let st: Served.Record
    let target: SessionTarget
    let turn: Served.Session.Head
    var quiet: SessionQuiet?
    var counts = true
    /// The turn's work is in view under the line.
    var open = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let now = ctx.date.timeIntervalSince1970 * 1000
            let at = TurnHead.at(run, st, turn)
            HStack(spacing: 8) {
                // Where there is no room for all of it, what it is at is cut short: whom it waits for is what the
                // person looks for, and no light passes over that, as nothing moves until they answer.
                HStack(spacing: 4) {
                    Shimmer(text: words(at, now: now))
                    if !at.waits.isEmpty { Text(verbatim: "· \(at.waits)").font(.note).foregroundStyle(Color.faint).lineLimit(1).layoutPriority(1) }
                }
                if let quiet, let words = quiet.line(at: now) {
                    Text(verbatim: words).font(.note).foregroundStyle(Color.faint).lineLimit(1).help(quiet.help)
                }
            }
        }
    }

    private func words(_ at: (words: String, waits: String), now: Double) -> String {
        // A call that waits for approval is what it is at, whatever it thought before.
        let heading = at.waits.isEmpty ? run.preview[target.label]?.heading ?? turn.heading ?? "" : ""
        let rest = open && !heading.isEmpty ? [heading] : [counts ? turn.stats : "", at.words.isEmpty ? heading : at.words]
        return ([L.text("正在工作 · \(L.dur(max(0, now - turn.start)))")] + rest).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// All the line says, at `now`.
    func said(now: Double) -> String {
        let at = TurnHead.at(run, st, turn)
        return [words(at, now: now), at.waits].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// Text that is in progress: a light passing over it, as Lody marks what is still happening,
/// instead of a spinner.
struct Shimmer: View {
    let text: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let label = Text(verbatim: text).font(.note).lineLimit(1)
        if reduceMotion {
            label.foregroundStyle(Color.dim)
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

/// `Shimmer`'s moving light: the text in grey, and over it the same text in ink behind a gradient
/// mask that Core Animation sweeps across, so no frame of it runs on the main thread.
private struct ShimmerLabel: NSViewRepresentable {
    let text: String

    func makeNSView(context: Context) -> ShimmerView { ShimmerView() }

    func updateNSView(_ view: ShimmerView, context: Context) { view.text = text }

    /// The place `Shimmer`'s unseen text holds.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: ShimmerView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions()
    }
}

/// One line of text, cut with an ellipsis where it does not fit. `CATextLayer` draws nothing at
/// all for an attributed string it has to cut.
final class LineLayer: CALayer {
    var string = NSAttributedString() {
        didSet { setNeedsDisplay() }
    }

    override init() {
        super.init()
        needsDisplayOnBoundsChange = true
    }

    /// Core Animation copies a layer to show it.
    override init(layer: Any) {
        super.init(layer: layer)
        if let l = layer as? LineLayer { string = l.string }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func draw(in ctx: CGContext) {
        guard string.length > 0 else { return }
        let whole = CTLineCreateWithAttributedString(string)
        let dots = CTLineCreateWithAttributedString(NSAttributedString(string: "…", attributes: string.attributes(at: 0, effectiveRange: nil)))
        let line = CTLineCreateTruncatedLine(whole, bounds.width, .end, dots) ?? whole
        var (up, down) = (CGFloat.zero, CGFloat.zero)
        CTLineGetTypographicBounds(line, &up, &down, nil)
        // Centered on the place of the unseen text, whose height is this font's.
        ctx.textPosition = CGPoint(x: 0, y: (bounds.height - up - down) / 2 + down)
        CTLineDraw(line, ctx)
    }
}

/// Layers this view owns (a layer-hosting view): the text twice, and the mask on the second.
final class ShimmerView: NSView {
    private let base = LineLayer()
    private let lit = LineLayer()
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
        layer?.addSublayer(base)
        layer?.addSublayer(lit)
        band.colors = [NSColor.clear.cgColor, NSColor.black.cgColor, NSColor.clear.cgColor]
        band.startPoint = CGPoint(x: 0, y: 0.5)
        band.endPoint = CGPoint(x: 1, y: 0.5)
        band.locations = [0, 0, 0]
        lit.mask = band
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    /// The text in the two colors of the appearance it shows in, at the screen's scale. The colors
    /// are resolved here, in that appearance: a color left dynamic resolves when the layer
    /// draws, in the default light appearance, and drew the text black on a dark window.
    private func paint() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let font = Typeface.note
        let scale = window?.backingScaleFactor ?? 2
        for (t, color) in [(base, NSColor(Color.faint)), (lit, NSColor(Color.ink))] {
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
                FoldLine(open: open, action: toggle) { Text(verbatim: summary).lineLimit(1) }
                if open {
                    VStack(alignment: .leading, spacing: SessionRhythm.line) { calls }.padding(.leading, 17)
                }
            }
        }
    }

    /// Its calls, or while the view that brings them is on its way (just opened), a line saying so.
    @ViewBuilder private var calls: some View {
        if events.isEmpty {
            HStack(spacing: 6) {
                ProgressView().controlSize(.mini)
                Text(L.text("正在读取…")).font(.note).foregroundStyle(Color.faint)
            }
        } else {
            let hidden = Self.hidden(events.count, all: all)
            if hidden > 0 {
                Button(L.text("显示更早的 \(hidden) 次调用")) { all = true }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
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

    var body: some View {
        Fold(label) {
            Text(verbatim: text.trimmingCharacters(in: .whitespacesAndNewlines))
                .font(.note).italic().foregroundStyle(Color.dim)
                .fixedSize(horizontal: false, vertical: true)
                .selectable()
        }
        .accessibilityLabel(L.text("思考"))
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
                    .foregroundStyle(reply ? Color.ink : Color.dim)
                if let folded { WholeToggle(open: folded.open, action: toggle) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Under a reply the summary shows in brief: 「显示全文」, and once open, 「收起」.
struct WholeToggle: View {
    let open: Bool
    let action: () -> Void

    var body: some View {
        Button(open ? L.text("收起") : L.text("显示全文"), action: action)
            .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
            .help(open ? L.text("收回到开头一段") : L.text("显示完整内容"))
    }
}

/// While a session's turn runs, the last line of its conversation: a spinner, and while the agent
/// thinks, the newest of its thinking, at most `height` tall, its top fading out. Bounded so the
/// conversation moves by a few lines at most when the thought goes on record and folds to one
/// line (`ThoughtLine`), instead of jumping at every step of the agent's work.
struct WorkingLine: View {
    let thought: String
    /// Three and a half lines of the note font. What takes the thought's place on record (its own
    /// folded line and the call it led to) is no shorter than the lines this gives up, so the
    /// conversation never shrinks there and the view at its end never moves back up.
    static let height: CGFloat = 56

    var body: some View {
        let t = thought.trimmingCharacters(in: .whitespacesAndNewlines)
        HStack(alignment: .top, spacing: 6) {
            ProgressView().controlSize(.mini).frame(height: 18)
            if !t.isEmpty {
                let words = Text(verbatim: t).font(.note).italic().foregroundStyle(Color.dim)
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
        .frame(maxWidth: .infinity, minHeight: 18, alignment: .leading)
    }
}

/// The files a turn changed, under its reply: each with its lines added and removed, the change
/// itself a click away.
struct EditsCard: View {
    let run: RecordModel
    let files: [Served.Session.EditedFile]
    /// The lines of each change, by event seq (`Served.Record.diffs`).
    let diffs: [Int: [ServedDiff]]
    let workdir: String
    @Local private var all = false

    var body: some View {
        let added = files.reduce(0) { $0 + $1.added }, removed = files.reduce(0) { $0 + $1.removed }
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(verbatim: L.text("改了 \(files.count) 个文件")).font(.note).foregroundStyle(Color.dim)
                Counts(added: added, removed: removed)
                Spacer(minLength: 8)
                Button(L.text("看改动")) { run.showChanges() }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
            }
            .padding(.vertical, 7)
            ForEach(Array((all ? files : Array(files.prefix(4))).enumerated()), id: \.offset) { _, f in
                EditedFileRow(file: f, diffs: diffs, workdir: workdir)
            }
            if files.count > 4 && !all {
                Button(L.text("还有 \(files.count - 4) 个")) { all = true }
                    .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim).padding(.vertical, 7)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// One file someone changed, its changes under it once opened.
struct EditedFileRow: View {
    let file: Served.Session.EditedFile
    let diffs: [Int: [ServedDiff]]
    let workdir: String
    @Local private var open: Bool

    init(file: Served.Session.EditedFile, diffs: [Int: [ServedDiff]], workdir: String, open: Bool = false) {
        self.file = file
        self.diffs = diffs
        self.workdir = workdir
        _open = Local(initialValue: open)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            FileLine(path: L.inTeam(file.path, workdir), added: file.added, removed: file.removed, open: open) { open.toggle() }
                .help(L.tilde(file.path))
            if open {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(file.changes.enumerated()), id: \.offset) { _, c in
                        if let list = diffs[c.seq], c.index < list.count {
                            InlineDiff(file: list[c.index].path, lines: list[c.index].lines).equatable()
                            if list[c.index].rest > 0 { LinesLeftOut(count: list[c.index].rest) }
                        }
                    }
                }
                .padding(.bottom, 8)
            }
        }
    }
}

/// A changed file in a list: its path, the name standing out, and how many lines came and went.
struct FileLine: View {
    let path: String
    let added: Int
    let removed: Int
    var note = ""
    let open: Bool
    let action: () -> Void
    @Local private var probe = UUID()

    var body: some View {
        FoldLine(open: open, action: action) {
            let dir = (path as NSString).deletingLastPathComponent
            (Text(verbatim: dir.isEmpty ? "" : dir + "/").foregroundStyle(Color.faint) + Text(verbatim: (path as NSString).lastPathComponent).foregroundStyle(Color.ink))
                .font(.mono).lineLimit(1).truncationMode(.head)
            Spacer(minLength: 8)
            if note.isEmpty { Counts(added: added, removed: removed) } else { Text(note).font(.fine) }
        }
        .probedButton(path, id: probe, action: action)
        .padding(.vertical, 7)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
    }
}

/// `+42 −10` in the colours of a diff.
struct Counts: View {
    let added: Int
    let removed: Int
    var body: some View {
        HStack(spacing: 5) {
            Text(verbatim: "+\(added)").foregroundStyle(Color.add)
            Text(verbatim: "−\(removed)").foregroundStyle(Color.del)
        }
        .font(.mono).fixedSize()
    }
}
