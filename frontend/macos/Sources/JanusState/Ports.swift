import Foundation

// What one feature's store does for another, through the root: a feature asks the root, never
// another feature's store. The assembly plugs each port in (`AppStores.assemble`),
// as the server's `janus-ports` does between its packages.

/// Starting a chat with a digital employee from a page that is not the new-chat page (the
/// employee editor's 「试聊」, 招聘顾问): done by the chats' store, which remembers who the next new
/// chat is with.
// @project-doc docs/architecture/20261031-frontend.md#stores
@MainActor
package protocol StartsChats: AnyObject {
    /// Open a chat of its own with digital employee `employee`; the person writes first.
    func tryChat(employee: String) async
}
