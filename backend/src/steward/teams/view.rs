//! The steward's handoffs page: each team with what the steward may do there, whether it tells
//! of the other runs too, the runs it dispatched and the chats it started this week, and the
//! drafts waiting for the person's go.

use super::*;

impl App {
    /// The steward's handoffs page: how handing off goes, each team with what the steward may do
    /// there (the choices, and what turning one on sends where), and the runs it dispatched and the
    /// chats it started this week; with the goals waiting for the person's go (shown over the
    /// conversation), a chat's with the folders it may pick for one.
    // @project-doc docs/domains/20261206-steward_teams.md#teams
    // @project-doc docs/domains/20261206-steward_teams.md#chats
    pub(in crate::steward) fn teams_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let rows: Vec<Value> = self
            .library
            .teams()?
            .iter()
            .map(|team| json!({ "id": team.id, "name": team.name, "path": team.path, "access": s.team(&team.id) }))
            .collect();
        let choice =
            |a: TeamAccess, label: String, detail: String| json!({ "access": a, "label": label, "detail": detail });
        let step = |title: String, detail: String| json!({ "title": title, "detail": detail });
        let projects = self.steward_projects(s)?;
        let folder_name = |path: &str| chats::folder_named(&projects, path, l);
        let drafts: Vec<Value> = self
            .open_drafts(s)?
            .iter()
            .map(|d| {
                let code = d.code.unwrap_or_default();
                // A chat's: the folder it works in and who it is with, as the person may change them.
                let chat = match &d.to {
                    DispatchTo::Team(_) => Value::Null,
                    DispatchTo::Chat { project, with } => json!({
                        "project": project,
                        "projectName": folder_name(project),
                        "employee": match with { ChatWho::Employee(id) => Some(id), ChatWho::Agent(_) => None },
                        "agent": match with { ChatWho::Agent(id) => Some(id), ChatWho::Employee(_) => None },
                    }),
                };
                json!({
                    "id": d.id,
                    "code": code,
                    "target": d.to.target(),
                    "to": self.passed(d).words(l),
                    "sheetTitle": match d.to {
                        DispatchTo::Team(_) => tr!(l, "派给{}", "Dispatch to {}", self.passed(d).words(l)),
                        DispatchTo::Chat { .. } => tr!(l, "开始对话", "Start a chat"),
                    },
                    "chat": chat,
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
                let chat = d.to.team().is_none();
                json!({
                    "run": (!chat).then_some(&row.id),
                    "solo": chat.then_some(&row.id),
                    "to": self.passed(d).words(l),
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
                step(tr!(l, "管家选团队或对话、写目标", "It picks a team or a chat, and writes the goal"), tr!(
                    l,
                    "要多人分工、交付和验收的，交给下面打开了的团队；一个 Agent 就能做完的，开一个对话，在新的空目录、你对话过的项目或打开了的团队的文件夹里做，默认用你上次对话的 Agent 和设置。Janus 把你的原话原样附在目标里，以原话为准。",
                    "Work that needs a team to split, deliver and accept goes to one of the teams opened below. Work one agent can finish goes to a chat, in a new empty folder, a project you chatted in or the folder of a team opened below, with the agent and settings of your last chat. Janus attaches your own words as they are, and they win."
                )),
                step(tr!(l, "你确认了才转交", "Handed off once you say so"), tr!(
                    l,
                    "目标写成草稿列在对话上方，可以改目标，对话还能改文件夹和 Agent；你点「派出」或回复「派N」才转交，不想转就点「不用了」或回复「不派N」。",
                    "The goal is a draft above the conversation: you may edit it, and a chat's folder and agent. It is handed off once you click Dispatch or reply \"dispatch N\". Click No Thanks, or reply \"skip N\", to drop it."
                )),
                step(tr!(l, "做完了，消息回到对话", "It works, and you hear back"), tr!(
                    l,
                    "团队提问、等你审批或输入、交付、失败和停止时，Janus 把消息写进对话，从微信说的也发回微信，回复「#N」就能回答，管家照你的话转给团队，不替你拿主意。对话每答完一轮，Janus 把回复的开头写回来；你在对话里自己说了话，就算你接手了，不再写回。",
                    "When a team asks, waits for your approval or input, delivers, fails or stops, Janus writes it into the conversation, and to WeChat when you asked there; reply to #N to answer, and the steward passes it on as you said it, deciding nothing for you. Each time a chat finishes a turn, Janus writes back the start of its reply, until you speak in the chat yourself and take it over."
                )),
                step(tr!(l, "其他任务，也能问、也能推", "Other runs: ask, and move them on"), tr!(
                    l,
                    "管家看得到所有团队的任务和值班，问它「现在怎样」「有什么要我处理」就行。打开了的团队，不是管家派出的任务你也能让它转话、回复 #N、停止、重试，或让值班现在跑一次；它只照你这一轮说的话做。",
                    "The steward sees every team's runs and Loops: ask it how things stand or what waits on you. On the teams opened below, it can also pass your words on, answer #N, stop, retry or wake a Loop now for runs it did not dispatch, only as you say it this time."
                )),
            ],
            "rows": rows,
            "choices": [
                choice(TeamAccess::Off, tr!(l, "不能派", "Off"), tr!(l, "管家只能看，不能派活和替你处理", "The steward only looks; it neither dispatches nor acts for you")),
                choice(TeamAccess::Ask, tr!(l, "先问我", "Ask me"), tr!(l, "管家写好目标，你确认了才派出；照你的话推进它的任务", "It writes the goal, dispatched once you say so, and moves its runs on as you say")),
            ],
            "note": tr!(
                l,
                "管家看得到每个团队的名字、成员、共享资料的开头、值班和任务（目标、看板、等你处理的事和交付），以及你开的对话的状态和最后一句话，它查看时这些会发给管家的模型（{}）；转交的目标（你的原话和它补充的背景）会发给团队或对话的 Agent 的模型。档位只管能不能派：不能派的团队，管家只能看。新建的团队默认先问我。管家还能看到你最近对话过的项目文件夹的路径和名字，用来给对话选文件夹。",
                "The steward sees each team's name, members, the start of its shared context, its Loops and runs (goal, board, what waits on you and deliveries), and the state and last words of your chats, which go to the steward's model ({}) when it looks; a goal it hands off (your words and the background it adds) goes to the models of the team's or the chat's agents. The choice is about dispatching only: a team left Off is only looked at. A new team starts at Ask me. The steward also sees the paths and names of the project folders you chatted in lately, to pick one for a chat.",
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
            // The folders a chat's draft offers, besides a new empty one and any the person picks.
            "projects": projects.iter().map(|(path, name)| json!({ "path": path, "name": name })).collect::<Vec<_>>(),
            "ownFolder": folder_name(""),
            "dispatched": dispatched,
            "dispatchedNote": tr!(
                l,
                "最近 {DISPATCHED_DAYS} 天管家派出的任务和开始的对话，新的在前",
                "Runs the steward dispatched and chats it started in the last {DISPATCHED_DAYS} days, newest first"
            ),
        }))
    }
}
