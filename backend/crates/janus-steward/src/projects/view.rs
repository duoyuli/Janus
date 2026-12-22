//! The steward's handoffs page: each project with whether the steward may start work there, whether
//! it tells of the other runs too, the runs it dispatched and the chats it started this week, and
//! the drafts waiting for the person's go.

use super::*;

impl Steward {
    /// The steward's handoffs page: how handing off goes, each project with its switch (and what
    /// turning one on sends where), and the runs it dispatched and the chats it started this week;
    /// with the goals waiting for the person's go (shown over the conversation), each with its
    /// project and who does it, as the person may change them.
    // @project-doc docs/domains/20261206-steward_projects.md#teams
    // @project-doc docs/domains/20261206-steward_projects.md#chats
    pub(crate) fn projects_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let rows: Vec<Value> = self
            .library
            .projects()?
            .iter()
            .map(|p| json!({ "id": p.id, "name": p.name, "path": p.path, "on": s.open(&p.id) }))
            .collect();
        let step = |title: String, detail: String| json!({ "title": title, "detail": detail });
        let drafts: Vec<Value> = self
            .open_drafts(s)?
            .iter()
            .map(|d| {
                let code = d.code.unwrap_or_default();
                json!({
                    "id": d.id,
                    "code": code,
                    "target": d.to.target(),
                    "to": self.passed(d, l).words(l),
                    "sheetTitle": match d.to.target() {
                        DispatchTarget::Team => tr!(l, "派给{}", "Dispatch to {}", self.passed(d, l).words(l)),
                        DispatchTarget::Chat => tr!(l, "开始对话", "Start a chat"),
                    },
                    // Empty for a temporary chat, whose name says so.
                    "project": d.to.project,
                    "projectName": self.project_name(&d.to.project, l),
                    "who": d.to.who,
                    "whoName": self.who_name(&d.to.who, l),
                    "title": goal_title(&d.goal),
                    "goal": d.goal,
                    "context": d.context,
                    "words": d.asked.said().map(|m| quoted(&m.words, m.via, m.at, c, l)),
                    "at": c.date_time(d.created_at, l),
                    "hint": match d.asked.via() {
                        Via::Wechat => Some(tr!(l, "也可以在微信里回复「派{code}」", "Or reply \"dispatch {code}\" in WeChat")),
                        Via::App => None,
                    },
                })
            })
            .collect();
        // The runs dispatched and the chats started this week, newest first, each with how it stands.
        let dispatched: Vec<Value> = self
            .dispatched_lately()?
            .iter()
            .map(|(d, row)| {
                let pill = self.ports.records.row_label(row, l);
                let chat = d.to.target() == DispatchTarget::Chat;
                json!({
                    "run": (!chat).then_some(&row.id),
                    "solo": chat.then_some(&row.id),
                    "to": self.passed(d, l).words(l),
                    "title": row_title(row, l),
                    "state": pill.text,
                    "tone": pill.tone,
                    "at": c.date_time(d.created_at, l),
                    // Where it was asked: where the person said it, or the follow-ups page.
                    "via": match &d.asked {
                        Asked::Message(m) => via_name(m.via, l),
                        Asked::FollowUp(_) => tr!(l, "跟进", "Follow-up"),
                    },
                })
            })
            .collect();
        Ok(json!({
            "flow": [
                step(tr!(l, "你说一句", "You say it"), tr!(
                    l,
                    "在 Mac 上或微信里，像平时一样说要做什么。只有回答你的消息时，管家才会把事转交出去；写简报和归纳时都不会。",
                    "On the Mac or in WeChat, say what you want done as you always do. The steward hands work off only when answering you; never while writing a brief or organizing."
                )),
                step(tr!(l, "管家选项目、选谁来做、写目标", "It picks a project and who does it, and writes the goal"), tr!(
                    l,
                    "要多人分工、交付和验收的，交给一个团队；一个人就能做完的，和一名数字员工或一个 Agent 开对话。只在下面打开了的项目里做；不需要项目文件夹的，开一个临时对话。Janus 把你的原话原样附在目标里，以原话为准。",
                    "Work to be split, delivered and accepted goes to a team; work one person can finish goes to a chat with a digital employee or an agent. It is done only in the projects turned on below, or, when it needs no project's folder, in a temporary chat. Janus attaches your own words as they are, and they win."
                )),
                step(tr!(l, "你确认了才转交", "Handed off once you say so"), tr!(
                    l,
                    "目标写成草稿列在对话末尾，可以改目标、项目和谁来做；你点「派出」或回复「派N」才转交，不想转就点「不用了」或回复「不派N」。",
                    "The goal is a draft at the end of the conversation: you may edit it, its project and who does it. It is handed off once you click Dispatch or reply \"dispatch N\". Click No Thanks, or reply \"skip N\", to drop it."
                )),
                step(tr!(l, "做完了，消息回到对话", "It works, and you hear back"), tr!(
                    l,
                    "任务提问、等你审批或输入、交付、失败和停止时，Janus 把消息写进对话，从微信说的也发回微信，回复「#N」就能回答，管家照你的话转过去，不替你拿主意。对话每答完一轮，Janus 把回复的开头写回来；你在对话里自己说了话，就算你接手了，不再写回。",
                    "When a run asks, waits for your approval or input, delivers, fails or stops, Janus writes it into the conversation, and to WeChat when you asked there; reply to #N to answer, and the steward passes it on as you said it, deciding nothing for you. Each time a chat finishes a turn, Janus writes back the start of its reply, until you speak in the chat yourself and take it over."
                )),
                step(tr!(l, "其他任务，也能问、也能推", "Other runs: ask, and move them on"), tr!(
                    l,
                    "管家看得到所有项目的任务和值班，问它「现在怎样」「有什么要我处理」就行。打开了的项目，不是管家派出的任务你也能让它转话、回复 #N、停止、重试，或让值班现在跑一次；它只照你这一轮说的话做。",
                    "The steward sees every project's runs and Loops: ask it how things stand or what waits on you. In the projects turned on below, it can also pass your words on, answer #N, stop, retry or wake a Loop now for runs it did not dispatch, only as you say it this time."
                )),
            ],
            "rows": rows,
            "note": tr!(
                l,
                "打开的项目，管家能在里面派活（先问你），也能照你的话回复、停止、重试那里的任务；关着的只能看。新建的项目默认打开，临时对话不受开关限制。管家看得到每个项目的名字、文件夹名、共享资料的开头、值班和任务（目标、看板、等你处理的事和交付），数字员工的名字和职责、团队预设里有谁，以及你开的对话的状态和最后一句话，它查看时这些会发给管家的模型（{}）；转交的目标（你的原话和它补充的背景）会发给做事的 Agent 的模型。",
                "In a project turned on, the steward may start work (it asks you first) and reply to, stop or retry the runs there as you say; in one turned off it only looks. A new project starts turned on, and temporary chats need no switch. The steward sees each project's name, folder name, the start of its shared context, its Loops and runs (goal, board, what waits on you and deliveries), your digital employees' names and duties, who is in each team preset, and the state and last words of your chats, which go to the steward's model ({}) when it looks; a goal it hands off (your words and the background it adds) goes to the models of the agents that do it.",
                format!("{} · {}", s.endpoint(), s.model)
            ),
            // Whether the runs it did not dispatch are told in the conversation too.
            "otherRuns": {
                "on": s.other_runs,
                "label": tr!(l, "其他任务的动静也告诉我", "Tell me about other runs too"),
                "note": tr!(
                    l,
                    "不是管家派出的任务提问、等你审批、等你输入、失败时，Janus 也写进对话；连着微信时也发到微信，内容经过微信的服务器。交付和停止只写管家派出的。关掉后不再写新的，已写的留着。",
                    "When a run the steward did not dispatch asks, waits for your approval or input, or fails, Janus writes it into the conversation too, and to WeChat while it is connected, through WeChat's servers. Deliveries and stops are written only for the runs it dispatched. Turned off, nothing new is written; what was written stays."
                ),
            },
            "drafts": drafts,
            // What a draft or a follow-up done in no project is called where a project is picked.
            "temporary": self.project_name("", l),
            "dispatched": dispatched,
            "dispatchedNote": tr!(
                l,
                "最近 {DISPATCHED_DAYS} 天管家派出的任务和开始的对话，新的在前",
                "Runs the steward dispatched and chats it started in the last {DISPATCHED_DAYS} days, newest first"
            ),
        }))
    }
}
