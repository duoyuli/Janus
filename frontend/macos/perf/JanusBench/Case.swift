import JanusDesign
import JanusPlatform
import SwiftUI

/// A hot path of the interface, at a few sizes of what it is given.
struct Case {
    let name: String
    /// What a size counts.
    let of: String
    let sizes: [Int]
    /// Whether it goes through a window, whose own work varies a little from one build to the next.
    var shown = true
    /// Gets ready, and gives the work to be counted: the same each time it is done.
    let make: @MainActor (Int) -> () -> Void
}

extension View {
    /// As the app's windows have it.
    @MainActor func inApp() -> some View { janusLook().appEnvironment(App.store.services) }
}
