@testable import JanusDriver
@testable import JanusPlatform
import Testing

/// 开机时打开 starts off and follows the switch.
@MainActor @Test func launchAtLoginIsOffUntilTurnedOn() throws {
    let login = LaunchAtLogin(item: MemoryLoginItem())
    #expect(login.state == .off)
    try login.set(true)
    #expect(login.state == .on)
    try login.set(false)
    #expect(login.state == .off)
}

/// When macOS refuses, the error reaches the caller and the switch shows what macOS says.
@MainActor @Test func aRefusedChangeKeepsWhatMacOSSays() {
    struct Refused: Error {}
    @MainActor final class RefusingItem: LoginItem {
        var state: LaunchAtLogin.State { .off }
        func register() throws { throw Refused() }
        func unregister() throws {}
        func openSystemSettings() {}
    }
    let login = LaunchAtLogin(item: RefusingItem())
    #expect(throws: Refused.self) { try login.set(true) }
    #expect(login.state == .off)
}
