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
    case sidebar, followUp, followUpSend, subtasks, session, question, inboxEntry, delivery
}

/// What the person does on the page to move a step on: the click the step asks for. A step without
/// one moves on with 「下一步」.
package enum TourAction: Equatable {
    /// 「派出」 in the follow-up's sheet.
    case sendFollowUp
    /// An answer to the run's question.
    case answerRun
    /// The run opened from the inbox.
    case openRun
}

package enum TourStepID: String, CaseIterable {
    case welcome, sidebar, followUp, send, plan, work, ask, inbox, open, delivery, end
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
    package static var all: [TourStep] {
        [
            TourStep(id: .welcome, chapter: nil, frame: "start", target: nil, action: nil,
                     title: L.text("两分钟看懂 Janus"),
                     text: L.text("用一份演示数据走一遍：你随口答应的一件事，怎样变成一支 Agent 团队做完、挑过错再交回来的结果。演示不连模型、不花 token，也不碰你的任何东西，随时可以退出。")),
            TourStep(id: .sidebar, chapter: .steward, frame: "start", target: .sidebar, action: nil,
                     title: L.text("在项目里做事，管家只为你工作"),
                     text: L.text("项目就是你电脑上的一个文件夹，在里面选一个人是对话，选几个人是团队。管家是只为你工作的助理。收件箱汇总所有等你处理的事。")),
            TourStep(id: .followUp, chapter: .steward, frame: "start", target: .followUp, action: nil,
                     title: L.text("管家记得你答应过什么"),
                     text: L.text("你在 Claude Code 里答应过别人一件事。管家读到了，记成一条跟进，到期会提醒你，还看出这件事该交给哪个项目。")),
            TourStep(id: .send, chapter: .steward, frame: "start", target: .followUpSend, action: .sendFollowUp,
                     title: L.text("你点头，团队开工"),
                     text: L.text("管家已经把它写成了目标。这件事要几个人分工，演示里替你选好了一支团队；你不选，就交给项目的接口人，由它安排。点「交给…」看一眼，再点「派出」。")),
            TourStep(id: .plan, chapter: .team, frame: "planned", target: .subtasks, action: nil,
                     title: L.text("负责人拆解目标"),
                     text: L.text("团队的负责人接下目标，拆成子任务，每个都写明验收标准，再派给合适的数字员工。")),
            TourStep(id: .work, chapter: .team, frame: "working", target: .session, action: nil,
                     title: L.text("数字员工各自动手"),
                     text: L.text("每名数字员工的计划、思考和每一处改动都看得见。写代码的不给自己打分：交付之前，另一名数字员工先来挑错。")),
            TourStep(id: .ask, chapter: .team, frame: "asking", target: .question, action: .answerRun,
                     title: L.text("只有该你拍板的事才来找你"),
                     text: L.text("负责人能定的自己定，遇到只有你能回答的才问你。点一个选项，就是你的回答。")),
            TourStep(id: .inbox, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: nil,
                     title: L.text("等你的事都在收件箱"),
                     text: L.text("要你审批的、回答的，和刚交付的，不管在哪个项目，都汇总在这里。")),
            TourStep(id: .open, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: .openRun,
                     title: L.text("任务交付了"),
                     text: L.text("刚才那个目标做完了。点开看看，看过它就从收件箱里消失。")),
            TourStep(id: .delivery, chapter: .inbox, frame: "delivered", target: .delivery, action: nil,
                     title: L.text("交付的是结论和改动"),
                     text: L.text("交付卡片先说结论，再列出改了什么，有没解决的问题也写在上面。没有问题的已经合并进你的分支；还有问题的先不合并，你在对话里说一声再合并。要改也直接说。")),
            TourStep(id: .end, chapter: nil, frame: "seen", target: nil, action: nil,
                     title: L.text("这就是 Janus 的一圈"),
                     text: L.text("管家记下你说的事，团队把它做完、挑过错再交给你，你在收件箱里拍板。小事只选一个 Agent，和它一对一聊着做。接下来配好你自己的 Agent，就能开始。")),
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
    /// Whom the person who recorded it picked for the follow-up: its sheet opens with them.
    @ObservationIgnored package let doer: Who?
    /// Where each target is on screen, in the window (SwiftUI's global space), as its view tells it.
    private var spots: [TourTarget: (rect: CGRect, by: UUID)] = [:]

    package init(_ tape: TourTape) {
        followUp = tape.followUp
        run = tape.run
        doer = tape.doer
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
