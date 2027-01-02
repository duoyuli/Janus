import Foundation
import JanusBase

/// A person's action on a run (`POST /api/runs/{id}/actions`), one case per action the server
/// takes (`backend/crates/janus-session/src/action/mod.rs`, `RecordAction`). The request body is built here
/// only, so every button that steers a session sends the same fields; answers to a request waiting
/// on the person go as the bodies the server laid out (`served`).
package enum RunAction: Equatable {
    case message(SessionTarget, text: String, images: [JSON])
    /// Take back the person's newest message to a session (`Served.Session.retract`), to edit and send again.
    case retract(SessionTarget, id: String)
    /// Take a message that waits out of the queue (`Served.Session.Pending`), or send it now.
    case unsend(SessionTarget, id: String), sendNow(SessionTarget, id: String)
    /// A new goal for the lead, which it takes up from its next turn.
    case goal(String)
    /// Switch one of an open session's controls.
    case control(SessionTarget, id: String, value: String, via: String)
    case interrupt(SessionTarget), takeOver(SessionTarget), handBack(SessionTarget), finish(SessionTarget)
    /// Stop one of the commands the session's agent runs in the background.
    case stopBackground(SessionTarget, id: String)
    case pause, resume, start, cancel, resumeRun
    /// The person opened a chat: its session opens if it is closed.
    case open
    /// The title the person gives a goal run or a chat; its goal stays as it was.
    case rename(String)
    /// Who works on it from now on: others brought into a chat, which becomes a task with its id
    /// kept, or a task's team changed.
    case crew(Crew)
    /// Puts a temporary chat in a project, by its id.
    case project(String)
    /// How those an Agent out of quota stopped go on: on another one (`to`, `always` from now on),
    /// or on the same once the person dealt with it.
    case quota(key: String, to: String?, always: Bool)
    /// A request body the server prepared (a quick answer, `QuickAction.body`, or a card's reply
    /// with the person's values in it, `ServedCard.Reply`), sent as it is.
    case served(JSON)

    /// Its `type`, as the server spells it.
    var name: String {
        switch self {
        case .message: return "message"
        case .retract: return "retract"
        case .unsend: return "unsend"
        case .sendNow: return "sendNow"
        case .goal: return "goal"
        case .control: return "control"
        case .interrupt: return "interrupt"
        case .stopBackground: return "stopBackground"
        case .takeOver: return "takeOver"
        case .handBack: return "handBack"
        case .finish: return "finish"
        case .pause: return "pause"
        case .resume: return "resume"
        case .start: return "start"
        case .cancel: return "cancel"
        case .resumeRun: return "resumeRun"
        case .open: return "open"
        case .rename: return "rename"
        case .crew: return "crew"
        case .project: return "project"
        case .quota: return "quota"
        case .served(let b): return b["type"].str
        }
    }

    /// Whether it brings a run that is not live back to work: continuing it, or talking to it.
    package var reopens: Bool {
        switch self {
        case .resumeRun, .message, .goal, .open: return true
        default: return false
        }
    }

    package var body: JSON {
        var b: JSON
        switch self {
        case let .message(to, text, images):
            b = to.body
            b["text"] = JSON(text)
            if !images.isEmpty { b["images"] = .array(images) }
        case let .retract(to, id), let .unsend(to, id), let .sendNow(to, id), let .stopBackground(to, id):
            b = to.body
            b["id"] = JSON(id)
        case .goal(let text):
            b = ["text": JSON(text)]
        case .rename(let title):
            b = ["title": JSON(title)]
        case .crew(let crew):
            b = ["team": crew.json]
        case .project(let id):
            b = ["project": JSON(id)]
        case let .quota(key, to, always):
            b = ["key": JSON(key)]
            if let to { b["to"] = JSON(to); if always { b["always"] = true } }
        case let .control(to, id, value, via):
            b = to.body
            b["id"] = JSON(id); b["value"] = JSON(value); b["via"] = JSON(via)
        case .interrupt(let to), .takeOver(let to), .handBack(let to), .finish(let to):
            b = to.body
        case .pause, .resume, .start, .cancel, .resumeRun, .open:
            b = [:]
        case .served(let body):
            return body
        }
        b["type"] = JSON(name)
        return b
    }
}
