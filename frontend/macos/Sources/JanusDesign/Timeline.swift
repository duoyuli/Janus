import JanusBase
import SwiftUI

/// Who worked on what, when: a row for each person with their stretches of work as blocks in their
/// color, a line down from the lead at each hand-out, the present as a line across them all, and
/// the time under it. The mark of a team's session, kept over it while the team works.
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

    let rows: [Row]
    let ticks: [Tick]
    let from: Double
    let to: Double
    /// Whether time goes on: the present is drawn and moves.
    let live: Bool
    let selected: String?
    let pickBlock: (Row, Block) -> Void
    let pickRow: (Row) -> Void
    package init(rows: [Row], ticks: [Tick], from: Double, to: Double, live: Bool, selected: String?,
                 pickBlock: @escaping (Row, Block) -> Void, pickRow: @escaping (Row) -> Void) {
        self.rows = rows
        self.ticks = ticks
        self.from = from
        self.to = to
        self.live = live
        self.selected = selected
        self.pickBlock = pickBlock
        self.pickRow = pickRow
    }

    static let names: CGFloat = 132
    static let height: CGFloat = 28

    package var body: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(rows) { row in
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
        .padding(.horizontal, 14).padding(.top, 8).padding(.bottom, 6)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L.text("谁在什么时候做什么"))
    }

    private func lanes(now: Double?) -> some View {
        GeometryReader { g in
            let scale = Scale(from: from, to: to, width: g.size.width)
            // Past the end of what was read, the present waits there for the next read.
            let present = now.map { min(max($0, from), to) }
            ZStack(alignment: .topLeading) {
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
                ForEach(ticks, id: \.self) { tick in
                    Text(tick.label).font(.mono(11)).foregroundStyle(Color.faint).fixedSize()
                        // The first and the last stay whole at the edges.
                        .frame(width: 36).offset(x: min(max(scale.x(tick.at) - 18, 0), g.size.width - 36), y: CGFloat(rows.count) * Self.height + 2)
                }
            }
        }
        .frame(height: CGFloat(rows.count) * Self.height + 18)
        .clipped()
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
        let width: CGFloat
        func x(_ at: Double) -> CGFloat {
            to > from ? CGFloat(min(max((at - from) / (to - from), 0), 1)) * width : 0
        }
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
