import AppKit
import JanusBase
import JanusPlatform
import JanusWire
import Observation

/// The backend and, while it serves, the store every view reads.
@Observable @MainActor
final class AppModel {
    let backend: Backend
    let permissions: MacPermissions
    /// The app's services and effects, built by the composition root (`AppServices`).
    let services: AppServices
    /// Set when the server answers; the window shows `MainView` while there is one.
    private(set) var store: AppStore?

    init(services: AppServices) {
        self.services = services
        let backend = Backend()
        self.backend = backend
        permissions = .live(home: backend.home)
        backend.onPhase = { [weak self] phase in
            guard let self else { return }
            store = Self.kept(store, in: phase)
        }
    }

    /// The store kept in `phase`: only a ready server has one. When the server stops serving after
    /// start-up (it exited, or the app looks for one again) the store is closed, so nothing reads
    /// the dead server, and the window goes back to the start-up page with its retry.
    static func kept(_ store: AppStore?, in phase: Backend.Phase) -> AppStore? {
        guard phase == .ready else {
            store?.close()
            return nil
        }
        return store
    }

    func start() async {
        permissions.prepareForLaunch()
        await backend.start()
        if backend.phase == .ready {
            // A test that records the demonstration (`just tour`) keeps what the app reads.
            let s = AppStore(api: API(base: backend.base, home: backend.home, tap: services.tap), services: services, permissions: permissions)
            s.serverNotice = backend.notice
            store = s
            await s.boot()
            // The server stopped while the store first read it: stop what `boot` started after that.
            if store !== s { s.close() }
        }
    }

    /// `Backend.start` stops the server this app started before looking again; leaving `.ready`
    /// drops the store.
    func retry() async {
        await start()
    }

    /// The running service is another release, or does not answer: stop it and start this app's own.
    func stopRunningAndStart() async {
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

    func newGoal() {
        guard let s = store else { return }
        if let team = s.currentTeam { s.open(.home(team.id)) } else { s.open(.newTeam) }
    }

    func openLogs() {
        NSWorkspace.shared.open(backend.home.logs)
    }

    /// GitHub's new-issue page filled in with a start-up problem and the app's version; the end of
    /// the log is already in its details, as the page shows it.
    func report(_ problem: Problem) {
        let body = Feedback.body(problem.report, info: Feedback.info(version: services.updater.current))
        _ = Feedback.open(title: Feedback.title(problem.report), body: body, with: services)
    }
}
