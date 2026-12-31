import Foundation
import JanusBase
import JanusWire

extension AppStore {
    /// The address of an artifact's newest version, which opens it without the local token in the
    /// browser on this Mac (`GET /api/runs/{id}/artifacts/{artifact}/link`, or a Solo's), and whether it is
    /// in front of the person there already, going on to each new version by itself.
    private func artifactLink(run: String, owner: Owner, artifact: String) async throws -> (url: URL, shown: Bool) {
        let r = try await api.get("\(owner.path(run))/artifacts/\(API.q(artifact))/link")
        guard let url = URL(string: api.base.absoluteString + r["path"].str) else { throw URLError(.badURL) }
        return (url, r["shown"].bool == true)
    }

    /// Opens an artifact in their browser at its newest version, in the frame where the person
    /// comments on it and goes to its other versions.
    package func openArtifact(run: String, owner: Owner, artifact: String) async {
        do {
            services.effects.open(try await artifactLink(run: run, owner: owner, artifact: artifact).url)
        } catch { fail(error, context: L.text("打不开这个页面")) }
    }

    /// Opens a version an agent just published, unless the person has the page in front of them: it shows there.
    func openPublished(run: String, owner: Owner, artifact: String) async {
        do {
            let link = try await artifactLink(run: run, owner: owner, artifact: artifact)
            if !link.shown { services.effects.open(link.url) }
        } catch { fail(error, context: L.text("打不开这个页面")) }
    }
}
