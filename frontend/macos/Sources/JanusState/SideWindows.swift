import CoreGraphics
import Foundation
import JanusBase
import JanusDesign
import JanusWire
import Observation

/// The app's windows besides the main one: one per document (`DocumentWindow`) and one per diff
/// under review (`DiffWindow`), each brought forward when opened again. Held by the app's services,
/// so every store opens into the same windows, the demonstration's too.
// @project-doc docs/operations/20261217-macos_tests.md#seams
@MainActor
package final class SideWindows {
    package let documents = AppWindows(size: CGSize(width: 880, height: 720), least: CGSize(width: 480, height: 360), autosave: "JanusDocument")
    package let diffs = AppWindows(size: CGSize(width: 1040, height: 760), least: CGSize(width: 720, height: 480), autosave: "JanusDiffReview")
    /// What each review window shows, one per diff; the newest window's last.
    package private(set) var reviews: [DiffReview] = []

    package init() {}

    /// `review` becomes what its diff's window shows.
    package func reviewing(_ review: DiffReview) {
        reviews.removeAll { $0.output.path == review.output.path }
        reviews.append(review)
    }
}

/// The review of one diff, in the panel and in its own window alike: the files the server listed (all of a small diff, the
/// first of a big one, or those the search found), the hunks read one file at a time since, and what
/// the person has written on it, kept while the record is open.
@Observable @MainActor
package final class DiffReview {
    package let run: RecordModel
    package let output: Output
    package var list: Loadable<DiffList> = .loading
    package var query = ""
    /// The person's comments, by the id of the line each is on.
    package var comments: [Int: String] = [:]
    /// What is typed on a line and not added as its comment yet: going to another line keeps it.
    package private(set) var typed: [Int: String] = [:]
    /// The line being commented on.
    package private(set) var editing: Int?
    /// What they say about the whole of it.
    package var summary = ""

    package init(run: RecordModel, output: Output) {
        self.run = run
        self.output = output
    }

    /// A comment here is not sent, or not finished.
    package var unsent: Bool { !comments.isEmpty || !typed.isEmpty }

    package func edit(_ line: Int) { editing = line }

    /// What the box on `line` holds: what is typed there, else its comment.
    package func draft(_ line: Int) -> String { typed[line] ?? comments[line] ?? "" }

    package func type(_ text: String, on line: Int) { typed[line] = text == comments[line] ?? "" ? nil : text }

    /// What is typed on `line` becomes its comment; nothing typed, it has none.
    package func addComment(_ line: Int) {
        let text = draft(line).trimmingCharacters(in: .whitespacesAndNewlines)
        comments[line] = text.isEmpty ? nil : text
        stopEditing(line)
    }

    package func removeComment(_ line: Int) {
        comments[line] = nil
        stopEditing(line)
    }

    /// Close the box on `line`, letting go of what was typed and not added.
    package func stopEditing(_ line: Int) {
        typed[line] = nil
        editing = nil
    }

    /// Go on with what the person wrote on `other`, an earlier read of the same diff.
    func takeComments(of other: DiffReview) {
        comments = other.comments
        typed = other.typed
        editing = other.editing
        summary = other.summary
    }

    /// The diff file by file, as the server reads it (`GET /api/runs/{id}/diff`): its first files,
    /// or those whose path holds the search.
    package func load() async {
        guard let read = await Loadable.read(L.text("读不了这个 diff"), { try await run.diff(output.path, query: query) }) else { return }
        list = read.value?.total == 0 ? .failed(Problem(title: L.text("这个 diff 是空的"), owner: .user)) : read
    }

    /// One file's hunks, when the list left them out.
    package func loadFile(_ id: Int) async {
        guard let files = list.value?.files, files.contains(where: { $0.id == id && $0.hunks == nil }) else { return }
        do {
            let f = try await run.diffFile(output.path, id: id)
            if case .loaded(var now) = list, let i = now.files.firstIndex(where: { $0.id == id }) {
                now.files[i] = f
                list = .loaded(now)
            }
        } catch {
            run.store.show(L.text("读不了这个文件的改动"))
        }
    }
}
