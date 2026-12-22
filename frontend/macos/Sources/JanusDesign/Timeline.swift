import JanusBase
import SwiftUI

/// Who worked on what, when: a row for each person with their stretches of work as blocks in their
/// color, a line down from the lead at each hand-out, the present as a line across them all, and
/// the time over it. Where nobody worked for long, a band stands for all of it. Folded, the time's line stays, with everyone's stretches drawn small on it. The
/// mark of a team's session, kept over it while the team works.
package struct Timeline: View {
    package struct Block: Identifiable, Hashable {
        package enum Look { case working, waiting, asking, done, cut }
        package let id: String
        package let title: String
        package let from: Double
        /// When it ended; nil while it goes on.
        package let to: Double?
        package let look: Look
        /// Whether the lead handed it out just then: the first stretch of a try of a subtask.
        package let handedOut: Bool
        /// Where it stands, for the hover help and VoiceOver.
        package let status: String
        package init(id: String, title: String, from: Double, to: Double?, look: Look, handedOut: Bool, status: String) {
            self.id = id
            self.title = title
            self.from = from
            self.to = to
            self.look = look
            self.handedOut = handedOut
            self.status = status
        }
    }

    package struct Row: Identifiable, Hashable {
        package let id: String
        package let person: Person
        package let name: String
        package let blocks: [Block]
        package init(id: String, person: Person, name: String, blocks: [Block]) {
            self.id = id
            self.person = person
            self.name = name
            self.blocks = blocks
        }
    }

    package struct Tick: Hashable {
        package let at: Double
        package let label: String
        package init(at: Double, label: String) {
            self.at = at
            self.label = label
        }
    }

    /// A long stretch in which nobody worked, as wide as `shown` of the time beside it.
    package struct Gap: Hashable {
        package let from, to, shown: Double
        /// How long it was.
        package let label: String
        package init(from: Double, to: Double, shown: Double, label: String) {
            self.from = from
            self.to = to
            self.shown = shown
            self.label = label
        }
    }

    let rows: [Row]
    let ticks: [Tick]
    let gaps: [Gap]
    let from: Double
    let to: Double
    /// Whether time goes on: the present is drawn and moves.
    let live: Bool
    let selected: String?
    let folded: Bool
    let fold: () -> Void
    let pickBlock: (Row, Block) -> Void
    let pickRow: (Row) -> Void
    package init(rows: [Row], ticks: [Tick], gaps: [Gap], from: Double, to: Double, live: Bool, selected: String?,
                 folded: Bool, fold: @escaping () -> Void, pickBlock: @escaping (Row, Block) -> Void, pickRow: @escaping (Row) -> Void) {
        self.rows = rows
        self.ticks = ticks
        self.gaps = gaps
        self.from = from
        self.to = to
        self.live = live
        self.selected = selected
        self.folded = folded
        self.fold = fold
        self.pickBlock = pickBlock
        self.pickRow = pickRow
    }

    static let names: CGFloat = 132
    static let height: CGFloat = 28
    /// The line with the time, and the padding round it all.
    static let head: CGFloat = 22, inset: CGFloat = 6

    /// How high it is with `rows` people.
    package static func height(rows: Int, folded: Bool) -> CGFloat {
        head + inset * 2 + (folded ? 0 : CGFloat(rows) * height)
    }

    package var body: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                Button(action: fold) {
                    HStack(spacing: 8) {
                        DisclosureChevron(open: !folded)
                        Text(L.text("时间线")).font(.note).foregroundStyle(Color.dim)
                        Spacer(minLength: 0)
                    }
                    .frame(width: Self.names, height: Self.head)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(folded ? L.text("展开时间线") : L.text("收起时间线"))
                .accessibilityLabel(folded ? L.text("展开时间线") : L.text("收起时间线"))
                ForEach(folded ? [] : rows) { row in
                    Button { pickRow(row) } label: {
                        HStack(spacing: 8) {
                            Face(row.person, size: 18)
                            Text(row.name).font(.note).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.trailing, 10)
                        .frame(width: Self.names, height: Self.height)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            if live {
                TimelineView(.periodic(from: .now, by: 1)) { context in lanes(now: context.date.timeIntervalSince1970 * 1000) }
            } else {
                lanes(now: nil)
            }
        }
        .padding(.horizontal, 14).padding(.vertical, Self.inset)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L.text("谁在什么时候做什么"))
    }

    private func lanes(now: Double?) -> some View {
        GeometryReader { g in
            let scale = Scale(from: from, to: to, gaps: gaps, width: g.size.width)
            // Past the end of what was read, the present waits there for the next read.
            let present = now.map { min(max($0, from), to) }
            if folded {
                small(scale, present).contentShape(Rectangle()).onTapGesture(perform: fold).accessibilityHidden(true)
            } else {
                full(scale, present)
            }
        }
        .frame(height: Self.height(rows: rows.count, folded: folded) - Self.inset * 2)
        .clipped()
    }

    /// Everyone's stretches on the one line that is left, each person's at their own height.
    private func small(_ scale: Scale, _ present: Double?) -> some View {
        Canvas { context, size in
            for gap in gaps {
                context.fill(Path(CGRect(x: scale.x(gap.from), y: 0, width: scale.x(gap.to) - scale.x(gap.from), height: size.height)), with: .color(.up2))
            }
            let step = min((size.height - 4) / CGFloat(max(rows.count, 1)), 5)
            let top = (size.height - step * CGFloat(rows.count)) / 2
            for (i, row) in rows.enumerated() {
                for block in row.blocks {
                    let x = scale.x(block.from), end = scale.x(block.to ?? present ?? to)
                    let bar = CGRect(x: x, y: top + CGFloat(i) * step, width: max(3, end - x - 1), height: max(1.5, step - 1))
                    let color = block.look == .asking ? Color.you : Hue.of(row.person).color.opacity(block.look == .waiting ? 0.35 : 0.8)
                    context.fill(Path(bar), with: .color(color))
                }
            }
            if let present { context.fill(Path(CGRect(x: scale.x(present), y: 0, width: 1, height: size.height)), with: .color(.accent)) }
        }
    }

    private func full(_ scale: Scale, _ present: Double?) -> some View {
        ZStack(alignment: .topLeading) {
            ForEach(Self.labels(ticks: ticks, gaps: gaps, scale: scale), id: \.self) { label in
                Text(label.text).font(.mono(11)).foregroundStyle(Color.faint).fixedSize()
                    .frame(width: label.width).offset(x: label.x, y: 3)
            }
            ZStack(alignment: .topLeading) {
                ForEach(gaps, id: \.self) { gap in
                    Color.up2.frame(width: scale.x(gap.to) - scale.x(gap.from), height: CGFloat(rows.count) * Self.height)
                        .offset(x: scale.x(gap.from)).help(gap.label)
                }
                ForEach(Array(rows.enumerated()), id: \.element.id) { i, row in
                    let top = CGFloat(i) * Self.height
                    Color.line.frame(height: 1).offset(y: top + Self.height / 2)
                    ForEach(row.blocks) { block in
                        let x = scale.x(block.from)
                        BlockView(block: block, color: Hue.of(row.person).color, selected: selected == block.id) { pickBlock(row, block) }
                            .frame(width: max(4, scale.x(block.to ?? present ?? to) - x - 2), height: Self.height - 8)
                            .offset(x: x, y: top + 4)
                    }
                }
                ForEach(Array(rows.enumerated()).dropFirst(), id: \.element.id) { i, row in
                    ForEach(row.blocks.filter(\.handedOut)) { block in
                        handOut(row: i, color: Hue.of(row.person).color).offset(x: scale.x(block.from), y: Self.height / 2)
                    }
                }
                Color.line.frame(width: 1, height: CGFloat(rows.count) * Self.height)
                if let present {
                    Color.accent.frame(width: 1, height: CGFloat(rows.count) * Self.height).offset(x: scale.x(present))
                        .allowsHitTesting(false)
                }
            }
            .offset(y: Self.head)
        }
    }

    /// From the lead's row down to the one who got it, ending in a dot.
    private func handOut(row: Int, color: Color) -> some View {
        VStack(spacing: 0) {
            color.frame(width: 1, height: CGFloat(row) * Self.height - 8)
            Circle().fill(color).frame(width: 5, height: 5)
        }
        .opacity(0.65)
        .offset(x: -2)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    struct Scale {
        let from, to: Double
        let gaps: [Gap]
        let width: CGFloat

        func x(_ at: Double) -> CGFloat {
            let whole = length(to)
            return whole > 0 ? CGFloat(min(max(length(at) / whole, 0), 1)) * width : 0
        }

        /// The time from the start to `at` as drawn: of a gap, only what it shows.
        private func length(_ at: Double) -> Double {
            gaps.reduce(at - from) { sum, gap in
                guard at > gap.from, gap.to > gap.from else { return sum }
                let inside = min(at, gap.to) - gap.from
                return sum - inside * (1 - gap.shown / (gap.to - gap.from))
            }
        }
    }

    /// A word over the lanes, `width` wide from `x`.
    struct Label: Hashable {
        let text: String
        let x, width: CGFloat
    }

    /// The time over the lanes: how long each gap was where that fits in it, and each tick that
    /// touches nothing already there.
    static func labels(ticks: [Tick], gaps: [Gap], scale: Scale) -> [Label] {
        // As wide as its figures, so the first and the last stay whole at the edges.
        func label(_ text: String, at x: CGFloat) -> Label {
            let wide = text.reduce(2) { $0 + ($1.isASCII ? 6.8 : 11) }
            return Label(text: text, x: min(max(x - wide / 2, 0), scale.width - wide), width: wide)
        }
        var placed = gaps.compactMap { gap in
            let from = scale.x(gap.from), to = scale.x(gap.to)
            let said = label(gap.label, at: (from + to) / 2)
            return said.width <= to - from ? said : nil
        }
        for tick in ticks {
            let next = label(tick.label, at: scale.x(tick.at))
            if placed.allSatisfy({ next.x >= $0.x + $0.width + 6 || next.x + next.width + 6 <= $0.x }) { placed.append(next) }
        }
        return placed
    }

    private struct BlockView: View {
        let block: Block
        let color: Color
        let selected: Bool
        let pick: () -> Void
        @Local private var over = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: Radius.chip)
            Button(action: pick) {
                Text(block.title).font(.fine).lineLimit(1).foregroundStyle(block.look == .waiting ? Color.dim : .ink)
                    .padding(.leading, 8).padding(.trailing, 4)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .background { ground }
                    .overlay(alignment: .leading) { (block.look == .asking ? Color.you : color).frame(width: 2) }
                    .overlay(alignment: .trailing) { if block.look == .cut { Color.you.frame(width: 3) } }
                    .clipShape(shape)
                    .overlay { if selected { shape.strokeBorder(color, lineWidth: 1.5) } }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { over = $0 }
            .help("\(block.title) · \(block.status)")
            .accessibilityLabel(block.title)
            .accessibilityValue(block.status)
            .accessibilityAddTraits(selected ? .isSelected : [])
        }

        @ViewBuilder private var ground: some View {
            let strength = over || selected ? 0.44 : 0.26
            switch block.look {
            case .waiting: Color.pane.overlay(color.opacity(strength * 0.4))
            case .asking: Color.pane.overlay(Color.you.opacity(strength * 0.7))
            case .working: Color.pane.overlay(color.opacity(strength)).overlay(Sweep(color: color))
            case .done, .cut: Color.pane.overlay(color.opacity(strength))
            }
        }
    }
}
