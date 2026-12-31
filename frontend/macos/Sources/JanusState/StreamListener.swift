import Foundation
import JanusBase

/// A notice of the server's global stream (`GET /api/stream`): what changed, with what the server
/// said of it. The root (`AppStore.followEvents`) hands every one to the stores that listen.
package enum StreamNotice: Equatable {
    /// A record made, deleted, given another status or title, or out of the server's memory:
    /// `run` its id, `loop` the Loop that dispatched it, if one did.
    case run(id: String, loop: String?)
    /// A Loop changed.
    case loop
    /// Project `project`'s memory changed.
    case memory(project: String)
    /// The library moved on by itself: a skill an agent saved, a server prepared, the sources checked.
    case library
    /// Agent `id` moved on: its check or its login.
    case agent(String)
    /// A digital employee, a project or a preset was saved or deleted elsewhere (another client, the `janus` command, the API).
    case employees, projects, presets
    case runtimes
    /// Another client put an inbox entry off, brought it back or ignored it.
    case inbox
    case steward
    case timeZone
    /// A new event of a record.
    case event(JSON)

    /// The notice named `name` with `content`; nil for one this app does not know.
    init?(_ name: String, _ content: JSON) {
        switch name {
        case "run": self = .run(id: content["run"].str, loop: content["loop"].string.flatMap { $0.isEmpty ? nil : $0 })
        case "loop": self = .loop
        case "memory": self = .memory(project: content["project"].str)
        case "library": self = .library
        case "agents": self = .agent(content["agent"].str)
        case "employees": self = .employees
        case "projects": self = .projects
        case "presets": self = .presets
        case "runtimes": self = .runtimes
        case "inbox": self = .inbox
        case "steward": self = .steward
        case "timeZone": self = .timeZone
        case "event": self = .event(content)
        default: return nil
        }
    }
}

/// A store that keeps what it shows up to date with the server's global stream. The composition
/// root registers each feature's store once with the root (`AppStore.listen`); a store says itself
/// which notices it reads again on, so the stream names no feature.
@MainActor
package protocol StreamListener: AnyObject {
    /// Read again what `notices` changed, of what this store has read: one read for all of them, which
    /// came together or while the last read was under way.
    func heard(_ notices: [StreamNotice]) async
    /// Read again everything this store keeps up to date: the stream was away or lagged (its
    /// notices are gone), or what the server writes changed language or time zone. What only shows
    /// once its page has, only once it has.
    func readAll() async
    /// The root read the record lists again (`AppStore.loadRuns`): after the stream said they
    /// changed, or after a record was made or deleted here.
    func listsRead() async
}

extension StreamListener {
    package func listsRead() async {}
}

/// A store registered, with the notices it has not heard yet. It hears the first at once and the rest in batches,
/// apart from the stream and the other stores: read one by one in the stream itself, a server busy
/// with its Agents held up everything behind them, and a report opened in the browser half a minute
/// after it was published.
@MainActor
final class Listening {
    let store: any StreamListener
    private var waiting: [StreamNotice] = []
    private var hearing: Task<Void, Never>?

    init(_ store: any StreamListener) { self.store = store }

    func take(_ notice: StreamNotice) {
        waiting.append(notice)
        guard hearing == nil else { return }
        hearing = Task {
            while !waiting.isEmpty, !Task.isCancelled {
                let notices = waiting
                waiting = []
                await store.heard(notices)
                // What comes right behind is read together.
                try? await Task.sleep(for: .milliseconds(300))
            }
            hearing = nil
        }
    }

    func close() { hearing?.cancel() }
}
