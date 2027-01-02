import JanusState
import JanusWire
import SwiftUI

/// The changes as the panel shows them, for `JanusBench`: the view is the module's own.
@MainActor package func measuredDiff(run: RecordModel, output: Output) -> some View {
    DiffReviewView(run: run, review: DiffReview(run: run, output: output)) { EmptyView() }
}
