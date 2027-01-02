import AppKit
import JanusBase
@testable import JanusShell
import JanusState
import Testing

// The icon in the menu bar: what its menu offers.

extension RealWindow {
    /// With the window closed the menu is the way back to it: made as it opens, of what there is then.
    @Test @MainActor func theMenuBarOpensTheWindow() throws {
        let services = AppServices.forTests(), model = AppModel(services: services, assemble: AppStores.assemble(services)), icon = MenuBarIcon(model: model), menu = NSMenu()
        var opened = 0
        model.openWindow = { opened += 1 }
        icon.menuNeedsUpdate(menu)
        icon.menuNeedsUpdate(menu)
        // No server yet: the window and quitting are still there, the inbox and updates are not.
        #expect(menu.items.filter { !$0.isSeparatorItem }.map(\.title) == [L.text("收件箱：没有待处理"), L.text("打开 Janus"), L.text("检查更新…"), L.text("退出 Janus")])
        #expect(menu.items.map(\.isEnabled) == [false, true, false, false, true])
        menu.performActionForItem(at: 1)
        #expect(opened == 1)
    }
}
