import Foundation

/// Something a page reads from the service: not asked for yet, on its way, read, or not read and
/// why. One value, so "not read yet" and "failed" cannot both be nil, and a page that failed can
/// say so with 「重试」 instead of spinning (`LoadableView`).
// @project-doc docs/architecture/20261031-frontend.md#errors
enum Loadable<Value> {
    case idle
    case loading
    case loaded(Value)
    case failed(Problem)

    var value: Value? { if case .loaded(let v) = self { v } else { nil } }
    var problem: Problem? { if case .failed(let p) = self { p } else { nil } }
    /// Asked for at least once: what the global stream reads again.
    var asked: Bool { if case .idle = self { false } else { true } }

    /// Do `work` for a page's read under `context` (what failed, as the page says it): read, or
    /// failed with the problem. Nil when the task was cancelled (the page went, or a newer read
    /// replaced it), so what it answers is dropped.
    @MainActor
    static func read(_ context: String, _ work: () async throws -> Value) async -> Loadable? {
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
struct ReadOrder {
    private var started: [AnyHashable: Int] = [:]
    private var landed: [AnyHashable: Int] = [:]

    /// A read of `key` begins; its number.
    mutating func begin(_ key: AnyHashable) -> Int {
        started[key, default: 0] += 1
        return started[key, default: 0]
    }

    /// Read `n` of `key` answered: whether its answer goes in (no newer one is in already).
    mutating func land(_ key: AnyHashable, _ n: Int) -> Bool {
        guard !superseded(key, n) else { return false }
        landed[key] = n
        return true
    }

    /// Whether a read of `key` started after read `n` has put its answer in.
    func superseded(_ key: AnyHashable, _ n: Int) -> Bool { landed[key, default: 0] > n }
}

/// Reading what pages show from the service, and changing it there.
extension AppStore {
    /// Read `path` into `key` as `read` makes it, put in only when it changed: an unchanged answer
    /// leaves the views that show it alone. A failure keeps what was read and shows as a problem
    /// under `context`, its 「重试」 doing `retry` (this read again by default); a cancelled read
    /// says nothing. Whether it was read.
    @discardableResult
    func refresh<T: Equatable>(_ key: ReferenceWritableKeyPath<AppStore, T>, _ path: String, context: String,
                               retry: (@MainActor () async -> Void)? = nil, _ read: @escaping (JSON) -> T) async -> Bool {
        let n = readOrder.begin(key)
        do {
            let value = read(try await api.get(path))
            // A newer read of it is on its way and puts in its own answer.
            guard readOrder.land(key, n) else { return true }
            if self[keyPath: key] != value { self[keyPath: key] = value }
            return true
        } catch {
            guard !Task.isCancelled, !readOrder.superseded(key, n) else { return false }
            fail(error, context: context, retry: retry ?? { [weak self] in await self?.refresh(key, path, context: context, read) })
            return false
        }
    }

    /// Read `path` into the `Loadable` at `key`. Before anything is read the page shows the read on
    /// its way, then what came or why it did not, with 「重试」 there; a later read that fails keeps
    /// what was read and shows as a problem card instead.
    func load<T: Equatable>(_ key: ReferenceWritableKeyPath<AppStore, Loadable<T>>, _ path: String, context: String,
                            _ read: @escaping (JSON) -> T) async {
        let had = self[keyPath: key].value
        if had == nil { self[keyPath: key] = .loading }
        let n = readOrder.begin(key)
        do {
            let value = Loadable.loaded(read(try await api.get(path)))
            guard readOrder.land(key, n) else { return }
            if self[keyPath: key] != value { self[keyPath: key] = value }
        } catch {
            guard !Task.isCancelled, !readOrder.superseded(key, n) else { return }
            if had == nil {
                self[keyPath: key] = .failed(Problem.of(error).within(context))
            } else {
                fail(error, context: context) { [weak self] in await self?.load(key, path, context: context, read) }
            }
        }
    }

    /// One request that changes something on the server, then `reread` (what shows it, read again
    /// at once rather than wait for the stream), whether the server took it or not. A refusal shows
    /// as a problem under `context`. The server's answer, or nil when it refused.
    @discardableResult
    func mutate(_ method: HTTPMethod, _ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil, failed context: String? = nil,
                then reread: @MainActor () async -> Void = {}) async -> JSON? {
        do {
            let r = try await api.send(method, path, body, timeout: timeout)
            await reread()
            return r
        } catch {
            fail(error, context: context)
            await reread()
            return nil
        }
    }
}
