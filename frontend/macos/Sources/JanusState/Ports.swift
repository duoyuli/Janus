import Foundation
import JanusWire

// What one feature's store does for another, through the root: a feature asks the root, never
// another feature's store. The assembly plugs each port in (`AppStores.assemble`),
// as the server's `janus-ports` does between its packages.

/// Starting work from a page that is not the start page (the employee editor's 「试聊」, 招聘顾问, a
/// preset put to use): done by the start page's store, which holds what is about to start.
// @project-doc docs/architecture/20261031-frontend.md#stores
@MainActor
package protocol StartsWork: AnyObject {
    /// Open a loose chat with `one`; the person writes first.
    func chat(with one: One) async
    /// Show the start page set to `who`, in `project` when given.
    func prepare(_ who: Who, in project: String?)
}
