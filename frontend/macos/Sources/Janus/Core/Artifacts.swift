import AppKit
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

    /// The address of version `version`'s page.
    func link(version: Int) async throws -> URL {
        try await store.artifactLink(run: run, artifact: artifact, version: version)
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

extension AppStore {
    /// The address of a version's page, which opens it without the local token: in the browser on
    /// this Mac or in the app's window (`GET /api/runs/{id}/artifacts/{artifact}/{version}/link`).
    func artifactLink(run: String, artifact: String, version: Int) async throws -> URL {
        let r = try await api.get("/api/runs/\(API.q(run))/artifacts/\(API.q(artifact))/\(version)/link")
        guard let url = URL(string: api.base.absoluteString + r["path"].str) else { throw URLError(.badURL) }
        return url
    }

    /// Opens a version's page in the person's browser. An app a test drives keeps the address
    /// instead (`artifactsOpened`).
    // @project-doc docs/domains/20261209-artifacts.md#viewer
    func openArtifact(run: String, artifact: String, version: Int) async {
        do {
            let url = try await artifactLink(run: run, artifact: artifact, version: version)
            if Snapshots.active { artifactsOpened.append(url) } else { NSWorkspace.shared.open(url) }
        } catch { fail(error, context: L.text("打不开这个页面")) }
    }
}
