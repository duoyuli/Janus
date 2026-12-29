import Foundation

extension Updater {
    /// How far a download is, over all the parts of the update as one.
    package struct Download: Equatable {
        /// Each part's size, as the release's list gives it.
        let parts: [Int]
        /// Bytes here so far. It never goes back: news of a part can come after the next one started.
        package private(set) var done = 0
        package var total: Int { parts.reduce(0, +) }
        package var fraction: Double { total > 0 ? Double(done) / Double(total) : 0 }
        /// In whole percent, 100 only once everything is here.
        package var percent: Int { Int(fraction * 100) }

        init(parts: [Int]) { self.parts = parts }

        /// `bytes` of part `index` are here, and all of the ones before it.
        mutating func received(_ bytes: Int, of index: Int) {
            done = max(done, parts[..<index].reduce(0, +) + min(bytes, parts[index]))
        }
    }
}

/// Tells how much of a download has come, about two hundred times over the whole of it.
final class DownloadWatch: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    private let step: Int64
    private let received: @Sendable (Int) -> Void
    private var watching: NSKeyValueObservation?

    init(size: Int, received: @escaping @Sendable (Int) -> Void) {
        step = Int64(max(size / 200, 1))
        self.received = received
    }

    /// `URLSession.download(for:delegate:)` never calls a delegate's `didWriteData`, so the task's own
    /// count is followed.
    func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) {
        var said: Int64 = 0
        let (step, received) = (step, received)
        // Its changes come one after another.
        watching = task.observe(\.countOfBytesReceived) { task, _ in
            let n = task.countOfBytesReceived
            if n - said >= step { said = n; received(Int(n)) }
        }
    }
}
