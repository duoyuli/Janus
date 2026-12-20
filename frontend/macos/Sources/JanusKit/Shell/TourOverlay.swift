import AppKit
import JanusBase
import JanusDesign
import SwiftUI

/// The demonstration in the window (docs/architecture/20261217-macos_onboarding.md#tour): the app's
/// own pages on the demonstration's store, each column of the window dimmed around what the step
/// points at (`TourLayer`), and a card beside it saying what that is. A step that asks for a click
/// lets clicks through where it points, and only there.
// @project-doc docs/architecture/20261217-macos_onboarding.md#tour
struct TourView: View {
    let tour: Tour

    var body: some View {
        MainView(store: tour.store)
            .onChange(of: tour.store.screen) { tour.screenChanged() }
    }
}

extension View {
    /// The demonstration's layer over one column of the window, on its store only; `card` is the
    /// column the step's card and the way out show in.
    @ViewBuilder
    func tourLayer(_ store: AppStore, card: Bool) -> some View {
        if let tour = store.tourStage?.tour {
            overlay { TourLayer(tour: tour, card: card) }
        } else {
            self
        }
    }
}

/// Marks this view as what `target` points at while the demonstration (`stage`) shows; nothing
/// outside it. `when` picks the one row of a list that is meant. What is told is the part of it on
/// screen, in the window: a row scrolled out of its list is not there.
extension View {
    @ViewBuilder
    func tourSpot(_ target: TourTarget, _ stage: TourStage?, when: Bool = true) -> some View {
        if let stage, when { modifier(TourSpot(target: target, stage: stage)) } else { self }
    }
}

/// A view telling the stage where it is. A list that swaps one row for another (a frame later the
/// run's entry is another) may show the new row before the old one goes: the old one takes back
/// only its own place.
private struct TourSpot: ViewModifier {
    let target: TourTarget
    let stage: TourStage
    @Local private var me = UUID()

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { p in
                let global = p.frame(in: .global)
                guard let port = p.bounds(of: .scrollView) else { return global }
                let shown = CGRect(origin: .zero, size: p.size).intersection(port)
                return shown.isNull ? .null : shown.offsetBy(dx: global.minX, dy: global.minY)
            } action: { stage.place(target, $0, by: me) }
            .onDisappear { stage.place(target, nil, by: me) }
    }
}

/// The window dimmed but for `hole`.
private struct Spotlight: Shape {
    let hole: CGRect?

    func path(in rect: CGRect) -> Path {
        var p = Path(rect)
        if let hole { p.addRoundedRect(in: hole, cornerSize: CGSize(width: 8, height: 8)) }
        return p
    }
}

/// One column dimmed but for the part of the step's target in it. The sidebar is a view of its
/// own over the window, so one layer over the whole window would leave it bright and clickable.
private struct TourLayer: View {
    let tour: Tour
    /// This column shows the card and the badge.
    let card: Bool
    @Local private var size = CGSize(width: 360, height: 200)
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // The stage is observed: the hole follows the target as it lays out and scrolls.
        GeometryReader { geo in
            let bounds = CGRect(origin: .zero, size: geo.size)
            let mine = geo.frame(in: .global)
            let target = tour.store.tourStage?.hole(tour.step.target)?.offsetBy(dx: -mine.minX, dy: -mine.minY)
            let hole = target.map { $0.intersection(bounds.insetBy(dx: 2, dy: 2)) }.flatMap { $0.isNull || $0.width < 8 || $0.height < 8 ? nil : $0 }
            let step = tour.step
            // A click the step asks for goes through where it points; everywhere else is held.
            let through = step.action != nil && hole != nil
            ZStack(alignment: .topLeading) {
                Spotlight(hole: hole)
                    .fill(Color.black.opacity(0.42), style: FillStyle(eoFill: true))
                    .contentShape(Spotlight(hole: through ? hole : nil), eoFill: true)
                    .onTapGesture {}
                if let hole {
                    RoundedRectangle(cornerRadius: Radius.panel)
                        .strokeBorder(Color.accent, lineWidth: step.action == nil ? 1.5 : 2.5)
                        .frame(width: hole.width, height: hole.height)
                        .offset(x: hole.minX, y: hole.minY)
                        .allowsHitTesting(false)
                }
                if card, let owner = tour.owner {
                    // Beside the target even when it is in the other column.
                    TourCard(owner: owner, tour: tour, waiting: step.action != nil && target != nil)
                        .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0 }
                        .position(place(size, by: target, in: geo.size))
                }
            }
            .animation(Motion.quick(reduceMotion), value: hole)
        }
        .onChange(of: tour.at, initial: true) {
            if card { AccessibilityNotification.Announcement("\(tour.step.title)。\(tour.step.text)").post() }
        }
    }

    /// The card's center: beside the hole where it fits (a tall target to its side, a short one
    /// below or above it), else centered.
    private func place(_ card: CGSize, by hole: CGRect?, in size: CGSize) -> CGPoint {
        let pad: CGFloat = 16
        let center = CGPoint(x: size.width / 2, y: size.height / 2)
        guard let hole else { return center }
        let (w, h) = (card.width, card.height)
        func clampX(_ x: CGFloat) -> CGFloat { min(max(x, pad + w / 2), size.width - pad - w / 2) }
        func clampY(_ y: CGFloat) -> CGFloat { min(max(y, pad + h / 2), size.height - pad - h / 2) }
        // A target in the other column lies past this one's edge: the card keeps to this column.
        let (minX, maxX) = (min(max(hole.minX, 0), size.width), max(min(hole.maxX, size.width), 0))
        let (minY, maxY) = (min(max(hole.minY, 0), size.height), max(min(hole.maxY, size.height), 0))
        let right = maxX + pad + w <= size.width - pad ? CGPoint(x: maxX + pad + w / 2, y: clampY(hole.midY)) : nil
        let left = minX - pad - w >= pad ? CGPoint(x: minX - pad - w / 2, y: clampY(hole.midY)) : nil
        let below = maxY + pad + h <= size.height - pad ? CGPoint(x: clampX(hole.midX), y: maxY + pad + h / 2) : nil
        let above = minY - pad - h >= pad ? CGPoint(x: clampX(hole.midX), y: minY - pad - h / 2) : nil
        let order = hole.height > size.height / 2 ? [right, left, below, above] : [below, above, right, left]
        return order.compactMap { $0 }.first ?? center
    }
}

/// What the step says, where it is in its chapter, and the way on or out.
private struct TourCard: View {
    let owner: AppStore
    let tour: Tour
    /// The step waits for the click it asks for, on what it points at.
    let waiting: Bool

    var body: some View {
        let step = tour.step
        VStack(alignment: .leading, spacing: 10) {
            // Always in sight: this is the demonstration, on data of its own.
            HStack {
                Text(step.chapter.map { L.text("第 \($0.rawValue) 章 · \($0.title)") } ?? L.text("演示"))
                    .font(.caption.weight(.semibold)).foregroundStyle(Color.accent)
                Spacer(minLength: 8)
                Text([L.text("演示数据"), tour.place.map { "\($0.n) / \($0.of)" }].compactMap { $0 }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary)
            }
            Text(step.title).font(.headline)
            Text(step.text).font(.callout).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                Button(L.text("退出演示")) { owner.endTour() }
                    .keyboardShortcut(.cancelAction)
                Spacer(minLength: 8)
                switch step.id {
                case .welcome:
                    Button(L.text("开始看")) { tour.next() }.buttonStyle(.primary).keyboardShortcut(.defaultAction)
                case .end:
                    Button(L.text("再看一遍")) { tour.restart() }
                    Button(L.text("开始配置")) { owner.endTour(setUp: true) }.buttonStyle(.primary).keyboardShortcut(.defaultAction)
                default:
                    if waiting {
                        Label(L.text("点亮起来的地方继续"), systemImage: "hand.point.up.left")
                            .font(.caption).foregroundStyle(.secondary)
                    } else {
                        // Also where the click a step asks for has nothing on screen to click.
                        Button(L.text("下一步")) { tour.next() }.buttonStyle(.primary).keyboardShortcut(.defaultAction)
                    }
                }
            }
        }
        .padding(16)
        .frame(width: 360, alignment: .leading)
        // Opaque: over the dimmed page, what is behind it does not show through.
        .background(Color.card)
        .clipShape(RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(Color.line))
        .shadow(color: .black.opacity(0.25), radius: 18, y: 6)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
    }
}
