import Foundation

/// The demonstration's recording (docs/architecture/20261217-macos_onboarding.md#tour): what the
/// server answered the app at each moment of one staged run, from the steward's follow-up to the
/// accepted delivery. `just tour` records it on the screenshots' demonstration data, a scripted
/// agent doing the work; the app plays it back on its own pages, with no server and no model.
// @project-doc docs/architecture/20261217-macos_onboarding.md#tour
struct TourTape {
    /// The format this app reads; a recording of another is not played.
    static let version = 1

    /// One moment of the run: every path the app read then, by the answer's index in `answers`,
    /// and when it was (epoch milliseconds).
    struct Frame: Equatable {
        let name: String
        let at: Double
        let paths: [String: Int]
    }

    let frames: [Frame]
    let answers: [JSON]
    /// What the steps point at: the follow-up the steward passes on and the run it becomes.
    let followUp: String
    let run: String

    init?(_ j: JSON) {
        guard j["version"].int == Self.version else { return nil }
        frames = j["frames"].array.map { f in Frame(name: f["name"].str, at: f["at"].double ?? 0, paths: f["paths"].object.compactMapValues(\.int)) }
        answers = j["answers"].array
        followUp = j["followUp"].str
        run = j["run"].str
        guard !frames.isEmpty, !run.isEmpty, !followUp.isEmpty,
              frames.allSatisfy({ $0.at > 0 && $0.paths.values.allSatisfy(answers.indices.contains) }) else { return nil }
    }

    /// `answer` with every time in it moved by `ms`: a frame recorded long ago shows as if it were
    /// now, so the times the app works out itself (「3 分钟前」, how long a session has worked) read
    /// as they did then. Times are the numbers in the range of epoch milliseconds (2017 to 2100).
    static func shifted(_ answer: JSON, by ms: Double) -> JSON {
        switch answer {
        case .number(let n) where (1.5e12...4.1e12).contains(n): .number(n + ms)
        case .array(let a): .array(a.map { shifted($0, by: ms) })
        case .object(let o): .object(o.mapValues { shifted($0, by: ms) })
        default: answer
        }
    }

    func frame(_ name: String) -> Int? { frames.firstIndex { $0.name == name } }

    /// The name of the team the follow-up goes to, as its 「派给」 button says it.
    var team: String {
        answer("/api/steward", at: 0)?["followUps"]["open"].array.first { $0["id"].str == followUp }?["team"]["name"].str ?? ""
    }

    /// What path `path` answered at frame `at`: as last read at or before it, or else as first read
    /// after it; nil for a path the recording never read.
    func answer(_ path: String, at: Int) -> JSON? {
        let before = frames[...min(at, frames.count - 1)].reversed()
        let after = frames[min(at + 1, frames.count)...]
        for f in before where f.paths[path] != nil { return answers[f.paths[path]!] }
        for f in after where f.paths[path] != nil { return answers[f.paths[path]!] }
        return nil
    }

    /// The recording shipped with the app for `lang` (`zh`, `en`), when there is one this app reads.
    static func bundled(_ lang: String) -> TourTape? {
        guard let url = resources?.appendingPathComponent("tour-\(lang).json"),
              let data = try? Data(contentsOf: url), let j = try? JSON.parse(data) else { return nil }
        return TourTape(j)
    }

    /// `Tour/` beside the app's other resources: in Janus.app's Resources (package.sh copies it
    /// there), or in the package's resource bundle when run from source.
    /// An app bundle has no package resource bundle beside it, and `Bundle.module` would stop the
    /// app looking for one.
    private static var resources: URL? {
        if Bundle.main.bundleURL.pathExtension == "app" { return Bundle.main.url(forResource: "Tour", withExtension: nil) }
        return Bundle.module.url(forResource: "Tour", withExtension: nil)
    }
}

/// The recording played back as the server (`API(replay:)`): reads answer from the frame shown,
/// writes go nowhere and tell the tour what was done, and every stream hears `lagged` when the
/// frame moves on, so each page reads again what it shows.
final class TourReplay: @unchecked Sendable {
    let tape: TourTape
    private let lock = NSLock()
    private var at = 0
    /// How far the frame shown is moved to now (`TourTape.shifted`), set as it is shown.
    private var shift: Double
    private var listeners: [UUID: AsyncThrowingStream<API.StreamItem, Error>.Continuation] = [:]
    private var onWrite: (@MainActor @Sendable (String, String, JSON) -> Void)?

    init(_ tape: TourTape) {
        self.tape = tape
        shift = L.nowMs() - tape.frames[0].at
    }

    var frame: Int { lock.withLock { at } }

    /// What the server would have answered: `{}` for a path the recording never read, so a page
    /// off the tour's path shows itself empty rather than an error.
    func answer(_ path: String) -> JSON {
        // Typed and named apart from the properties: Swift 6.1 cannot infer the tuple otherwise.
        let (index, moved): (Int, Double) = lock.withLock { (self.at, self.shift) }
        return tape.answer(path, at: index).map { TourTape.shifted($0, by: moved) } ?? [:]
    }

    /// Who hears what the person did that would have changed something on the server.
    func onWrite(_ f: @escaping @MainActor @Sendable (String, String, JSON) -> Void) {
        lock.withLock { onWrite = f }
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {
        guard let f = lock.withLock({ onWrite }) else { return }
        Task { @MainActor in f(method, path, body) }
    }

    /// A stream that stays open until the tour ends: the global one starts `ready`, as the
    /// server's does when it opens.
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> {
        AsyncThrowingStream { cont in
            let id = UUID()
            if ready { cont.yield(.named("ready", [:])) }
            lock.withLock { listeners[id] = cont }
            cont.onTermination = { [weak self] _ in
                guard let self else { return }
                _ = self.lock.withLock { self.listeners.removeValue(forKey: id) }
            }
        }
    }

    /// Show frame `n`: every page following a stream reads again.
    func go(to n: Int) {
        let streams: [AsyncThrowingStream<API.StreamItem, Error>.Continuation] = lock.withLock {
            guard n != at else { return [] }
            at = n
            shift = L.nowMs() - tape.frames[n].at
            return Array(listeners.values)
        }
        for s in streams { s.yield(.lagged) }
    }

    /// The tour is over: every stream ends.
    func close() {
        let streams: [AsyncThrowingStream<API.StreamItem, Error>.Continuation] = lock.withLock {
            defer { listeners = [:] }
            return Array(listeners.values)
        }
        for s in streams { s.finish() }
    }
}

/// Records what the app reads, for `just tour` (frontend/macos/e2e/tour.py): between `mark` and
/// `seal`, every answer read lands in the frame named; what is read after the seal (the run moving
/// on before the next mark) is left out.
final class TourRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var frames: [(name: String, at: Double, paths: [String: JSON])] = []
    private var open = false

    /// Begin frame `name`: answers read from now on are its own.
    func mark(_ name: String) {
        lock.withLock {
            frames.append((name, L.nowMs(), [:]))
            open = true
        }
    }

    /// The frame named last is complete.
    func seal() { lock.withLock { open = false } }

    func note(_ path: String, _ answer: JSON) {
        lock.withLock {
            guard open, !frames.isEmpty else { return }
            frames[frames.count - 1].paths[path] = answer
        }
    }

    /// The recording as `TourTape` reads it, each distinct answer kept once.
    func tape(followUp: String, run: String) -> JSON {
        lock.withLock {
            var answers: [JSON] = []
            var index: [JSON: Int] = [:]
            let out: [JSON] = frames.map { f in
                var paths: [String: JSON] = [:]
                for (path, answer) in f.paths {
                    if let i = index[answer] { paths[path] = JSON(i); continue }
                    index[answer] = answers.count
                    paths[path] = JSON(answers.count)
                    answers.append(answer)
                }
                return ["name": JSON(f.name), "at": .number(f.at.rounded()), "paths": .object(paths)]
            }
            return ["version": JSON(TourTape.version), "followUp": JSON(followUp), "run": JSON(run),
                    "frames": .array(out), "answers": .array(answers)]
        }
    }
}
