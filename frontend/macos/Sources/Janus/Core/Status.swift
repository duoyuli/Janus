import Foundation

/// A run's lifecycle state, as the server records it (`backend/crates/janus-model/src/record/status.rs`, `RecordStatus`). What
/// a state allows and whether the run is at work are the server's (`actions`, `active`).
enum RunStatus: String {
    /// Waiting in the dispatch queue for a free slot; nothing of it has started.
    case queued
    case starting, running
    case delivered, accepted, cancelled, failed, interrupted
    /// Nothing read yet (before `run.created`), or a value this app does not know.
    case unknown

    init(_ raw: String) { self = RunStatus(rawValue: raw) ?? .unknown }
}

/// A subtask as the app shows it: the scheduler's states (`backend/crates/janus-model/src/run/status.rs`, `SubtaskStatus`)
/// and the steps the app reads from events on the way (ready, assigned, verifying, waiting on
/// the person).
enum SubtaskStatus: String {
    case pending, ready, assigned, running, verifying
    case verificationFailed = "verification_failed"
    case waitingForInput = "waiting_for_input"
    case waitingForApproval = "waiting_for_approval"
    case blocked, succeeded, failed, cancelled
    case skippedByDecision = "skipped_by_decision"

    /// A status the server sent (a delivery's acceptance record); an unknown one reads as pending.
    init(_ raw: String) { self = SubtaskStatus(rawValue: raw) ?? .pending }
}

/// One attempt as the app follows it: running until it fails or its subtask succeeds.
enum AttemptStatus: String {
    case running, succeeded, failed
}

/// What a record is (`backend/crates/janus-model/src/record/mod.rs`, `RecordKind`): a goal run the lead pursues with
/// its collaborators (`runs`), or a Solo (`solos.kind`): a chat with one digital employee, a team
/// Loop's session, or a team memory consolidation. A value this app does not know reads as a goal.
enum RecordKind: String, CaseIterable {
    case goal, chat, loop, consolidation

    init(_ raw: String) { self = RecordKind(rawValue: raw) ?? .goal }
}

/// Whose a record is (`backend/crates/janus-model/src/record/mod.rs`, `LogOwner`, `events.owner`): a goal run's or
/// a Solo's. It says where the record is read and acted on: `/api/runs/{id}` or `/api/solos/{id}`.
/// A value this app does not know reads as a run.
enum Owner: String, CaseIterable {
    case run, solo

    init(_ raw: String) { self = Owner(rawValue: raw) ?? .run }

    /// Where record `id` is read and acted on.
    func path(_ id: String) -> String { "/api/\(self == .solo ? "solos" : "runs")/\(API.q(id))" }
}

/// Who asked for a goal run (`backend/crates/janus-model/src/run/status.rs`, `RunOrigin`, `runs.origin`): the person,
/// a Loop that dispatched it, or the steward passing on what the person asked of it.
enum RunOrigin: String, CaseIterable {
    case user, loop, steward

    init(_ raw: String) { self = RunOrigin(rawValue: raw) ?? .user }
}

/// What an agent's session is doing (`backend/crates/janus-model/src/session/status.rs`, `MemberStatus`): what its
/// `member.status` events say, and what the app reads from its tool calls on the way. A value this
/// app does not know reads as idle.
enum MemberStatus: String, CaseIterable {
    case idle, thinking, coordinating
    case readingFiles = "reading_files"
    case editing
    case runningTool = "running_tool"
    case runningTest = "running_test"
    case waitingForInput = "waiting_for_input"
    case waitingForMember = "waiting_for_member"
    case waitingForApproval = "waiting_for_approval"
    case waitingForSeat = "waiting_for_seat"
    case error

    init(_ raw: String) { self = MemberStatus(rawValue: raw) ?? .idle }
}

/// How a sent message went into a session (`message.routed` / `user.message`, `data.delivery`;
/// `backend/crates/janus-model/src/session/delivery.rs`, `Delivery`), and `pending` before the server said.
enum MessageDelivery: String, CaseIterable {
    case pending, steer, queued, interrupt, prompt, next

    init?(_ raw: String) { self.init(rawValue: raw) }
}

/// What a steward source collects from (`backend/crates/janus-steward/src/lib.rs`, `SourceKind`).
enum SourceKind: String, CaseIterable {
    case folder, sessions, notifications, connector

    /// Source `s`'s kind; nil for one from a newer service, which the page shows without its settings.
    static func of(_ s: JSON) -> SourceKind? { SourceKind(rawValue: s["kind"].str) }
}

/// Which account or app a steward connector reaches (`backend/crates/janus-steward/src/connectors/mod.rs`,
/// `Preset`): a service, an Apple app on this Mac, or an MCP server of the person's own.
enum ConnectorPreset: String, CaseIterable {
    case github, gmail, notion, calendar, reminders, notes, custom
}

/// Where an Agent's configuration check is (`agents/mod.rs`, `CheckStatus`). `outdated` passed a
/// check an older Janus read: it works as passed and is checked again in the background.
enum CheckStatus: String, CaseIterable {
    case unchecked, checking, ok, outdated, error

    /// Agent `c`'s check; nil for a state this app does not know, which offers no action.
    static func of(_ c: JSON) -> CheckStatus? { CheckStatus(rawValue: c["status"].str) }
}

/// Where an Agent stands for the person (`agents/mod.rs`, `AgentPhase`): signing in, then the check.
enum AgentPhase: String, CaseIterable {
    case loggingIn = "logging_in", loggedOut = "logged_out", unchecked, checking, ok, error

    /// Agent `c`'s phase; nil for one this app does not know.
    static func of(_ c: JSON) -> AgentPhase? { AgentPhase(rawValue: c["phase"].str) }
}

/// How an Agent signs in to its model: the catalog's sign-in methods (`agents/mod.rs`, `AuthMethod`).
enum AuthMethod: String, CaseIterable {
    case `import`, chatgpt, oauth, apikey
}

/// What a sign-in method's field takes (`agents/catalog.rs`, `FieldType`).
enum FieldType: String, CaseIterable {
    case text, secret, select

    /// Field `f`'s type; a type this app does not know is a plain text field.
    static func of(_ f: JSON) -> FieldType { FieldType(rawValue: f["type"].str) ?? .text }
}

/// What a session control an Agent declares takes (`type` of its ACP config option, which
/// `agents/session_options.rs` keeps only for these two): an on/off switch or a choice.
enum ControlType: String, CaseIterable {
    case boolean, select

    /// Control `x`'s type; one this app does not know is a choice.
    static func of(_ x: JSON) -> ControlType { ControlType(rawValue: x["type"].str) ?? .select }
}

/// Where one step of an Agent's check is (`checks[].state`, from `check_steps` in
/// `backend/crates/janus-setup/src/view/mod.rs`).
enum CheckStepState: String, CaseIterable {
    case ok, failed, running, pending
}

/// Which network a phone pairing link is on (`Network` in `backend/crates/janus-devices/src/lib.rs`).
enum PhoneNetwork: String, CaseIterable {
    case tailscale, lan, local

    /// Of link `l`; nil for one this app does not know.
    static func of(_ l: JSON) -> PhoneNetwork? { PhoneNetwork(rawValue: l["network"].str) }
}

/// Where an account login is (`agents/agent.rs`, `LoginState`).
enum LoginState: String, CaseIterable {
    case running, done, failed, timeout

    /// Agent `c`'s login; nil when none was started (or a state this app does not know).
    static func of(_ c: JSON) -> LoginState? { LoginState(rawValue: c["login"]["state"].str) }
}

/// A runtime's job (`backend/crates/janus-agents/src/runtimes/mod.rs`): where it is and who started it.
enum RuntimeJob {
    enum State: String, CaseIterable {
        case running, ok, error

        /// Of `job`; nil for a state this app does not know, which is not running.
        static func of(_ job: JSON) -> State? { State(rawValue: job["state"].str) }
    }

    enum Action: String, CaseIterable {
        case install, auto

        static func of(_ job: JSON) -> Action? { Action(rawValue: job["action"].str) }
    }
}

/// The WeChat connection as the steward view gives it (`steward/wechat.rs`, `wechat_view`).
enum WechatState: String, CaseIterable {
    case off, binding, connected, lapsed

    /// Of the view's `wechat`; a state this app does not know reads as not connected.
    static func of(_ w: JSON) -> WechatState { WechatState(rawValue: w["state"].str) ?? .off }

    /// Connected once, whether or not the connection still holds.
    var linked: Bool { self == .connected || self == .lapsed }
}

/// Where binding WeChat is (`binding.step` of the view; `Step` in `backend/crates/janus-steward/src/wechat/mod.rs`).
enum WechatStep: String, CaseIterable {
    case starting, scan, scanned, code
}

/// How the person answers an agent's form (`InputAction` in `backend/crates/janus-session/src/ask.rs`):
/// `accept` sends what the form holds.
enum InputAction: String, CaseIterable {
    case accept, decline, cancel
}

/// How far a step of an agent's plan is, as the agent says (ACP's plan entries).
enum PlanStepStatus: String {
    case pending, inProgress = "in_progress", completed
}
