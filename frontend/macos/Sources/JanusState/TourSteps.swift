import Foundation
import JanusBase
import JanusWire
import Observation

/// The three chapters of the demonstration, in the order the work goes: what the person said, the
/// team doing it, the person deciding.
package enum TourChapter: Int, CaseIterable {
    case steward = 1, team, inbox

    package var title: String {
        switch self {
        case .steward: L.text("管家记下你说的事")
        case .team: L.text("团队把它做完")
        case .inbox: L.text("你在收件箱里拍板")
        }
    }
}

/// What a step points at on the page; the view showing it marks itself (`tourSpot`).
package enum TourTarget: Hashable {
    case sidebar, followUp, followUpSend, subtasks, session, question, inboxEntry, accept
}

/// What the person does on the page to move a step on: the click the step asks for. A step without
/// one moves on with 「下一步」.
package enum TourAction: Equatable {
    /// 「派出」 in the follow-up's sheet.
    case sendFollowUp
    /// An answer to the run's question, or its acceptance: an action on the run.
    case actOnRun
    /// The run opened from the inbox.
    case openRun
}

package enum TourStepID: String, CaseIterable {
    case welcome, sidebar, followUp, send, plan, work, ask, inbox, open, accept, end
}

/// One step: the frame of the recording it shows, what it points at, what it says, and the click it
/// waits for.
package struct TourStep: Equatable {
    package let id: TourStepID
    package let chapter: TourChapter?
    package let frame: String
    package let target: TourTarget?
    package let action: TourAction?
    package let title: String
    package let text: String

    /// The steps, in order: a welcome, three chapters of three steps, each with one click of the
    /// person's own, and the end.
    package static func all(team: String) -> [TourStep] {
        [
            TourStep(id: .welcome, chapter: nil, frame: "start", target: nil, action: nil,
                     title: L.text("两分钟看懂 Janus"),
                     text: L.text("用一份演示数据走一遍：你随口答应的一件事，怎样变成一支 Agent 团队交回来、经过验收的结果。演示不连模型、不花 token，也不碰你的任何东西，随时可以退出。")),
            TourStep(id: .sidebar, chapter: .steward, frame: "start", target: .sidebar, action: nil,
                     title: L.text("Janus 有三块"),
                     text: L.text("管家是只为你工作的助理；团队是一支分工协作的 Agent 团队；对话是你和一个 Agent 一对一。最上面的收件箱汇总所有等你处理的事。")),
            TourStep(id: .followUp, chapter: .steward, frame: "start", target: .followUp, action: nil,
                     title: L.text("管家记得你答应过什么"),
                     text: L.text("你在 Claude Code 里答应过别人一件事。管家读到了，记成一条跟进，到期会提醒你，还看出这件事该交给哪个团队。")),
            TourStep(id: .send, chapter: .steward, frame: "start", target: .followUpSend, action: .sendFollowUp,
                     title: L.text("一键交给团队"),
                     text: L.text("管家已经把它写成了目标。点「派给 \(team)」，看一眼目标，再点「派出」。")),
            TourStep(id: .plan, chapter: .team, frame: "planned", target: .subtasks, action: nil,
                     title: L.text("负责人拆解目标"),
                     text: L.text("团队的负责人接下目标，拆成子任务，每个都写明验收标准，再派给合适的数字员工。")),
            TourStep(id: .work, chapter: .team, frame: "working", target: .session, action: nil,
                     title: L.text("数字员工各自动手"),
                     text: L.text("每名数字员工的计划、思考和每一处改动都看得见。写代码的不给自己打分：另一名数字员工独立验证。")),
            TourStep(id: .ask, chapter: .team, frame: "asking", target: .question, action: .actOnRun,
                     title: L.text("只有该你拍板的事才来找你"),
                     text: L.text("负责人能定的自己定，遇到只有你能回答的才问你。选一个选项，点「提交」。")),
            TourStep(id: .inbox, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: nil,
                     title: L.text("等你的事都在收件箱"),
                     text: L.text("所有团队要你审批的、回答的、交付了等你验收的，都汇总在这里。手机上也能看。")),
            TourStep(id: .open, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: .openRun,
                     title: L.text("任务交付了"),
                     text: L.text("刚才那个目标做完了，等你验收。点开它。")),
            TourStep(id: .accept, chapter: .inbox, frame: "delivered", target: .accept, action: .actOnRun,
                     title: L.text("每条验收标准都有证据"),
                     text: L.text("交付卡片里，每条验收标准都附上了证据：跑过的测试、改过的文件。看过了点「验收」，任务就完成了；不满意就让负责人改。")),
            TourStep(id: .end, chapter: nil, frame: "accepted", target: nil, action: nil,
                     title: L.text("这就是 Janus 的一圈"),
                     text: L.text("管家记下你说的事，团队把它做完并拿出证据，你在收件箱里拍板。想自己动手时，在「对话」里和一个 Agent 一对一。接下来配好你自己的 Agent，就能开始。")),
        ]
    }
}

/// What the demonstration's pages need to know: the ids its steps point at, and the views that
/// mark themselves as a step's target, for the overlay to find on screen.
/// Observed: the layers move their hole as soon as a target lays out, scrolls or comes in later
/// (a question shows once its frame is read).
@Observable @MainActor
package final class TourStage {
    @ObservationIgnored package let followUp: String
    @ObservationIgnored package let run: String
    /// Where each target is on screen, in the window (SwiftUI's global space), as its view tells it.
    private var spots: [TourTarget: (rect: CGRect, by: UUID)] = [:]

    package init(_ tape: TourTape) {
        followUp = tape.followUp
        run = tape.run
    }

    /// View `by` is at `rect`, or (nil) is gone or out of sight; one view's going does not take
    /// another's place.
    func place(_ target: TourTarget, _ rect: CGRect?, by view: UUID) {
        if let rect, !rect.isNull, rect.width >= 1, rect.height >= 1 {
            spots[target] = (rect, view)
        } else if spots[target]?.by == view {
            spots[target] = nil
        }
    }

    /// Where `target` is on screen, a little larger; nil while it is not.
    package func hole(_ target: TourTarget?) -> CGRect? {
        target.flatMap { spots[$0] }?.rect.insetBy(dx: -6, dy: -6)
    }
}
