import AppKit
import JanusWire

/// Digital employees' own pictures, by employee id, as every `Avatar` shows them (`AppServices.avatars`,
/// handed to the views as `EnvironmentValues.avatarImage`). An employee whose record
/// has no `avatar` is a silhouette in its color; one that has gets its picture loaded once per version (the
/// record holds the picture's hash), whenever the employees are read
/// (docs/domains/20261031-agents_and_employees.md#avatars).
@Observable @MainActor
package final class AvatarImages {
    package private(set) var images: [String: NSImage] = [:]
    /// The version of each picture loaded, so an unchanged one is not read again.
    @ObservationIgnored private var loaded: [String: String] = [:]

    func image(_ employee: String) -> NSImage? { employee.isEmpty ? nil : images[employee] }

    /// Follow the employees as read: load new and changed pictures, forget removed ones.
    func sync(_ employees: [Employee], api: API) async {
        let want = Dictionary(employees.map { ($0.id, $0.avatar) }, uniquingKeysWith: { a, _ in a })
        for (id, _) in loaded where (want[id] ?? "").isEmpty {
            loaded[id] = nil
            images[id] = nil
        }
        for (id, hash) in want where !hash.isEmpty && loaded[id] != hash {
            guard let data = try? await api.data("/api/employees/\(API.q(id))/avatar"), let image = NSImage(data: data) else { continue }
            loaded[id] = hash
            images[id] = image
        }
    }
}
