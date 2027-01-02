import JanusDesign
import SwiftUI
import Testing

// A page that scrolls keeps to itself.

extension RealWindow {
    /// What is laid out around a page that scrolls does not depend on what it holds: otherwise each step of a scroll
    /// goes over the whole window.
    @Test @MainActor func aPageTakesItsRoomWhateverItHolds() {
        func size(_ height: CGFloat) -> CGSize { NSHostingView(rootView: Color.red.frame(width: height, height: height).fillsRoom()).fittingSize }
        #expect(size(10) == size(5000))
    }
}
