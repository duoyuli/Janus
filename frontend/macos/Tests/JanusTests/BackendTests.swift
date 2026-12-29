import Foundation
@testable import JanusBase
@testable import JanusPlatform
import Testing

/// Whose service the app stops, and when. The services are scripts and plain processes in a home of their own.
@MainActor
struct BackendTests {
    private let home: URL

    init() throws {
        home = FileManager.default.temporaryDirectory.appendingPathComponent("janus-backend-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: home.appendingPathComponent("bin"), withIntermediateDirectories: true)
    }

    private func backend(_ script: String = "exec /bin/sleep 60") throws -> Backend {
        let bin = home.appendingPathComponent("bin/janus")
        try "#!/bin/sh\n\(script)\n".write(to: bin, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: bin.path)
        let port = try #require(Backend.bindable(host: "127.0.0.1", port: 0))
        return Backend(env: ["JANUS_HOME": home.path, "JANUS_ADDR": "127.0.0.1:\(port)", "JANUS_SERVER_BIN": bin.path, "SHELL": "/usr/bin/false"], startWait: 0.5)
    }

    private func failure(_ backend: Backend) -> String? {
        if case let .failed(p) = backend.phase { p.title } else { nil }
    }

    /// It may be upgrading the data: trying again waits for the same one, and starts no second.
    @Test func oneSlowToStartIsWaitedForAgain() async throws {
        defer { try? FileManager.default.removeItem(at: home) }
        let backend = try backend()
        await backend.start()
        #expect(failure(backend) == L.text("Janus 服务 30 秒内没有响应"))
        let first = try #require(backend.service)
        await backend.start()
        #expect(backend.service === first && first.running)
        backend.stop()
        #expect(!first.running && !backend.owned)
    }

    @Test func oneThatExitsIsSaidAndStartedAgain() async throws {
        defer { try? FileManager.default.removeItem(at: home) }
        let backend = try backend("exit 3")
        await backend.start()
        #expect(failure(backend) == L.text("Janus 服务退出了（退出码 \(Int32(3))）"))
        #expect(!backend.owned)
        let again = try self.backend()
        await again.start()
        #expect(again.owned)
        again.stop()
    }

    /// The app is held up while it asks the service, until the wait is over: the service exited meanwhile, and is not said to be still starting.
    @Test func oneThatExitsWhileTheAppIsHeldUpIsSaid() async throws {
        defer { try? FileManager.default.removeItem(at: home) }
        let backend = try backend("/bin/sleep 0.2; exit 3")
        Task {
            while backend.service == nil { await Task.yield() }
            usleep(1_000_000)
        }
        await backend.start()
        #expect(failure(backend) == L.text("Janus 服务退出了（退出码 \(Int32(3))）"))
        #expect(!backend.owned)
    }

    /// The app before this one crashed: the file still names its service, and nobody has the file.
    @Test func oneLeftByAnAppThatIsGoneIsTakenOverAndStopped() throws {
        defer { try? FileManager.default.removeItem(at: home) }
        let left = try sleeper(), lock = try hold(left.processIdentifier)
        defer { close(lock) }
        try name(left.processIdentifier, try #require(OwnService.began(left.processIdentifier)))
        let first = try backend(), beside = try backend()
        first.takeOver()
        #expect(first.owned)
        beside.takeOver()
        #expect(!beside.owned, "it is another app's while that runs")
        first.stop()
        left.waitUntilExit()
        #expect(try Data(contentsOf: JanusHome(url: home).ownService).isEmpty)
    }

    /// Its pid is another process's by now, or another service holds the home: neither is this app's to stop.
    @Test func oneTheFileDoesNotNameIsLeftRunning() throws {
        defer { try? FileManager.default.removeItem(at: home) }
        let other = try sleeper()
        defer { other.terminate() }
        let began = try #require(OwnService.began(other.processIdentifier))
        for (since, holder) in [(began - 1, other.processIdentifier), (began, getpid())] {
            let lock = try hold(holder)
            defer { close(lock) }
            try name(other.processIdentifier, since)
            let backend = try backend()
            backend.takeOver()
            #expect(!backend.owned)
            backend.stop()
            #expect(other.isRunning)
        }
    }

    private func sleeper() throws -> Process {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sleep")
        p.arguments = ["60"]
        try p.run()
        return p
    }

    /// The lock a service of `pid` would hold on the home.
    private func hold(_ pid: Int32) throws -> Int32 {
        let file = JanusHome(url: home).pidFile
        try "\(pid)".write(to: file, atomically: true, encoding: .utf8)
        let fd = open(file.path, O_RDWR | O_CLOEXEC)
        #expect(flock(fd, LOCK_EX | LOCK_NB) == 0)
        return fd
    }

    private func name(_ pid: Int32, _ since: Int64) throws {
        let file = JanusHome(url: home).ownService
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try "\(pid) \(since)".write(to: file, atomically: true, encoding: .utf8)
    }
}
