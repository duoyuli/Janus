import AppKit
import Foundation

extension AppStore {
    /// The address of a version's frame, which opens it without the local token in the browser on
    /// this Mac (`GET /api/runs/{id}/artifacts/{artifact}/{version}/link`, or a Solo's).
    func artifactLink(run: String, owner: Owner, artifact: String, version: Int) async throws -> URL {
        let r = try await api.get("\(owner.path(run))/artifacts/\(API.q(artifact))/\(version)/link")
        guard let url = URL(string: api.base.absoluteString + r["path"].str) else { throw URLError(.badURL) }
        return url
    }

    /// Opens a version's page, in the frame where the person comments on it, in their browser. An
    /// app a test drives keeps the address instead (`artifactsOpened`).
    // @project-doc docs/domains/20261209-artifacts.md#viewer
    func openArtifact(run: String, owner: Owner, artifact: String, version: Int) async {
        do {
            let url = try await artifactLink(run: run, owner: owner, artifact: artifact, version: version)
            if Snapshots.active { artifactsOpened.append(url) } else { NSWorkspace.shared.open(url) }
        } catch { fail(error, context: L.text("打不开这个页面")) }
    }
}
