import Foundation
import JanusBase
import JanusPlatform
import JanusWire
import Observation

/// The stores of one server, as the composition root assembles them (`AppDelegate.assemble`): the
/// shared root every page reads, and each feature's store, registered with the root's global
/// stream. The window's pages take from here the stores they use, and only those. The
/// demonstration has stores of its own, assembled the same way on its recording (`Tour`).
// @project-doc docs/architecture/20261031-frontend.md#stores
@Observable @MainActor
final class AppStores {
    /// Builds the stores on `api`, with `permissions` (none: macOS is not asked).
    typealias Assemble = @MainActor (API, MacPermissions?) -> AppStores

    let root: AppStore
    let steward: StewardStore
    let chats: ChatsStore
    let loops: LoopsStore
    let memory: MemoryStore
    let library: LibraryStore
    let devices: DevicesStore
    let agents: AgentsStore
    let teams: TeamsStore
    /// How stores are built, for the demonstration's.
    @ObservationIgnored let assemble: Assemble
    /// The demonstration shown over the window, on stores of its own (`startTour`).
    private(set) var tour: Tour?

    init(root: AppStore, steward: StewardStore, chats: ChatsStore, loops: LoopsStore, memory: MemoryStore, library: LibraryStore, devices: DevicesStore, agents: AgentsStore, teams: TeamsStore, assemble: @escaping Assemble) {
        self.root = root
        self.steward = steward
        self.chats = chats
        self.loops = loops
        self.memory = memory
        self.library = library
        self.devices = devices
        self.agents = agents
        self.teams = teams
        self.assemble = assemble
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
    func startTour() -> Bool {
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
    func endTour(setUp: Bool = false) {
        tour?.close()
        tour = nil
        if setUp { root.show(.guide) }
    }
}
