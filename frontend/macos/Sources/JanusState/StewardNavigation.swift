import Foundation
import JanusBase
import JanusWire

/// What the panel beside the steward's conversation shows, in the order of its tabs: what the day
/// asks of the person, the follow-ups, what the steward writes for them, the wiki, where it reads and what it did. The
/// steward as a whole (its name, model, chat channels, what it may use, privacy) is set in Settings › 管家
/// (`StewardSettingsView`).
package enum StewardTab: String, CaseIterable, Identifiable {
    case today, followUps, briefs, wiki, sources, activity
    package var id: String { rawValue }

    package var title: String {
        switch self {
        case .today: L.text("今天")
        case .followUps: L.text("跟进")
        case .briefs: L.text("简报")
        case .wiki: "Wiki"
        case .sources: L.text("信息源")
        case .activity: L.text("记录")
        }
    }
}

/// A follow-up opened to pass on: which, the project it goes to (nil: a temporary chat), who does it
/// there, and the goal as the person edits it.
package struct FollowUpSend: Equatable {
    package let id: String
    package var project: String?
    /// Nil until chosen: whoever the project's work goes to.
    package var who: Who?
    package var goal: String

    package init(id: String, project: String?, who: Who?, goal: String) {
        self.id = id
        self.project = project
        self.who = who
        self.goal = goal
    }
}
