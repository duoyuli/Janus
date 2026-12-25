import Foundation
import JanusBase

/// The HTTP methods the app sends.
package enum HTTPMethod: String {
    case get = "GET", post = "POST", put = "PUT", delete = "DELETE"
}

/// Where what the service answers goes besides the caller: the end-to-end driver taps it to record
/// the demonstration (`just tour`). The app has none.
package protocol ResponseTap: Sendable {
    /// `answer` came back for `GET path`.
    func note(_ path: String, _ answer: JSON)
}

/// What the app reads instead of a service: the demonstration's recording (`TourReplay`). Nothing
/// is sent.
package protocol ServedReplay: AnyObject, Sendable {
    /// The answer to `GET path`.
    func answer(_ path: String) -> JSON
    /// A request that would have changed something.
    func wrote(_ method: String, _ path: String, _ body: JSON)
    /// The event stream; `ready` for the global one.
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error>
}

/// The orchestrator's HTTP API. Every screen reads and writes through it.
package final class API: Sendable {
    package let base: URL
    /// Where the local token is: every request carries it (`JanusHome.authorized`). None in tests
    /// that never reach a service.
    private let home: JanusHome?
    private let session: URLSession
    private let streams: URLSession
    /// The demonstration's recording, played back instead of a server (`Tour`): nothing is sent.
    package let replay: (any ServedReplay)?
    /// Where what is read goes too while `just tour` records the demonstration; nil otherwise.
    private let tap: (any ResponseTap)?

    package init(base: URL, home: JanusHome? = nil, tap: (any ResponseTap)? = nil) {
        self.base = base
        self.home = home
        self.tap = tap
        replay = nil
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 60
        session = URLSession(configuration: cfg)
        // An event stream stays open for the whole run; the server sends keep-alives.
        let long = URLSessionConfiguration.ephemeral
        long.timeoutIntervalForRequest = 24 * 3600
        long.timeoutIntervalForResource = 7 * 24 * 3600
        streams = URLSession(configuration: long)
    }

    /// The API of the demonstration: every answer comes from `replay`.
    package init(replay: any ServedReplay) {
        base = URL(string: "http://tour.invalid")!
        home = nil
        tap = nil
        self.replay = replay
        session = URLSession(configuration: .ephemeral)
        streams = session
    }

    /// The address of `path`, in the app's language: the server writes every view's words in the
    /// `lang` it is asked in, so every request says it, here and nowhere else.
    func url(_ path: String) -> URL {
        let sep = path.contains("?") ? "&" : "?"
        return URL(string: base.absoluteString + path + "\(sep)lang=\(L.serverLanguage)")!
    }

    package static func q(_ s: String) -> String {
        var allowed = CharacterSet.urlQueryAllowed
        allowed.remove(charactersIn: "&=+?#/")
        return s.addingPercentEncoding(withAllowedCharacters: allowed) ?? s
    }

    package func get(_ path: String, timeout: TimeInterval? = nil) async throws -> JSON {
        if let replay { return replay.answer(path) }
        var req = URLRequest(url: url(path))
        if let timeout { req.timeoutInterval = timeout }
        let answer = try await send(req)
        tap?.note(path, answer)
        return answer
    }

    package func post(_ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil) async throws -> JSON {
        try await send(.post, path, body, timeout: timeout)
    }

    package func put(_ path: String, _ body: JSON, timeout: TimeInterval? = nil) async throws -> JSON {
        try await send(.put, path, body, timeout: timeout)
    }

    package func delete(_ path: String) async throws {
        _ = try await send(.delete, path)
    }

    /// A request of any method: a read (`body` unused), or a write with `body` (none for a delete);
    /// the server's reply either way (a deleted run's says where its uncommitted changes were kept).
    package func send(_ method: HTTPMethod, _ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil) async throws -> JSON {
        if method == .get { return try await get(path, timeout: timeout) }
        if let replay {
            replay.wrote(method.rawValue, path, method == .delete ? [:] : body)
            return [:]
        }
        var req = URLRequest(url: url(path))
        req.httpMethod = method.rawValue
        if let timeout { req.timeoutInterval = timeout }
        if method == .delete { return try await send(req) }
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = body.data()
        return try await send(req)
    }

    /// Raw text of a response (outputs, exports).
    package func text(_ path: String) async throws -> String {
        String(decoding: try await data(path), as: UTF8.self)
    }

    /// Raw bytes of a response (a digital employee's picture).
    package func data(_ path: String) async throws -> Data {
        if replay != nil { return Data() }
        return try await body(URLRequest(url: url(path)))
    }

    private func send(_ req: URLRequest) async throws -> JSON {
        try JSON.parse(try await body(req))
    }

    private func authorized(_ req: URLRequest) -> URLRequest {
        home?.authorized(req) ?? req
    }

    /// The body of a successful response; a failed one throws the orchestrator's message.
    private func body(_ req: URLRequest) async throws -> Data {
        let data: Data, resp: URLResponse
        do { (data, resp) = try await session.data(for: authorized(req)) } catch {
            throw APIError(status: 0, message: L.text("连不上 Janus 服务：\(error.localizedDescription)"))
        }
        let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else { throw APIError(status: status, body: data) }
        return data
    }

    /// Server-sent events, one JSON payload per message: unnamed ones (a run's events) arrive as
    /// `.event`, named ones (the global stream's `event`, `run`, `ready`) as `.named`, and `lagged`
    /// as `.lagged`, after which the caller reads again what it follows.
    package enum StreamItem { case event(JSON), named(String, JSON), lagged }

    /// A run's or a Solo's events (`GET {record}/stream?after=`, `record` being `/api/runs/{id}` or
    /// `/api/solos/{id}`), its running calls worded in the app's language.
    package func stream(record: String, after: Int) -> AsyncThrowingStream<StreamItem, Error> {
        if let replay { return replay.stream(ready: false) }
        return stream(path: "\(record)/stream?after=\(after)")
    }

    /// News of every run (`GET /api/stream`): a notice per new event and per status change.
    package func streamAll() -> AsyncThrowingStream<StreamItem, Error> { replay?.stream(ready: true) ?? stream(path: "/api/stream") }

    private func stream(path: String) -> AsyncThrowingStream<StreamItem, Error> {
        let req = authorized(URLRequest(url: url(path)))
        let streams = streams
        return AsyncThrowingStream { cont in
            let task = Task {
                do {
                    let (bytes, resp) = try await streams.bytes(for: req)
                    let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
                    guard status == 200 else { throw APIError(status: status, message: L.text("事件流打开失败（HTTP \(status)）")) }
                    try await Self.items(in: bytes) { cont.yield($0) }
                    cont.finish()
                } catch { cont.finish(throwing: error) }
            }
            cont.onTermination = { _ in task.cancel() }
        }
    }

    /// Each message of the event stream `bytes`, as it comes. A line ends at "\n" alone: `lines` also
    /// ends one at U+2028, U+2029 and U+0085, which JSON leaves as they are in what people and agents
    /// write, and the message would be lost.
    static func items<Bytes: AsyncSequence>(in bytes: Bytes, to take: (StreamItem) -> Void) async throws where Bytes.Element == UInt8 {
        var name = ""
        var raw: [UInt8] = []
        for try await byte in bytes {
            guard byte == UInt8(ascii: "\n") else {
                raw.append(byte)
                continue
            }
            let line = String(decoding: raw, as: UTF8.self)
            raw.removeAll(keepingCapacity: true)
            if line.hasPrefix("event:") {
                name = line.dropFirst(6).trimmingCharacters(in: .whitespacesAndNewlines)
            } else if line.hasPrefix("data:") {
                if name == "lagged" { take(.lagged) } else if let v = try? JSON.parse(Data(line.dropFirst(5).utf8)) {
                    take(name.isEmpty ? .event(v) : .named(name, v))
                }
                name = ""
            }
        }
    }
}
