import Foundation

/// The orchestrator's HTTP API. Every screen reads and writes through it.
final class API: Sendable {
    let base: URL
    /// Where the local token is: every request carries it (`JanusHome.authorized`). None in tests
    /// that never reach a service.
    private let home: JanusHome?
    private let session: URLSession
    private let streams: URLSession

    init(base: URL, home: JanusHome? = nil) {
        self.base = base
        self.home = home
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 60
        session = URLSession(configuration: cfg)
        // An event stream stays open for the whole run; the server sends keep-alives.
        let long = URLSessionConfiguration.ephemeral
        long.timeoutIntervalForRequest = 24 * 3600
        long.timeoutIntervalForResource = 7 * 24 * 3600
        streams = URLSession(configuration: long)
    }

    /// The address of `path`, in the app's language: the server writes every view's words in the
    /// `lang` it is asked in, so every request says it, here and nowhere else.
    func url(_ path: String) -> URL {
        let sep = path.contains("?") ? "&" : "?"
        return URL(string: base.absoluteString + path + "\(sep)lang=\(L.serverLanguage)")!
    }

    static func q(_ s: String) -> String {
        var allowed = CharacterSet.urlQueryAllowed
        allowed.remove(charactersIn: "&=+?#/")
        return s.addingPercentEncoding(withAllowedCharacters: allowed) ?? s
    }

    func get(_ path: String, timeout: TimeInterval? = nil) async throws -> JSON {
        var req = URLRequest(url: url(path))
        if let timeout { req.timeoutInterval = timeout }
        return try await send(req)
    }

    func post(_ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil) async throws -> JSON {
        try await write("POST", path, body, timeout: timeout)
    }

    func put(_ path: String, _ body: JSON, timeout: TimeInterval? = nil) async throws -> JSON {
        try await write("PUT", path, body, timeout: timeout)
    }

    private func write(_ method: String, _ path: String, _ body: JSON, timeout: TimeInterval?) async throws -> JSON {
        var req = URLRequest(url: url(path))
        req.httpMethod = method
        if let timeout { req.timeoutInterval = timeout }
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = body.data()
        return try await send(req)
    }

    func delete(_ path: String) async throws {
        var req = URLRequest(url: url(path))
        req.httpMethod = "DELETE"
        _ = try await send(req)
    }

    /// Raw text of a response (outputs, exports).
    func text(_ path: String) async throws -> String {
        String(decoding: try await data(path), as: UTF8.self)
    }

    /// Raw bytes of a response (a digital employee's picture).
    func data(_ path: String) async throws -> Data {
        try await body(URLRequest(url: url(path)))
    }

    /// Raw bytes of a response with the content type the server named (an artifact's files).
    func file(_ path: String) async throws -> (Data, String) {
        let (data, resp) = try await response(URLRequest(url: url(path)))
        return (data, (resp as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Type") ?? "application/octet-stream")
    }

    private func send(_ req: URLRequest) async throws -> JSON {
        try JSON.parse(try await body(req))
    }

    private func authorized(_ req: URLRequest) -> URLRequest {
        home?.authorized(req) ?? req
    }

    /// The body of a successful response; a failed one throws the orchestrator's message.
    private func body(_ req: URLRequest) async throws -> Data {
        try await response(req).0
    }

    /// A successful response with its body; a failed one throws the orchestrator's message.
    private func response(_ req: URLRequest) async throws -> (Data, URLResponse) {
        let data: Data, resp: URLResponse
        do { (data, resp) = try await session.data(for: authorized(req)) } catch {
            throw APIError(status: 0, message: L.text("连不上 Janus 服务：\(error.localizedDescription)"))
        }
        let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else { throw APIError(status: status, body: data) }
        return (data, resp)
    }

    /// Server-sent events, one JSON payload per message: unnamed ones (a run's events) arrive as
    /// `.event`, named ones (the global stream's `event`, `run`, `ready`) as `.named`, and `lagged`
    /// as `.lagged`, after which the caller reads again what it follows.
    enum StreamItem { case event(JSON), named(String, JSON), lagged }

    /// A run's events (`GET /api/runs/{id}/stream?after=`), its running calls worded in the app's language.
    func stream(run: String, after: Int) -> AsyncThrowingStream<StreamItem, Error> {
        stream(path: "/api/runs/\(run)/stream?after=\(after)")
    }

    /// News of every run (`GET /api/stream`): a notice per new event and per status change.
    func streamAll() -> AsyncThrowingStream<StreamItem, Error> { stream(path: "/api/stream") }

    private func stream(path: String) -> AsyncThrowingStream<StreamItem, Error> {
        let req = authorized(URLRequest(url: url(path)))
        let streams = streams
        return AsyncThrowingStream { cont in
            let task = Task {
                do {
                    let (bytes, resp) = try await streams.bytes(for: req)
                    let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
                    guard status == 200 else { throw APIError(status: status, message: L.text("事件流打开失败（HTTP \(status)）")) }
                    var name = ""
                    for try await line in bytes.lines {
                        if line.hasPrefix("event:") {
                            name = line.dropFirst(6).trimmingCharacters(in: .whitespaces)
                        } else if line.hasPrefix("data:") {
                            let payload = line.dropFirst(5).trimmingCharacters(in: .whitespaces)
                            if name == "lagged" { cont.yield(.lagged) } else if let v = try? JSON.parse(Data(payload.utf8)) {
                                cont.yield(name.isEmpty ? .event(v) : .named(name, v))
                            }
                            name = ""
                        }
                    }
                    cont.finish()
                } catch { cont.finish(throwing: error) }
            }
            cont.onTermination = { _ in task.cancel() }
        }
    }
}
