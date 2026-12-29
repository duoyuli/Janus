import Foundation
import JanusBase

/// The files of a diff one reply lists (`GET /api/runs/{id}/diff`): `total` in the diff, `matched`
/// by the search, the first of them listed.
package struct DiffList: Equatable {
    package var files: [DiffFile]
    package let total: Int
    package let matched: Int

    package init(_ j: JSON) {
        files = j["files"].array.map(DiffFile.init)
        total = j["total"].int ?? 0
        matched = j["matched"].int ?? 0
    }

    /// A diff with more files than one list holds is searched by path.
    package func searchable(_ query: String) -> Bool { total > files.count || !query.isEmpty }

    package func heading(searching: Bool) -> String {
        let n = searching ? matched : total
        let found = searching ? L.text("找到 \(n) 个文件") : L.text("\(n) 个文件")
        return files.count < n ? L.text("\(found)，列出前 \(files.count) 个") : found
    }

    /// Some of the files under a heading.
    package struct Group: Equatable {
        package let title: String
        package let files: [DiffFile]
    }

    /// The files of a chat's copy: what its agent changed, then what the person had not committed.
    /// Counted only when every file is listed.
    package func ofCopy(searching: Bool) -> [Group] {
        let whole = !searching && files.count == total
        let theirs = files.filter { !$0.carried }, brought = files.filter(\.carried)
        return [
            Group(title: whole ? L.text("它改的 \(theirs.count) 个") : L.text("它改的"), files: theirs),
            Group(title: whole ? L.text("你原来没提交、带进来的 \(brought.count) 个") : L.text("你原来没提交、带进来的"), files: brought),
        ].filter { !$0.files.isEmpty }
    }
}

/// One file of a saved diff as the server parsed it (`backend/crates/janus-model/src/run/diff/mod.rs`): its hunks and lines,
/// each line numbered on both sides and by its id in the whole diff.
package struct DiffFile: Identifiable, Equatable {
    package struct Line: Identifiable, Equatable {
        package enum Kind: String { case context, added, removed }
        package let id: Int
        package let kind: Kind
        package let text: String
        package let old: Int?
        package let new: Int?
    }
    package struct Hunk: Identifiable, Equatable {
        package let id: Int
        package let header: String
        package let lines: [Line]
    }
    package let id: Int
    /// What its row goes by in a list that has the lines too, which are numbered as the files are.
    package var row: String { "file \(id)" }
    package let path: String
    /// Its hunks; nil when the list left them out (read with `?file=`).
    package let hunks: [Hunk]?
    package let added: Int
    package let removed: Int
    /// All its lines, and those past the most the server shows of one file.
    package let lines: Int
    package let cut: Int
    /// A new file Git does not track yet; its diff is included when Git could read it.
    package let untracked: Bool
    /// The person had it uncommitted before the chat began, and the agent has not touched it.
    package let carried: Bool

    package init(_ j: JSON) {
        id = j["id"].int ?? 0
        path = j["path"].str
        added = j["added"].int ?? 0
        removed = j["removed"].int ?? 0
        lines = j["lines"].int ?? 0
        cut = j["cut"].int ?? 0
        untracked = j["untracked"].bool ?? false
        carried = j["carried"].bool ?? false
        hunks = j["hunks"].isNull ? nil : j["hunks"].array.map { h in
            Hunk(id: h["id"].int ?? 0, header: h["header"].str, lines: h["lines"].array.map {
                Line(id: $0["id"].int ?? 0, kind: Line.Kind(rawValue: $0["kind"].str) ?? .context, text: $0["text"].str, old: $0["old"].int, new: $0["new"].int)
            })
        }
    }
}
