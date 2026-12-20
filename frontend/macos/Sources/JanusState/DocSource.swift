import Foundation
import JanusWire

/// Where a document window reads its file. A run's documents and what they link to, and an
/// runtime's log, come from the service (`GET /api/runs/{id}/doc` or `/api/solos/{id}/doc`, `/doc/asset`,
/// `/api/runtimes/{id}/log`), as any client reads them; only a file the person picked on this Mac
/// is read from the disk.
package enum DocSource {
    /// One of the run's Markdown documents or outputs (`base`: the run's or Solo's API path).
    case run(API, base: String)
    /// A file a run's document links to (`doc`).
    case linked(API, base: String, doc: String)
    /// A runtime's install log (`path` is only its name for the window).
    case runtimeLog(API, id: String)
    /// A skill's SKILL.md in the resource library, read only (`id` is the item's).
    case skill(API, id: String)
    /// A file the person chose on this Mac.
    case local

    /// What reads `path` from this source.
    package func read(_ path: String) async throws -> String {
        switch self {
        case .run(let api, let base): return try await api.text("\(base)/doc?path=\(API.q(path))")
        case .linked(let api, let base, let doc): return try await api.text("\(base)/doc/asset?doc=\(API.q(doc))&path=\(API.q(path))")
        case .runtimeLog(let api, let id): return try await api.text("/api/runtimes/\(API.q(id))/log")
        case .skill(let api, let id): return try await Library.skillText(api, id: id)
        case .local: return try String(contentsOfFile: path, encoding: .utf8)
        }
    }

    /// Where a link in document `doc` read from here leads: the same run, through the document.
    package func linked(from doc: String) -> DocSource {
        switch self {
        case .run(let api, let base), .linked(let api, let base, _): return .linked(api, base: base, doc: doc)
        case .runtimeLog, .skill, .local: return .local
        }
    }

    /// The pictures a document read from here shows, by their path, read the same way.
    package func image(doc: String) -> (@Sendable (String) async -> Data?)? {
        switch self {
        case .run(let api, let base), .linked(let api, let base, _):
            return { path in try? await api.data("\(base)/doc/asset?doc=\(API.q(doc))&path=\(API.q(path))") }
        case .runtimeLog, .skill, .local: return nil
        }
    }
}

extension RecordModel {
    /// Where the record's documents and outputs are read.
    package var docs: DocSource { .run(api, base: base) }

    /// Where picture `path`, stored with the record, is read (`GET …/image`).
    package func imageURL(_ path: String) -> String { "\(base)/image?path=\(API.q(path))" }

    /// The log as JSON lines, one event a line, as 「导出审计日志」 saves it (`GET …/export`).
    package func exported() async throws -> String { try await api.text("\(base)/export") }
}

extension AppStore {
    /// A runtime's install log.
    package func runtimeLog(_ id: String) -> DocSource { .runtimeLog(api, id: id) }

    /// A library skill's SKILL.md.
    package func skillDoc(_ id: String) -> DocSource { .skill(api, id: id) }

    /// A picture the service serves at `url`; nil when it could not be read.
    package func picture(_ url: String) async -> Data? { try? await api.data(url) }

    /// Where the service listens, as the sidebar's tooltip names it.
    package var serviceURL: URL { api.base }
}
