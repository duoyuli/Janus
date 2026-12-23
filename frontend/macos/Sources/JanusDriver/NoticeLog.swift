import JanusState
import Observation

/// What the app told the person at its top right (`AppStore.toast`), kept for `state`. A notice goes
/// by itself after seconds; a batch that draws a picture first, on a loaded Mac, writes its state
/// later than that.
// @project-doc docs/operations/20261217-macos_tests.md#seams
@MainActor
final class NoticeLog {
    /// The last one said since the batch began, or still up when it did (`toast`).
    private(set) var latest: String?
    /// The last ones said, oldest first (`toasts`), for one that comes after its batch.
    private(set) var all: [String] = []
    private weak var store: AppStore?
    private var showing: String?

    /// A batch of commands begins on `store`: another one once the app connects anew.
    func begin(on store: AppStore) {
        if self.store !== store {
            self.store = store
            showing = nil
            follow()
        }
        hear()
        latest = store.toast
    }

    /// Takes in what shows now.
    func hear() {
        let now = store?.toast
        if let now, now != showing {
            latest = now
            all = (all + [now]).suffix(50)
        }
        showing = now
    }

    private func follow() {
        guard let followed = store else { return }
        withObservationTracking { _ = followed.toast } onChange: { [weak self, weak followed] in
            Task { @MainActor in
                guard let self, let followed, self.store === followed else { return }
                self.hear()
                self.follow()
            }
        }
    }
}
