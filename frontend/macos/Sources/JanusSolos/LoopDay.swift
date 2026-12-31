import JanusBase
import JanusDesign
import JanusWire
import SwiftUI

/// The day of a project's Loops, one above another: twelve hours back and twelve ahead, the present a
/// line down the middle. A wake that found nothing is a hollow square, one that handed something out
/// a solid one, one to come a ring. Picking a row shows that Loop under it.
struct LoopDays: View {
    let loops: [JSON]
    let picked: String?
    let pick: (JSON) -> Void

    static let names: CGFloat = 132
    static let row: CGFloat = 34
    /// How far it reaches each way, as the server's `day` does.
    static let half: Double = 12 * 60 * 60 * 1000

    var body: some View {
        // What the server said stays where it is in time while the present moves on, a minute at a time.
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let now = context.date.timeIntervalSince1970 * 1000
            VStack(spacing: 0) {
                VStack(spacing: 0) { ForEach(loops, id: \.self) { row($0, now: now) } }
                    .overlay(alignment: .leading) { present }
                ruler(now: now)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L.text("值班的一天"))
    }

    private func row(_ l: JSON, now: Double) -> some View {
        let on = l["id"].str == picked
        return Button { pick(l) } label: {
            HStack(spacing: 0) {
                Text(l["title"].str).font(.note).lineLimit(1)
                    .padding(.horizontal, 8)
                    .frame(width: Self.names, alignment: .leading)
                LoopLane(day: l["day"], now: now)
                    .opacity(LoopState.of(l) == .paused ? 0.35 : 1)
            }
            .frame(height: Self.row)
            .background(Color.ink.opacity(on ? 0.06 : 0), in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .help(L.text("\(l["title"].str)：\(LoopText.when(l))"))
        .accessibilityLabel(l["title"].str)
        .accessibilityValue(LoopText.when(l))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private var present: some View {
        GeometryReader { g in
            Color.accent.frame(width: 1, height: g.size.height).offset(x: Self.names + (g.size.width - Self.names) / 2)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// The hours under it, as the server writes them in Janus's time zone.
    private func ruler(now: Double) -> some View {
        GeometryReader { g in
            ForEach(loops.first?["day"]["marks"].array ?? [], id: \.self) { m in
                let at = ((m["at"].double ?? 0) - now) / (Self.half * 2) + 0.5
                if at > 0.02, at < 0.98 {
                    Text(m["text"].str).font(.mono).foregroundStyle(Color.faint).fixedSize()
                        .frame(width: 60).offset(x: g.size.width * at - 30)
                }
            }
        }
        .frame(height: 20)
        .padding(.leading, Self.names)
        .accessibilityHidden(true)
    }
}

/// One Loop's day along its line.
struct LoopLane: View {
    let day: JSON
    let now: Double

    /// The room at each end for a mark that stands right on it.
    private static let room: CGFloat = 5

    /// The wakes of the twelve hours before `now`, in the order they are drawn: where two are at nearly the same
    /// time, the one that came to more is over the other.
    static func past(of day: JSON, now: Double) -> [(at: Double, state: WakeState)] {
        let wakes = day["past"].array.map { (at: $0["at"].double ?? 0, state: WakeState(rawValue: $0["state"].str) ?? .quiet) }.filter { $0.at > now - LoopDays.half }
        return [WakeState.quiet, .awake, .failed, .dispatched].flatMap { state in wakes.filter { $0.state == state } }
    }

    var body: some View {
        let past = LoopLane.past(of: day, now: now)
        // One whose time went by is a wake by now: the next read has it.
        let ahead = day["ahead"].array.compactMap(\.double).filter { $0 > now }
        Canvas { context, size in
            let width = size.width - Self.room * 2, middle = size.height / 2
            let x = { (at: Double) in Self.room + width * CGFloat((at - now) / (LoopDays.half * 2) + 0.5) }
            context.fill(Path(CGRect(x: Self.room, y: middle - 0.5, width: width, height: 1)), with: .color(.line))
            context.fill(Path(CGRect(x: Self.room, y: 0, width: 1, height: size.height)), with: .color(.line))
            // A Loop that looks every few minutes has its marks narrower, so they stay apart.
            let side = min(9, max(1.5, width / CGFloat(max(past.count + ahead.count, 1)) * 0.75))
            let box = { (at: Double) in CGRect(x: x(at) - side / 2, y: middle - 4.5, width: side, height: 9) }
            for at in ahead where at < now + LoopDays.half {
                let mark = RoundedRectangle(cornerRadius: side / 2).path(in: box(at))
                context.fill(mark, with: .color(.pane))
                context.stroke(mark.inset(by: side), with: .color(.line2), lineWidth: 1.5)
            }
            for wake in past {
                let mark = RoundedRectangle(cornerRadius: min(2.5, side / 2)).path(in: box(wake.at))
                context.fill(mark, with: .color(wake.state == .dispatched ? .dim : .pane))
                switch wake.state {
                case .dispatched: break
                case .quiet: context.stroke(mark.inset(by: side), with: .color(.faint), lineWidth: 1.5)
                case .awake: context.stroke(mark.inset(by: side), with: .color(.dim), lineWidth: 1.5)
                case .failed: context.stroke(mark.inset(by: side), with: .color(.you), lineWidth: 1.5)
                }
            }
        }
        .padding(.horizontal, -Self.room)
    }
}

extension Path {
    /// A mark's outline half a stroke in, so the stroke stays inside a mark `side` wide.
    fileprivate func inset(by side: CGFloat) -> Path {
        let r = boundingRect
        guard side > 3 else { return self }
        let scale = CGAffineTransform(translationX: r.midX, y: r.midY)
            .scaledBy(x: (r.width - 1.5) / r.width, y: (r.height - 1.5) / r.height)
            .translatedBy(x: -r.midX, y: -r.midY)
        return applying(scale)
    }
}
