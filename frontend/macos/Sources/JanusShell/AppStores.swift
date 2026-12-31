import Foundation
import JanusBase
import JanusPlatform
import JanusProjects
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import JanusWire
import Observation

/// The stores of one server, as `assemble` builds them: the shared root every page reads, and each
/// feature's store, registered with the root's global stream. The window's pages take from here the stores they
/// use, and only those. The demonstration has stores of its own, assembled the same way on its
/// recording (`Tour`).
// @project-doc docs/architecture/20261031-frontend.md#stores
@Observable @MainActor
package final class AppStores {
    /// Builds the stores on `api`, with `permissions` (none: macOS is not asked).
    package typealias Assemble = @MainActor (API, MacPermissions?) -> AppStores

    package let root: AppStore
    package let steward: StewardStore
    package let start: StartStore
    package let loops: LoopsStore
    package let memory: MemoryStore
    package let library: LibraryStore
    package let hostEnv: HostEnvStore
    package let agents: AgentsStore
    package let sidebar: SidebarModel
    /// How stores are built, for the demonstration's.
    @ObservationIgnored let assemble: Assemble
    /// The demonstration shown over the window, on stores of its own (`startTour`).
    package private(set) var tour: Tour?

    init(root: AppStore, steward: StewardStore, start: StartStore, loops: LoopsStore, memory: MemoryStore, library: LibraryStore, hostEnv: HostEnvStore, agents: AgentsStore, sidebar: SidebarModel, assemble: @escaping Assemble) {
        self.root = root
        self.steward = steward
        self.start = start
        self.loops = loops
        self.memory = memory
        self.library = library
        self.hostEnv = hostEnv
        self.agents = agents
        self.sidebar = sidebar
        self.assemble = assemble
    }

    /// How the stores of a server are built: the shared root, then each feature's store on it,
    /// each registered once with the root's global stream, and the ports between features plugged
    /// in. The app's, the demonstration's and the tests' alike; the composition root picks the
    /// services (`AppDelegate`).
    package static func assemble(_ services: AppServices) -> Assemble {
        func build(_ api: API, _ permissions: MacPermissions?) -> AppStores {
            let root = AppStore(api: api, services: services, permissions: permissions)
            let steward = StewardStore(root: root)
            let start = StartStore(root: root)
            let loops = LoopsStore(root: root)
            let memory = MemoryStore(root: root)
            let library = LibraryStore(root: root)
            let hostEnv = HostEnvStore(root: root)
            let agents = AgentsStore(root: root)
            let sidebar = SidebarModel(store: root)
            root.listen([steward, agents, loops, memory, library, sidebar])
            root.startsWork = start
            return AppStores(root: root, steward: steward, start: start, loops: loops, memory: memory, library: library, hostEnv: hostEnv, agents: agents, sidebar: sidebar, assemble: build)
        }
        return build
    }

    /// What every page reads first, then the global stream; the guide for a Janus not set up yet,
    /// and the first page.
    func boot() async {
        async let m: Void = root.loadMeta()
        async let r: Void = root.loadRuns()
        _ = await (m, r)
        await root.loadSetup()
        await library.loadLibrary()
        await root.inbox.refresh(root)
        root.followEvents()
        root.openGuideIfNew()
        root.land()
    }

    /// The demonstration's stores read what its pages show from the recording: no guide, no
    /// landing page of their own, nothing told to the system.
    func bootTour() async {
        async let m: Void = root.loadMeta()
        async let r: Void = root.loadRuns()
        _ = await (m, r)
        await root.loadSetup()
        await root.inbox.refresh(root)
        await steward.loadSteward()
        root.followEvents()
    }

    /// Stop what the stores do on their own: their server stopped serving, and the app lets them go.
    func close() {
        root.close()
    }

    /// Show the demonstration over the window, on its own stores; the person's pages stay as they
    /// are underneath. False when this app has no recording to play.
    @discardableResult
    package func startTour() -> Bool {
        guard tour == nil else { return true }
        guard let t = Tour.make(assemble: assemble) else {
            root.show(L.text("这个版本没有带演示"))
            return false
        }
        root.showingSettings = false
        if root.guideShown { root.sheet = nil }
        t.owner = self
        tour = t
        Task { await t.start() }
        return true
    }

    /// Leave the demonstration; `setUp` goes on to the guide's way of setting Janus up.
    package func endTour(setUp: Bool = false) {
        tour?.close()
        tour = nil
        if setUp { root.show(.guide) }
        // The page under it is in view again, with the delivery that came meanwhile.
        Task { await root.inbox.see(root) }
    }

    /// The task or chat the person looks at: none while the settings or the demonstration cover its page.
    var runInView: String? { tour == nil && !root.showingSettings ? root.shownRun : nil }
}
