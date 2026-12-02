import Foundation

/// A run's lifecycle state, as the server records it (`backend/src/status.rs`, `RunStatus`). The
/// groups the app acts on (still running, finished, can be continued, reopens as a conversation)
/// are stated here once instead of as string sets in each view.
enum RunStatus: String {
    /// Waiting in the dispatch queue for a free slot; nothing of it has started.
    case queued
    case planning, running
    case delivered, accepted, cancelled, failed, interrupted
    /// Nothing read yet (before `run.created`), or a value this app does not know.
    case unknown

    init(_ raw: String) { self = RunStatus(rawValue: raw) ?? .unknown }

    /// Nothing more happens unless the person acts.
    var isFinished: Bool { [.delivered, .accepted, .cancelled, .failed, .interrupted].contains(self) }
    /// The goal is done; the lead's session reopens as a conversation.
    var isDone: Bool { self == .delivered || self == .accepted }
}

/// A task as the app shows it: the scheduler's states (`backend/src/status.rs`, `TaskStatus`)
/// and the steps the app reads from events on the way (ready, assigned, verifying, waiting on
/// the person).
enum TaskStatus: String {
    case pending, ready, assigned, running, verifying
    case verificationFailed = "verification_failed"
    case waitingInput = "waiting_input"
    case waitingApproval = "waiting_approval"
    case blocked, succeeded, failed, cancelled
    case skippedByDecision = "skipped_by_decision"

    /// A status the server sent (a delivery's acceptance record); an unknown one reads as pending.
    init(_ raw: String) { self = TaskStatus(rawValue: raw) ?? .pending }
}

/// One attempt as the app follows it: running until it fails or its task succeeds.
enum AttemptStatus: String {
    case running, succeeded, failed
}

/// What a run is (`backend/src/status.rs`, `RunKind`, `runs.kind`): a goal the lead pursues
/// with its team, a chat with one digital employee, a workspace Loop's session, or a team memory
/// consolidation. A value this app does not know reads as a goal.
enum RunKind: String, CaseIterable {
    case goal, chat, loop, dream

    init(_ raw: String) { self = RunKind(rawValue: raw) ?? .goal }
}

/// Who asked for a goal run (`backend/src/status.rs`, `RunOrigin`, `runs.origin`): the person,
/// or a Loop that dispatched it.
enum RunOrigin: String, CaseIterable {
    case user, loop

    init(_ raw: String) { self = RunOrigin(rawValue: raw) ?? .user }
}

/// What an agent's session is doing (`backend/src/status.rs`, `AgentPhase`): what its
/// `agent.status` events say, and what the app reads from its tool calls on the way. A value this
/// app does not know reads as idle.
enum AgentPhase: String, CaseIterable {
    case idle, thinking, coordinating
    case readingFiles = "reading_files"
    case editing
    case runningTool = "running_tool"
    case runningTest = "running_test"
    case waitingForInput = "waiting_for_input"
    case waitingForAgent = "waiting_for_agent"
    case waitingApproval = "waiting_approval"
    case waitingForSeat = "waiting_for_seat"
    case error

    init(_ raw: String) { self = AgentPhase(rawValue: raw) ?? .idle }
}

/// How a sent message went into a session (`message.routed` / `user.message`, `data.delivery`;
/// `backend/src/orchestrator/messages.rs`, `Delivery`), and `pending` before the server said.
enum MessageDelivery: String, CaseIterable {
    case pending, steer, queued, interrupt, prompt, next

    init?(_ raw: String) { self.init(rawValue: raw) }


    /// The tone of the tray's badge for a message still on its way (the server words the badge).
    var trayTone: Tone {
        switch self {
        case .pending, .interrupt: return .blue
        case .queued: return .amber
        case .next, .steer, .prompt: return .gray
        }
    }
}
