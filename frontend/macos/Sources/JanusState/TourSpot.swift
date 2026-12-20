import JanusDesign
import SwiftUI

/// Marks this view as what `target` points at while the demonstration (`stage`) shows; nothing
/// outside it. `when` picks the one row of a list that is meant. What is told is the part of it on
/// screen, in the window: a row scrolled out of its list is not there.
extension View {
    @ViewBuilder
    package func tourSpot(_ target: TourTarget, _ stage: TourStage?, when: Bool = true) -> some View {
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
