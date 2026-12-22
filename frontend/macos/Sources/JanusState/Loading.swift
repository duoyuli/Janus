import Foundation
import JanusBase
import JanusWire

/// Reading what pages show from the service, and changing it there.
extension AppStore {
    /// Read `path` into `object`'s `key` as `read` makes it, put in only when it changed: an
    /// unchanged answer leaves the views that show it alone. `object` is the root or a feature's
    /// store. A failure keeps what was read and shows as a problem under `context`, its 「重试」
    /// doing `retry` (this read again by default); a cancelled read says nothing. Whether it was read.
    @discardableResult
    package func refresh<O: AnyObject, T: Equatable>(_ object: O, _ key: ReferenceWritableKeyPath<O, T>, _ path: String, context: String,
                                             retry: (@MainActor () async -> Void)? = nil, _ read: @escaping (JSON) -> T) async -> Bool {
        let n = readOrder.begin(key)
        do {
            let value = read(try await api.get(path))
            // A newer read of it is on its way and puts in its own answer.
            guard readOrder.land(key, n) else { return true }
            readWorked(key)
            if object[keyPath: key] != value { object[keyPath: key] = value }
            return true
        } catch {
            guard !Task.isCancelled, !readOrder.superseded(key, n) else { return false }
            fail(error, context: context, reading: key, retry: retry ?? { [weak self, weak object] in
                guard let object else { return }
                await self?.refresh(object, key, path, context: context, read)
            })
            return false
        }
    }

    /// Read `path` into the `Loadable` at `object`'s `key`. Before anything is read the page shows
    /// the read on its way, then what came or why it did not, with 「重试」 there; a later read that
    /// fails keeps what was read and shows as a problem card instead.
    package func load<O: AnyObject, T: Equatable>(_ object: O, _ key: ReferenceWritableKeyPath<O, Loadable<T>>, _ path: String, context: String,
                                          _ read: @escaping (JSON) -> T) async {
        let had = object[keyPath: key].value
        if had == nil { object[keyPath: key] = .loading }
        let n = readOrder.begin(key)
        do {
            let value = Loadable.loaded(read(try await api.get(path)))
            guard readOrder.land(key, n) else { return }
            readWorked(key)
            if object[keyPath: key] != value { object[keyPath: key] = value }
        } catch {
            guard !Task.isCancelled, !readOrder.superseded(key, n) else { return }
            if had == nil {
                object[keyPath: key] = .failed(Problem.of(error).within(context))
            } else {
                fail(error, context: context, reading: key) { [weak self, weak object] in
                    guard let object else { return }
                    await self?.load(object, key, path, context: context, read)
                }
            }
        }
    }

    /// One request that changes something on the server, then `reread` (what shows it, read again
    /// at once rather than wait for the stream), whether the server took it or not. A refusal shows
    /// as a problem under `context`. The server's answer, or nil when it refused.
    @discardableResult
    package func mutate(_ method: HTTPMethod, _ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil, failed context: String? = nil,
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
