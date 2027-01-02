import Foundation
import JanusWire

// What one feature's store does for another, through the root: a feature asks the root, never
// another feature's store. The assembly plugs each port in (`AppStores.assemble`),
// as the server's `janus-ports` does between its packages.

/// Starting work from a page that is not the start page (the employee editor's 「试聊」, 招聘顾问, a
/// preset put to use): done by the start page's store, which holds what is about to start.
@MainActor
package protocol StartsWork: AnyObject {
    /// Open a temporary chat with `one`; the person writes first.
    func chat(with one: One) async
    /// Show the start page set to `who`, in `project` when given.
    func prepare(_ who: Who, in project: String?)
    /// Open a temporary chat with 招聘顾问 (`one`) from the start page, where someone was missing: who
    /// it creates can then join what was being put together there.
    func recruit(with one: One) async
    /// Whether chat `id` is that one.
    func recruits(_ id: String) -> Bool
    /// Back to the start page as it was, with employees `ids` in the team (the first of them, where
    /// it is with one person).
    func join(_ ids: [String])
}

extension StartsWork {
    /// Show the start page set to a chat with 项目主控 in `project`: nothing starts before the first words.
    package func prepare(_ projectHub: ProjectHub, in project: String) { prepare(.one(.employee(projectHub.employee)), in: project) }
}
