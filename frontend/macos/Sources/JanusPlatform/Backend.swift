import Foundation
import JanusBase
import Observation

/// The orchestrator process behind the window.
///
/// On launch the app looks for a Janus serving this Janus home: at the configured address
/// (`JANUS_ADDR`, else `addr` in `<home>/config.toml`, else 127.0.0.1:7878), then at the address the Janus
/// holding the lock on `<home>/janus.pid` logged. If there is one (the launchd service, or
/// `just dev`), the app uses it. Otherwise it starts the `janus-server` binary bundled in
/// Janus.app, on the configured port or, when another program holds it, the next free one, and
/// stops it again when the app quits; one that an app before it started and left behind (it crashed)
/// is taken as its own. Either way the data stays in Janus home.
///
/// A running Janus of another release is not used: data upgrades run when a service starts, so an
/// installed app on an older service would show data the new release has not upgraded. The app
/// says so and offers to stop that service and start its own (`stopRunning`). So does a Janus that
/// holds this home but does not answer (stuck before it serves): the app waits for it a while
/// first, as it may still be starting.
// @project-doc docs/architecture/20261031-frontend.md#server_process
@Observable @MainActor
package final class Backend {
    /// `stale`: a Janus of another release runs; `held`: a Janus holds this home but does not answer.
    /// Both offer to stop it.
    package enum Phase: Equatable { case starting(String), ready, failed(Problem), stale(String), held(String) }

    /// How long a Janus holding this home may take to answer before the app offers to stop it: it
    /// may be upgrading the data, or launchd may have just started it.
    nonisolated static let ownerWait: TimeInterval = 15
    /// How long the service the app started may take before the page says it does not answer. A test waits less.
    private let startWait: TimeInterval

    package private(set) var phase: Phase = .starting(L.text("正在启动 Janus 服务…")) {
        didSet { if phase != oldValue { onPhase?(phase) } }
    }
    /// Told every new phase, the server exiting after start-up included (`AppModel.kept`).
    @ObservationIgnored package var onPhase: ((Phase) -> Void)?
    /// Whether the server it uses is the app's own, and so stops with it.
    package var owned: Bool { service != nil }
    package let home: JanusHome
    /// The address Janus is configured for.
    let configured: String
    /// The address in use: the configured one, or the one the app moved to.
    private(set) var addr: String
    /// Why the address differs from the configured one, shown in the sidebar.
    package private(set) var notice: String?
    package var base: URL { URL(string: "http://\(addr)")! }
    var logFile: URL { home.serviceLog }

    private(set) var service: OwnService?
    /// Open and locked while the app has a service of its own, which it names: the system lets it go with the
    /// app, however that ends, so another app can take the service over only then.
    @ObservationIgnored private var claim: FileHandle?
    private let env: [String: String]

    package init(env: [String: String] = ProcessInfo.processInfo.environment, startWait: TimeInterval = 30) {
        self.env = env
        self.startWait = startWait
        let home = JanusHome.current(env)
        self.home = home
        // Same rule as the server's config.rs and the justfile's `_addr`.
        configured = env["JANUS_ADDR"].flatMap { $0.isEmpty ? nil : $0 } ?? Self.config(home, "addr") ?? "127.0.0.1:7878"
        addr = configured
    }

    /// A string setting from `<home>/config.toml` (`key = "value"` lines).
    nonisolated static func config(_ home: JanusHome, _ key: String) -> String? {
        guard let text = try? String(contentsOf: home.config, encoding: .utf8) else { return nil }
        for line in text.split(separator: "\n") {
            let l = line.trimmingCharacters(in: .whitespaces)
            guard let eq = l.firstIndex(of: "="), l[..<eq].trimmingCharacters(in: .whitespaces) == key else { continue }
            let v = l[l.index(after: eq)...].trimmingCharacters(in: .whitespaces)
            if v.count >= 2 && v.hasPrefix("\"") && v.hasSuffix("\"") { return String(v.dropFirst().dropLast()) }
        }
        return nil
    }

    /// Node.js shipped in Janus.app (Contents/Resources/node), for the runtimes.
    nonisolated static func bundledNode() -> URL? {
        guard let res = Bundle.main.resourceURL else { return nil }
        let node = res.appendingPathComponent("node/bin/node")
        return FileManager.default.isExecutableFile(atPath: node.path) ? node : nil
    }

    /// Connect to a Janus serving this home, or start one. One this app started that has not answered
    /// yet is waited for again: it may be upgrading the data. Any other of its own is stopped first:
    /// found again on its port it would pass for one the app does not own.
    package func start() async {
        if case .failed = phase, let started = service, started.running {
            phase = .starting(L.text("Janus 服务还在启动，接着等它应答…"))
            if await settled(started) { return }
        }
        stop()
        phase = .starting(L.text("正在连接 Janus 服务…"))
        addr = configured
        notice = nil
        if let meta = await homeMeta(configured) { use(running: meta); return }
        // A Janus already owns this home (single instance), maybe on another port: use it.
        if let other = runningOwnerAddr() {
            phase = .starting(L.text("另一个 Janus 正在使用 \(home.path)，等它应答…"))
            let deadline = Date().addingTimeInterval(Self.ownerWait)
            while Self.lockHolder(home.pidFile) != nil {
                if let meta = await homeMeta(other) {
                    addr = other
                    notice = other == configured ? nil : L.text("已在运行的 Janus 使用 \(other)")
                    use(running: meta)
                    return
                }
                if Date() >= deadline {
                    phase = .held(L.text("另一个 Janus 正在使用 \(home.path)，但 \(Int(Self.ownerWait)) 秒没有应答（\(other)），可能卡住了。停止它，应用就启动自己的服务。"))
                    return
                }
                try? await Task.sleep(nanoseconds: 500_000_000)
            }
            // It exited while the app waited: start one.
        }
        guard let bin = Self.serverBinary(env) else {
            phase = .failed(Self.missingServer(fromSource: Self.fromSource))
            return
        }
        // The port can be taken between the check and the server binding it: try a few.
        var tried: Set<UInt16> = []
        for _ in 0..<3 {
            guard let (host, port) = Self.split(configured), let free = Self.freePort(host: host, from: port, skipping: tried) else {
                phase = .failed(Self.badAddress(configured, config: home.config.path, fromSource: Self.fromSource))
                return
            }
            tried.insert(free)
            addr = "\(host):\(free)"
            notice = free == port ? nil : L.text("端口 \(String(port)) 被其他程序占用，改用 \(String(free))")
            phase = .starting(notice.map { L.text("\($0)，正在启动 Janus 服务…") } ?? L.text("正在启动 Janus 服务…"))
            let started: OwnService
            do { started = try launch(bin) } catch {
                phase = .failed(Problem(title: L.text("Janus 服务程序没能运行"),
                                       fix: L.text("点「重试」。还不行的话重新下载安装 Janus，并把详细信息反馈给我们。"),
                                       detail: error.localizedDescription))
                return
            }
            if await settled(started) { return }
        }
    }

    /// Wait for a service the app started to answer. Whether the phase now says how that went; false when it
    /// lost the race for its port, and is to be started on another.
    private func settled(_ started: OwnService) async -> Bool {
        let deadline = Date().addingTimeInterval(startWait)
        while service === started && started.running {
            if await servesThisHome(addr) {
                if service === started { phase = .ready }
                return true
            }
            // It may have exited while the app waited for the answer: that is said below, whatever the time.
            if Date() >= deadline, started.running {
                guard service === started else { return true }
                // It goes on: it is not known to be stuck, and ended while it upgrades the data it would only begin again.
                phase = .failed(Problem(title: L.text("Janus 服务 30 秒内没有响应"),
                                       fix: L.text("Mac 很忙或数据很多时会这样。服务还在启动，点「重试」接着等，不会打断它。一直这样的话，退出 Janus 再打开；原因多半在日志的最后几行（详细信息里）。"),
                                       owner: .wait, detail: logTail()))
                return true
            }
            try? await Task.sleep(nanoseconds: 300_000_000)
        }
        ended(started)
        // Stopped by the person meanwhile: they quit.
        guard case .failed = phase else { return true }
        return !logTail(lines: 6).contains("Address already in use")
    }

    /// The service stopped on its own, while it starts or later. Said once, whoever sees it first.
    private func ended(_ started: OwnService) {
        guard service === started else { return }
        service = nil
        letGo()
        phase = .failed(Self.exited(started.exitCode, log: logTail()))
    }

    /// Use a Janus found running, unless it is another release than this app.
    private func use(running meta: JSON) {
        let app = Self.appVersion
        if Self.isStale(server: meta["version"].string, app: app) {
            let server = meta["version"].string ?? L.text("旧版本")
            phase = .stale(L.text("正在运行的是另一个版本的 Janus 服务（\(server)），应用是 \(app)。停掉它，应用就启动这个版本自带的服务。"))
            return
        }
        takeOver()
        phase = .ready
    }

    /// The service that answers was started by an app that is gone: it is this one's now, and stops with it.
    /// One started in another way is not in the file, and is left alone.
    func takeOver() {
        guard service == nil, let left = claimed() else { return }
        claim = left
        let said = String(decoding: left.readDataToEndOfFile(), as: UTF8.self).split(separator: " ")
        guard said.count == 2, let pid = Int32(said[0]), let since = Int64(said[1]),
              Self.lockHolder(home.pidFile) == pid, OwnService.began(pid) == since else { return letGo() }
        own(OwnService(pid: pid, since: since))
    }

    private func own(_ started: OwnService) {
        service = started
        if claim == nil { claim = claimed() }
        if let claim, let since = started.since {
            try? claim.truncate(atOffset: 0)
            try? claim.write(contentsOf: Data("\(started.pid) \(since)".utf8))
        }
        started.watch { [weak self] in self?.ended($0) }
    }

    /// The file that says whose the service is; nil while another app has it, or it cannot be written.
    private func claimed() -> FileHandle? {
        try? FileManager.default.createDirectory(at: home.ownService.deletingLastPathComponent(), withIntermediateDirectories: true)
        let fd = open(home.ownService.path, O_RDWR | O_CREAT | O_CLOEXEC, 0o600)
        guard fd >= 0 else { return nil }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            close(fd)
            return nil
        }
        return FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    }

    private func letGo() {
        try? claim?.truncate(atOffset: 0)
        try? claim?.close()
        claim = nil
    }

    /// This app's release; "0" when it runs from source (`just mac`).
    nonisolated static let appVersion = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"
    /// An app run from source is a developer's: only its start pages name developer commands and
    /// variables (`just`, `JANUS_SERVER_BIN`). An installed one says what its own buttons do.
    package nonisolated static var fromSource: Bool { appVersion == "0" }

    static func missingServer(fromSource: Bool) -> Problem {
        if fromSource { return Problem(title: L.text("找不到 Janus 服务程序"), fix: L.text("源码运行先 just install，或者设置 JANUS_SERVER_BIN。"), owner: .user) }
        return Problem(title: L.text("应用里缺少 Janus 服务程序"), fix: L.text("安装包可能不完整。重新下载安装 Janus。"), owner: .user)
    }

    static func badAddress(_ addr: String, config: String, fromSource: Bool) -> Problem {
        Problem(title: L.text("\(addr) 不是有效的监听地址"),
                fix: fromSource ? L.text("检查 JANUS_ADDR 或 config.toml 的 addr。") : L.text("检查 \(config) 里的 addr。"),
                owner: .user)
    }

    /// The service stopped on its own: its log's last lines usually say why.
    static func exited(_ status: Int32?, log: String) -> Problem {
        Problem(title: status.map { L.text("Janus 服务退出了（退出码 \($0)）") } ?? L.text("Janus 服务退出了"),
                fix: L.text("点「重试」重新启动。又退出的话，原因多半在日志的最后几行（详细信息里），把它反馈给我们。"),
                detail: log)
    }

    /// Whether a running service is another release than an installed app. An app run from
    /// source (version "0") uses whatever runs.
    nonisolated static func isStale(server: String?, app: String) -> Bool {
        app != "0" && server != app
    }

    /// Stop the Janus holding the lock on `<home>/janus.pid`: SIGTERM, then SIGKILL when it still
    /// holds the lock 5 seconds later (one stuck does not end). Only the lock's holder is signalled,
    /// never a process the pid in a file left behind now names.
    package func stopRunning() async {
        for sig in [SIGTERM, SIGKILL] {
            guard let pid = Self.lockHolder(home.pidFile), pid != service?.pid, kill(pid, sig) == 0 else { return }
            for _ in 0..<50 where Self.lockHolder(home.pidFile) != nil { try? await Task.sleep(nanoseconds: 100_000_000) }
        }
    }

    /// Stops the app's own server. One it found running is left alone.
    package func stop() {
        guard let started = service else { return }
        service = nil
        started.end()
        letGo()
    }

    /// Whether a Janus answers at `addr` with this Janus home's data. Something else on the port
    /// (another program, or a Janus of another home) does not count.
    private func servesThisHome(_ addr: String, timeout: TimeInterval = 1.5) async -> Bool {
        await homeMeta(addr, timeout: timeout) != nil
    }

    /// `/api/meta` of the Janus at `addr`, if it serves this Janus home. It is asked with this
    /// home's local token: a Janus of another home lets it not in.
    private func homeMeta(_ addr: String, timeout: TimeInterval = 1.5) async -> JSON? {
        guard let url = URL(string: "http://\(addr)/api/meta") else { return nil }
        var req = URLRequest(url: url)
        req.timeoutInterval = timeout
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = timeout
        guard let (data, resp) = try? await URLSession(configuration: cfg).data(for: home.authorized(req)),
              (resp as? HTTPURLResponse)?.statusCode == 200,
              let meta = try? JSON.parse(data), meta["kinds"].exists, let dir = meta["home"].string else { return nil }
        return Self.samePath(dir, home.path) ? meta : nil
    }

    nonisolated static func samePath(_ a: String, _ b: String) -> Bool {
        URL(fileURLWithPath: a).resolvingSymlinksInPath().standardizedFileURL.path == URL(fileURLWithPath: b).resolvingSymlinksInPath().standardizedFileURL.path
    }

    /// The pid in `<home>/janus.pid` while a Janus holds the lock on it (the server's `lock_home`),
    /// else nil. The file stays after the server exits, and after a restart of the Mac its pid can
    /// belong to any other process: only the lock says a Janus runs.
    nonisolated static func lockHolder(_ pidFile: URL) -> Int32? {
        let fd = open(pidFile.path, O_RDONLY)
        guard fd >= 0 else { return nil }
        defer { close(fd) }
        if flock(fd, LOCK_EX | LOCK_NB) == 0 {
            flock(fd, LOCK_UN)
            return nil
        }
        guard errno == EWOULDBLOCK else { return nil }
        return (try? String(contentsOf: pidFile, encoding: .utf8)).flatMap { Int32($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
    }

    /// The address of the Janus holding `<home>/janus.pid`: the last
    /// "http://<addr>  ·  home <home>" line it wrote to janus.log.
    private func runningOwnerAddr() -> String? {
        guard let pid = Self.lockHolder(home.pidFile), pid != service?.pid else { return nil }
        guard let log = try? String(contentsOf: home.janusLog, encoding: .utf8) else { return configured }
        for line in log.split(separator: "\n").reversed() {
            guard let r = line.range(of: #"http://(\S+)\s+·\s+home (.+)$"#, options: .regularExpression) else { continue }
            let m = line[r]
            let parts = m.dropFirst("http://".count).split(separator: " ", maxSplits: 1)
            guard let a = parts.first, let h = m.range(of: "home ") else { continue }
            if Self.samePath(String(m[h.upperBound...]), home.path) { return String(a) }
        }
        return configured
    }

    nonisolated static func split(_ addr: String) -> (String, UInt16)? {
        guard let i = addr.lastIndex(of: ":"), let port = UInt16(addr[addr.index(after: i)...]) else { return nil }
        let host = String(addr[..<i])
        return (host.isEmpty ? "127.0.0.1" : host, port)
    }

    /// `port` if nothing listens on it, else the next free one within 20, else one the system picks.
    nonisolated static func freePort(host: String, from port: UInt16, skipping: Set<UInt16> = []) -> UInt16? {
        let candidates = (0...20).compactMap { UInt16(exactly: Int(port) + $0) }.filter { !skipping.contains($0) }
        if let p = candidates.first(where: { bindable(host: host, port: $0) != nil }) { return p }
        return bindable(host: host, port: 0)
    }

    /// Binds a socket the way the server will (SO_REUSEADDR, like Rust's TcpListener) and returns
    /// the port it got, or nil when the address is taken.
    nonisolated static func bindable(host: String, port: UInt16) -> UInt16? {
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        defer { close(fd) }
        var on: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &on, socklen_t(MemoryLayout<Int32>.size))
        var sa = sockaddr_in()
        sa.sin_family = sa_family_t(AF_INET)
        sa.sin_port = port.bigEndian
        guard inet_pton(AF_INET, host == "localhost" ? "127.0.0.1" : host, &sa.sin_addr) == 1 else { return nil }
        let ok = withUnsafePointer(to: &sa) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } }
        guard ok == 0 else { return nil }
        var got = sockaddr_in()
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafeMutablePointer(to: &got) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(fd, $0, &len) } }
        return UInt16(bigEndian: got.sin_port)
    }

    /// The bundled server (Janus.app/Contents/MacOS/janus-server), else one named by
    /// `JANUS_SERVER_BIN`, else the one `just install` puts in Janus home.
    static func serverBinary(_ env: [String: String]) -> URL? {
        let fm = FileManager.default
        var candidates: [URL] = []
        if let u = Bundle.main.url(forAuxiliaryExecutable: "janus-server") { candidates.append(u) }
        if let p = env["JANUS_SERVER_BIN"], !p.isEmpty { candidates.append(URL(fileURLWithPath: p)) }
        candidates.append(JanusHome.current(env).server)
        return candidates.first { fm.isExecutableFile(atPath: $0.path) }
    }

    private func launch(_ bin: URL) throws -> OwnService {
        let fm = FileManager.default
        try fm.createDirectory(at: logFile.deletingLastPathComponent(), withIntermediateDirectories: true)
        if !fm.fileExists(atPath: logFile.path) { fm.createFile(atPath: logFile.path, contents: nil) }
        let log = try FileHandle(forWritingTo: logFile)
        log.seekToEndOfFile()

        let p = Process()
        p.executableURL = bin
        var env = self.env
        // Apps opened from Finder get a minimal PATH; agents need node, git and their own CLIs.
        env["PATH"] = Self.userPath()
        // The bundled Node.js runs the runtimes and their npm installs, so the Mac needs no
        // Node of its own. A node the person configured (JANUS_NODE, `node` in config.toml) wins.
        if let node = Self.bundledNode() {
            env["PATH"] = node.deletingLastPathComponent().path + ":" + (env["PATH"] ?? "")
            if (env["JANUS_NODE"] ?? "").isEmpty && Self.config(home, "node") == nil { env["JANUS_NODE"] = node.path }
        }
        env["JANUS_ADDR"] = addr
        p.environment = env
        p.currentDirectoryURL = fm.homeDirectoryForCurrentUser
        p.standardOutput = log
        p.standardError = log
        p.standardInput = FileHandle.nullDevice
        try p.run()
        let started = OwnService(p)
        own(started)
        return started
    }

    func logTail(lines: Int = 12) -> String {
        guard let text = try? String(contentsOf: logFile, encoding: .utf8) else { return "" }
        return text.split(separator: "\n", omittingEmptySubsequences: false).suffix(lines).joined(separator: "\n")
    }

    /// The PATH the user's login shell sets up (Homebrew, nvm, ~/.local/bin …), with common
    /// install locations added in case the shell could not be asked.
    nonisolated static func userPath() -> String {
        let env = ProcessInfo.processInfo.environment
        let shell = env["SHELL"].flatMap { $0.isEmpty ? nil : $0 } ?? "/bin/zsh"
        var parts: [String] = []
        for args in [["-ilc"], ["-lc"]] {
            if let out = run(shell, args + ["printf '__JANUS_PATH__%s' \"$PATH\""], timeout: 5),
               let r = out.range(of: "__JANUS_PATH__") {
                parts = out[r.upperBound...].trimmingCharacters(in: .whitespacesAndNewlines).split(separator: ":").map(String.init)
                if !parts.isEmpty { break }
            }
        }
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let extra = ["/opt/homebrew/bin", "/usr/local/bin", "\(home)/.local/bin", "\(home)/.cargo/bin", "\(home)/.bun/bin", "\(home)/.volta/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        parts += (env["PATH"] ?? "").split(separator: ":").map(String.init) + extra
        var seen = Set<String>()
        return parts.filter { !$0.isEmpty && seen.insert($0).inserted }.joined(separator: ":")
    }

    nonisolated private static func run(_ cmd: String, _ args: [String], timeout: TimeInterval) -> String? {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: cmd)
        p.arguments = args
        let out = Pipe()
        p.standardOutput = out
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return nil }
        let deadline = Date().addingTimeInterval(timeout)
        while p.isRunning && Date() < deadline { usleep(20_000) }
        if p.isRunning { p.terminate(); return nil }
        return String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    }
}
