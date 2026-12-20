import Foundation

/// The files of a diff one reply lists (`GET /api/runs/{id}/diff`): `total` in the diff, `matched`
/// by the search, the first of them listed.
struct DiffList: Equatable {
    var files: [DiffFile]
    let total: Int
    let matched: Int

    init(_ j: JSON) {
        files = j["files"].array.map(DiffFile.init)
        total = j["total"].int ?? 0
        matched = j["matched"].int ?? 0
    }

    /// A diff with more files than one list holds is searched by path.
    func searchable(_ query: String) -> Bool { total > files.count || !query.isEmpty }

    func heading(searching: Bool) -> String {
        let n = searching ? matched : total
        let found = searching ? L.text("找到 \(n) 个文件") : L.text("\(n) 个文件")
        return files.count < n ? L.text("\(found)，列出前 \(files.count) 个") : found
    }
}

/// One file of a saved diff as the server parsed it (`backend/crates/janus-model/src/run/diff/mod.rs`): its hunks and lines,
/// each line numbered on both sides and by its id in the whole diff.
struct DiffFile: Identifiable, Equatable {
    struct Line: Identifiable, Equatable {
        enum Kind: String { case context, added, removed }
        let id: Int
        let kind: Kind
        let text: String
        let old: Int?
        let new: Int?
    }
    struct Hunk: Identifiable, Equatable {
        let id: Int
        let header: String
        let lines: [Line]
    }
    let id: Int
    let path: String
    /// Its hunks; nil when the list left them out (read with `?file=`).
    let hunks: [Hunk]?
    let added: Int
    let removed: Int
    /// All its lines, and those past the most the server shows of one file.
    let lines: Int
    let cut: Int
    /// A new file Git does not track yet; its diff is included when Git could read it.
    let untracked: Bool

    init(_ j: JSON) {
        id = j["id"].int ?? 0
        path = j["path"].str
        added = j["added"].int ?? 0
        removed = j["removed"].int ?? 0
        lines = j["lines"].int ?? 0
        cut = j["cut"].int ?? 0
        untracked = j["untracked"].bool ?? false
        hunks = j["hunks"].isNull ? nil : j["hunks"].array.map { h in
            Hunk(id: h["id"].int ?? 0, header: h["header"].str, lines: h["lines"].array.map {
                Line(id: $0["id"].int ?? 0, kind: Line.Kind(rawValue: $0["kind"].str) ?? .context, text: $0["text"].str, old: $0["old"].int, new: $0["new"].int)
            })
        }
    }
}
