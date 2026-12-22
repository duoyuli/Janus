import JanusDesign
import JanusState
import SwiftUI

/// Where a list of records goes on, at its end in a scroll view: it reads the next page for as long
/// as it is in view. Coming into view is told only once, so a page too short to push it out has to
/// be followed by the next from here.
struct MoreRecords: View {
    let pager: RecordPager
    @Local private var inView = false

    var body: some View {
        ProgressView().controlSize(.small).frame(maxWidth: .infinity)
            .onScrollVisibilityChange(threshold: 0.1) { inView = $0 }
            .onChange(of: inView ? pager.next : nil) { _, next in
                if next != nil { Task { await pager.loadMore() } }
            }
    }
}
