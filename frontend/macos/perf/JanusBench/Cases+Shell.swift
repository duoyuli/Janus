import JanusBase
import JanusDesign
import JanusSettings
import JanusShell
import JanusState
import JanusSteward
import JanusWire
import SwiftUI

/// What the whole window does, on stores assembled as the app's are.
@MainActor let shellCases = [
    Case(name: "sidebar.scroll", of: "projects", sizes: [10, 40]) { n in
        let stores = App.stores()
        stores.root.sidebar = SidebarView(Sample.sidebar(projects: n))
        return Stage(measuredSidebar(stores).inApp(), width: 268).scrolling()
    },
    // Nothing of it kept: what its rows cost to make.
    Case(name: "sidebar.open", of: "projects", sizes: [10, 40]) { n in
        let stores = App.stores(), stage = Stage(width: 268)
        stores.root.sidebar = SidebarView(Sample.sidebar(projects: n))
        var round = 0
        return {
            round += 1
            stage.show(measuredSidebar(stores).inApp().id(round))
        }
    },
    Case(name: "chat.switch", of: "turns", sizes: [5, 60]) { n in
        let stores = App.stores(showing: "chat-3")
        let stage = Stage(measuredWindow(stores).inApp(), width: 1280, height: 860)
        return {
            for id in ["chat-\(n)", "chat-3"] {
                stores.root.open(.solo(id))
                stage.wait { stores.root.run?.shown.events.isEmpty == false }
            }
        }
    },
    Case(name: "panel.open", of: "lines", sizes: [200, 4000]) { n in
        App.service.diff = Sample.diff(lines: n)
        let stores = App.stores(showing: "chat-40"), run = stores.root.run!
        let stage = Stage(measuredWindow(stores).inApp(), width: 1280, height: 860)
        return {
            run.panel = .changes
            stage.settle(3)
            run.panel = nil
            stage.frame()
        }
    },
] + panes

/// Each page of the settings opened, by itself.
@MainActor private let panes = AppStore.SettingsTab.allCases.map { tab in
    Case(name: "settings.\(tab.rawValue)", of: "pages", sizes: [1]) { _ in
        let stores = App.stores()
        App.read { await stores.steward.loadSteward() }
        stores.root.settingsTab = tab
        let stage = Stage(width: 1280, height: 860)
        var round = 0
        return {
            round += 1
            stage.show(SettingsView(store: stores.root, agents: stores.agents, hostEnv: stores.hostEnv, library: stores.library) {
                StewardSettingsView(store: stores.root, steward: stores.steward)
            }.inApp().id(round))
        }
    }
}
