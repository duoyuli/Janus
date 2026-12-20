import Foundation
import JanusBase
import JanusWire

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
