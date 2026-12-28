import Foundation

/// A service that stops with the app: one it started, or one an app before it started and left behind.
@MainActor
final class OwnService {
    let pid: Int32
    /// When it began, as the system counts: with its pid it names one process for good.
    let since: Int64?
    /// Nil for one taken over: it is no child of this app.
    private let process: Process?
    private var exit: DispatchSourceProcess?

    init(_ process: Process) {
        self.process = process
        pid = process.processIdentifier
        since = Self.began(pid)
    }

    init(pid: Int32, since: Int64) {
        process = nil
        self.pid = pid
        self.since = since
    }

    var running: Bool { process?.isRunning ?? (since != nil && Self.began(pid) == since) }

    /// Known only of a child of this app.
    var exitCode: Int32? { process?.terminationStatus }

    /// `ended` is called when it exits, however that comes.
    func watch(_ ended: @escaping @MainActor (OwnService) -> Void) {
        if let process {
            process.terminationHandler = { _ in Task { @MainActor in ended(self) } }
            // Gone before anyone listened.
            if !process.isRunning { Task { ended(self) } }
            return
        }
        let exit = DispatchSource.makeProcessSource(identifier: pid, eventMask: .exit, queue: .main)
        exit.setEventHandler { [weak self] in
            MainActor.assumeIsolated { if let self { ended(self) } }
        }
        exit.resume()
        self.exit = exit
    }

    /// SIGTERM, then SIGKILL when it is still there 3 seconds later.
    func end() {
        exit?.cancel()
        guard running else { return }
        kill(pid, SIGTERM)
        let deadline = Date().addingTimeInterval(3)
        while running && Date() < deadline { usleep(50_000) }
        if running { kill(pid, SIGKILL) }
    }

    /// When process `pid` began, in microseconds; nil when there is none, or it is another user's.
    nonisolated static func began(_ pid: Int32) -> Int64? {
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.size)
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        return Int64(info.pbi_start_tvsec) * 1_000_000 + Int64(info.pbi_start_tvusec)
    }
}
