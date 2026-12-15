import Testing
@testable import Janus

/// 开机时打开 starts off, follows the switch, and says why when macOS refuses.
@MainActor @Test func launchAtLoginIsOffUntilTurnedOn() {
    let login = LaunchAtLogin(item: MemoryLoginItem())
    #expect(login.state == .off)
    login.set(true)
    #expect(login.state == .on && login.failure == nil)
    login.set(false)
    #expect(login.state == .off)
}

@MainActor @Test func launchAtLoginKeepsTheReasonItDidNotTake() {
    struct Refused: Error {}
    @MainActor final class RefusingItem: LoginItem {
        var state: LaunchAtLogin.State { .off }
        func register() throws { throw Refused() }
        func unregister() throws {}
        func openSystemSettings() {}
    }
    let login = LaunchAtLogin(item: RefusingItem())
    login.set(true)
    #expect(login.state == .off && login.failure != nil)
    login.set(false)
    #expect(login.failure == nil)
}
