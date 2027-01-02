import AppKit
import JanusBase
import UserNotifications

/// Something the server says is worth a system notification, worded by it (`alerts` of
/// `GET /api/inbox`): a request, a decision, a delivered run, a chat's reply waiting for an answer.
package struct InboxAlert: Equatable {
    /// Stable while it stands; it leaves `alerts` once handled on any client.
    let key: String
    let run: String
    /// Whose it is: where a click opens it.
    let owner: Owner
    let title: String
    let body: String

    package init(_ j: JSON) {
        key = j["key"].str
        run = j["run"].str
        owner = Owner(j["owner"].str)
        title = j["title"].str
        body = j["body"].str
    }
}

/// System notifications for what newly waits on the person, unless Janus is in front showing
/// that very run. Clicking one opens the run. What was already waiting when the app started is
/// not announced again; a notification is taken back once its alert is handled on any client or
/// its run is shown in front.
@MainActor
package final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    /// Opens record `run`, whose it is, in the main window; set by `AppModel.init`. The window itself gives
    /// the model the way to open it (`AppModel.openWindow`).
    package var onOpen: ((_ run: String, _ owner: Owner) -> Void)?
    /// The run the main window shows; set by `AppModel.init`.
    package var shown: (() -> String?)?
    /// Janus came to the front, with a page that may show what was waiting to be seen.
    package var onFront: (() -> Void)?
    /// Keys seen so far; nil until the first look, which only takes note.
    private var seen: Set<String>?
    /// What was posted and still stands: key → run.
    private var posted: [String: String] = [:]

    /// Whether it posts at all: a test's app would post (and ask leave to) on every new alert.
    private let posts: Bool

    package init(posts: Bool) {
        self.posts = posts
        super.init()
        NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.withdraw(run: self?.inFront)
                self?.onFront?()
            }
        }
    }

    /// Only a bundled app may post (a binary run from the build directory has no bundle id).
    private var center: UNUserNotificationCenter? {
        Bundle.main.bundleIdentifier == nil ? nil : UNUserNotificationCenter.current()
    }

    /// Whether Janus is in front. An app a test drives never comes to the front: what its window shows is
    /// in front.
    package var front: Bool { NSApplication.shared.isActive || !posts }

    /// The run shown in front, if Janus is.
    package var inFront: String? { front ? shown?() : nil }

    /// The alerts as they stand now: post the new ones, take back the ones gone.
    package func update(_ alerts: [InboxAlert]) {
        let (post, gone) = Self.plan(alerts, seen: seen, shown: inFront)
        seen = Set(alerts.map(\.key))
        take(back: gone)
        guard !post.isEmpty, posts, let center else { return }
        center.delegate = self
        for a in post { posted[a.key] = a.run }
        let requests = post.map { a in
            let c = UNMutableNotificationContent()
            c.title = a.title
            c.body = a.body
            c.sound = .default
            c.userInfo = ["run": a.run, "owner": a.owner.rawValue]
            return UNNotificationRequest(identifier: a.key, content: c, trigger: nil)
        }
        Task {
            guard (try? await center.requestAuthorization(options: [.alert, .sound])) == true else { return }
            for r in requests { try? await center.add(r) }
        }
    }

    /// Take back what was posted for run `id`: it is open in front now.
    package func withdraw(run id: String?) {
        guard let id else { return }
        take(back: Set(posted.filter { $0.value == id }.keys))
    }

    private func take(back keys: Set<String>) {
        let keys = keys.filter { posted.removeValue(forKey: $0) != nil }
        guard !keys.isEmpty, let center else { return }
        center.removeDeliveredNotifications(withIdentifiers: Array(keys))
    }

    /// Alerts not among `seen` and not about the run shown in front (none on the first look), and
    /// the keys seen before that are gone now.
    nonisolated static func plan(_ alerts: [InboxAlert], seen: Set<String>?, shown: String?) -> (post: [InboxAlert], gone: Set<String>) {
        guard let seen else { return ([], []) }
        let post = alerts.filter { !seen.contains($0.key) && $0.run != shown }
        return (post, seen.subtracting(alerts.map(\.key)))
    }

    /// Posted while Janus is in front (another run is shown): still show it.
    package nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }

    package nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        guard let run = info["run"] as? String else { return }
        let owner = Owner(info["owner"] as? String ?? "")
        await MainActor.run { onOpen?(run, owner) }
    }
}
