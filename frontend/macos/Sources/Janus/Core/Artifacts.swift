import Foundation
import Observation

/// One artifact as its window shows it: the version on screen, the newest there is, and the note
/// the person is writing on it.
@MainActor @Observable
final class ArtifactViewer {
    let store: AppStore
    let run: String
    let artifact: String
    let title: String
    var version: Int
    var newest: Int
    var draft = ""
    var sending = false
    /// Said under the box once a note went out.
    var sent = ""
    /// Why the last note did not go out, under the box.
    var unsent: Problem?
    /// Why the page could not be shown.
    var failed: Problem?
    /// The words the page shows once it loaded, for a test to read (`Snapshots`).
    var pageText = ""

    init(store: AppStore, run: String, card: ArtifactLine) {
        self.store = store
        self.run = run
        artifact = card.artifact
        title = card.title
        version = card.version
        newest = card.newest
    }

    /// A file of version `version`, its path already escaped part by part, with its content type
    /// (`GET /api/runs/{id}/artifacts/{artifact}/{version}/{path}`).
    func file(version: Int, path: String) async throws -> (Data, String) {
        try await store.api.file("/api/runs/\(API.q(run))/artifacts/\(API.q(artifact))/\(version)/\(path)")
    }

    /// Send the note to the session that published it (`POST /api/runs/{id}/artifacts/{artifact}/feedback`).
    func send() async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !sending else { return }
        sending = true
        defer { sending = false }
        sent = ""
        unsent = nil
        do {
            _ = try await store.api.post("/api/runs/\(API.q(run))/artifacts/\(API.q(artifact))/feedback", ["version": JSON(version), "text": JSON(text)])
            draft = ""
            sent = L.text("已把意见发给 Agent")
        } catch { unsent = Problem.of(error).within(L.text("意见没有发出去")) }
    }
}
