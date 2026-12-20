import Foundation
import JanusBase

/// The steward's pages, in the order of the toolbar's segments: the conversation (with what
/// waits for approval at its head and a way to the follow-ups), the briefs to look back at, the
/// follow-ups, its backstage (`StewardBackstage`), and how it works with the teams. Its name, model, WeChat
/// and privacy are Settings › 管家 (`StewardSettingsView`); the rest is set on the page it belongs to.
package enum StewardPage: String, CaseIterable, Identifiable {
    case conversation, briefs, followUps, backstage, teams
    package var id: String { rawValue }

    package var title: String {
        switch self {
        // 「对话」 is a run's chat too, but in English the steward's is a Served.Session.
        case .conversation: L.text(key: "对话（管家）", "对话")
        case .briefs: L.text("简报")
        case .followUps: L.text("跟进")
        case .backstage: L.text("上下文")
        case .teams: L.text("转交")
        }
    }
}

/// The parts of the backstage page, in the order things flow: what it reads, the wiki it writes
/// from that (shown as Wiki), and what it did.
package enum StewardBackstage: String, CaseIterable, Identifiable {
    case sources, activity, wiki
    package var id: String { rawValue }

    package var title: String {
        switch self {
        case .sources: L.text("信息源")
        case .wiki: "Wiki"
        case .activity: L.text("操作记录")
        }
    }

    package var symbol: String {
        switch self {
        case .sources: "tray.and.arrow.down"
        case .wiki: "book.closed"
        case .activity: "checklist"
        }
    }
}

extension AppStore {
    /// Show a part of the backstage page.
    package func showStewardBackstage(_ part: StewardBackstage) {
        stewardBackstage = part
        stewardPage = .backstage
    }
}

/// Where a follow-up goes: a team (its id and name), or a chat in a folder (empty for a new empty
/// one) with an Agent itself or a digital employee.
package enum FollowUpTo: Equatable {
    case team(id: String, name: String)
    case chat(project: String, with: ChatWith)
}

/// A follow-up opened to pass on: which, where it goes, and the goal as the person edits it.
package struct FollowUpSend: Equatable {
    package let id: String
    package var to: FollowUpTo
    package var goal: String

    package init(id: String, to: FollowUpTo, goal: String) {
        self.id = id
        self.to = to
        self.goal = goal
    }
}
