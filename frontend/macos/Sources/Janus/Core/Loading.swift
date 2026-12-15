import Foundation

/// Reading what pages show from the service, and changing it there.
// @project-doc docs/architecture/20261031-frontend.md#errors
extension AppStore {
    /// Read `path` into `key` as `read` makes it, put in only when it changed: an unchanged answer
    /// leaves the views that show it alone. A failure keeps what was read and shows as a problem
    /// under `context`, its 「重试」 doing `retry` (this read again by default); a cancelled read
    /// says nothing. Whether it was read.
    @discardableResult
    func refresh<T: Equatable>(_ key: ReferenceWritableKeyPath<AppStore, T>, _ path: String, context: String,
                               retry: (@MainActor () async -> Void)? = nil, _ read: @escaping (JSON) -> T) async -> Bool {
        do {
            let value = read(try await api.get(path))
            if self[keyPath: key] != value { self[keyPath: key] = value }
            return true
        } catch {
            guard !Task.isCancelled else { return false }
            fail(error, context: context, retry: retry ?? { [weak self] in await self?.refresh(key, path, context: context, read) })
            return false
        }
    }
}
