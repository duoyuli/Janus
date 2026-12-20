import Foundation

/// Something a page reads from the service: not asked for yet, on its way, read, or not read and
/// why. One value, so "not read yet" and "failed" cannot both be nil, and a page that failed can
/// say so with 「重试」 instead of spinning (`LoadableView`).
// @project-doc docs/architecture/20261031-frontend.md#errors
package enum Loadable<Value> {
    case idle
    case loading
    case loaded(Value)
    case failed(Problem)

    package var value: Value? { if case .loaded(let v) = self { v } else { nil } }
    package var problem: Problem? { if case .failed(let p) = self { p } else { nil } }
    /// Asked for at least once: what the global stream reads again.
    package var asked: Bool { if case .idle = self { false } else { true } }

    /// Do `work` for a page's read under `context` (what failed, as the page says it): read, or
    /// failed with the problem. Nil when the task was cancelled (the page went, or a newer read
    /// replaced it), so what it answers is dropped.
    @MainActor
    package static func read(_ context: String, _ work: () async throws -> Value) async -> Loadable? {
        do {
            let v = try await work()
            return Task.isCancelled ? nil : .loaded(v)
        } catch {
            return Task.isCancelled ? nil : .failed(Problem.of(error).within(context))
        }
    }
}

extension Loadable: Equatable where Value: Equatable {}

/// The order of a thing's reads. Reads of the same thing overlap (the stream opening reads
/// everything while a notice reads the setup again), and on a loaded Mac their answers come back in
/// any order: one asked before a team was made, answering last, put back the list without it and
/// nothing read it again. An answer goes in unless a read started after it already put its own in;
/// a newer read that is cancelled or fails leaves the older answer to go in.
package struct ReadOrder {
    package init() {}
    private var started: [AnyHashable: Int] = [:]
    private var landed: [AnyHashable: Int] = [:]

    /// A read of `key` begins; its number.
    package mutating func begin(_ key: AnyHashable) -> Int {
        started[key, default: 0] += 1
        return started[key, default: 0]
    }

    /// Read `n` of `key` answered: whether its answer goes in (no newer one is in already).
    package mutating func land(_ key: AnyHashable, _ n: Int) -> Bool {
        guard !superseded(key, n) else { return false }
        landed[key] = n
        return true
    }

    /// Whether a read of `key` started after read `n` has put its answer in.
    package func superseded(_ key: AnyHashable, _ n: Int) -> Bool { landed[key, default: 0] > n }
}
