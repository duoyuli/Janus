import Foundation
import JanusBase
import JanusWire

extension AppStore {
    /// The address of an artifact's newest version, which opens it without the local token in the
    /// browser on this Mac (`GET /api/runs/{id}/artifacts/{artifact}/link`, or a Solo's).
    func artifactLink(run: String, owner: Owner, artifact: String) async throws -> URL {
        let r = try await api.get("\(owner.path(run))/artifacts/\(API.q(artifact))/link")
        guard let url = URL(string: api.base.absoluteString + r["path"].str) else { throw URLError(.badURL) }
        return url
    }

    /// Opens an artifact in their browser at its newest version, in the frame where the person
    /// comments on it and goes to its other versions.
    // @project-doc docs/domains/20261209-artifacts.md#viewer
    package func openArtifact(run: String, owner: Owner, artifact: String) async {
        do {
            let url = try await artifactLink(run: run, owner: owner, artifact: artifact)
            services.effects.open(url)
        } catch { fail(error, context: L.text("打不开这个页面")) }
    }
}
