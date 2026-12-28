import Foundation

/// Where things are in Janus home, as the app needs them. The names are the service's `Layout`
/// (backend/crates/janus-base/src/layout/mod.rs); nothing else in the app joins names onto the home.
package struct JanusHome: Equatable, Sendable {
    let url: URL

    /// `JANUS_HOME`, else `~/.janus`.
    package static func current(_ env: [String: String] = ProcessInfo.processInfo.environment) -> JanusHome {
        let url = env["JANUS_HOME"].flatMap { $0.isEmpty ? nil : URL(fileURLWithPath: $0) }
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".janus")
        return JanusHome(url: url)
    }

    package var path: String { url.path }
    private func at(_ rel: String) -> URL { url.appendingPathComponent(rel) }

    package var config: URL { at("config.toml") }
    /// The single-instance lock; it holds the running service's pid.
    package var pidFile: URL { at("janus.pid") }
    /// The service `just install` puts here.
    package var server: URL { at("bin/janus") }

    package var logs: URL { at("logs") }
    /// The service's own log.
    package var janusLog: URL { at("logs/janus.log") }
    /// Output of a service the app (or launchd) started.
    package var serviceLog: URL { at("logs/janus.out.log") }
    /// What replacing the app during an update did.
    package var updateLog: URL { at("logs/update.log") }

    /// In-app updates: `<version>/`, downloaded and not installed yet, and `previous/`.
    package var updates: URL { at("cache/updates") }
    /// Which service the app started: its pid and when it began (`Backend`).
    package var ownService: URL { at("data/app/service") }
    /// The app's own record of the macOS permission guidance.
    package var permissions: URL { at("data/app/permissions.json") }
    /// The local token the service makes when it starts (`Layout::local_token`): sent with every
    /// request, it is what lets the app in as this Mac's own program.
    var localToken: URL { at("data/secrets/local-token") }

    /// `req` with the local token, read when it is sent: the service makes it on its first start,
    /// which can come after the app launched. Without one yet the request goes as it is.
    package func authorized(_ req: URLRequest) -> URLRequest {
        guard let token = try? String(contentsOf: localToken, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
              !token.isEmpty else { return req }
        var req = req
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return req
    }
}
