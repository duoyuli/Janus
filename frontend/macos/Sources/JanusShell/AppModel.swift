import AppKit
import JanusBase
import JanusPlatform
import JanusState
import JanusWire
import Observation

/// The backend and, while it serves, the stores the views read.
@Observable @MainActor
package final class AppModel {
    package let backend: Backend
    package let permissions: MacPermissions
    /// The app's services and effects, built by the composition root (`AppServices`).
    package let services: AppServices
    /// Builds the stores on a server that answers (`AppStores.assemble`).
    @ObservationIgnored private let assemble: AppStores.Assemble
    /// Set when the server answers; the window shows `MainView` while there are some.
    package private(set) var stores: AppStores?
    /// The shared root of the stores, while the server serves.
    package var store: AppStore? { stores?.root }

    /// Opens the main window, or brings it back. Given by the window, which opens at every launch.
    @ObservationIgnored var openWindow: () -> Void = {}

    package init(services: AppServices, assemble: @escaping AppStores.Assemble) {
        self.services = services
        self.assemble = assemble
        let backend = Backend()
        self.backend = backend
        permissions = .live(home: backend.home)
        backend.onPhase = { [weak self] phase in
            guard let self else { return }
            stores = Self.kept(stores, in: phase)
        }
        services.notifier.onOpen = { [weak self] run, owner in
            guard let self else { return }
            openWindow()
            self.services.effects.activate()
            stores?.endTour()
            store?.open(.record(run, owner))
        }
        services.notifier.shown = { [weak self] in self?.stores?.runInView }
        services.notifier.onFront = { [weak self] in
            guard let store = self?.store else { return }
            Task { await store.inbox.see(store) }
        }
    }

    /// The stores kept in `phase`: only a ready server has them. When the server stops serving
    /// after start-up (it exited, or the app looks for one again) they are closed, so nothing reads
    /// the dead server, and the window goes back to the start-up page with its retry.
    static func kept(_ stores: AppStores?, in phase: Backend.Phase) -> AppStores? {
        guard phase == .ready else {
            stores?.close()
            return nil
        }
        return stores
    }

    package func start() async {
        permissions.prepareForLaunch()
        await backend.start()
        if backend.phase == .ready {
            // A test that records the demonstration (`just tour`) keeps what the app reads.
            let s = assemble(API(base: backend.base, home: backend.home, tap: services.tap), permissions)
            s.root.serverNotice = backend.notice
            stores = s
            await s.boot()
            // The server stopped while the stores first read it: stop what `boot` started after that.
            if stores !== s { s.close() }
        }
    }

    /// `Backend.start` goes on waiting for a server that still starts; leaving `.ready` drops the store.
    func retry() async {
        await start()
    }

    /// The running service is another release, or does not answer: stop it and start this app's own.
    package func stopRunningAndStart() async {
        await backend.stopRunning()
        await start()
    }

    func refresh() async {
        guard let s = store else { return }
        await s.loadSetup()
        await s.loadRuns()
        await s.loadRuntimes(quiet: true)
        await s.run?.read()
    }

    func openLogs() {
        services.effects.open(backend.home.logs)
    }

    /// GitHub's new-issue page filled in with a start-up problem and the app's version; the end of
    /// the log is already in its details, as the page shows it.
    func report(_ problem: Problem) {
        let body = Feedback.body(problem.report, info: Feedback.info(version: services.updater.current))
        _ = Feedback.open(title: Feedback.title(problem.report), body: body, with: services)
    }
}
