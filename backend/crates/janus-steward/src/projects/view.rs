//! The steward's handoffs page: how handing off goes, each project with whether work goes there
//! without the person's go, the runs it dispatched and the chats it started this week, and the
//! drafts waiting for that go.

use super::drafts::dispatch_reply;
use super::*;
use crate::store::activity::PassedTo;
use janus_base::here;
use janus_model::employee::fixed::project_hub_name;

/// What going to `to` means for the person, under a draft.
fn how(to: &PassedTo, l: Lang) -> String {
    match to {
        PassedTo::ProjectHub { .. } => tr!(
            l,
            "它先弄清背景，再决定派给谁，做完由它核对。",
            "It finds out the background, decides who does it, and checks the result."
        ),
        PassedTo::Team { .. } | PassedTo::Chat { project: Some(_), .. } => tr!(
            l,
            "你点了名，所以不经过项目主控，结果由你自己看。",
            "You named who does it, so it skips the project hub, and the result is yours to judge."
        ),
        PassedTo::Chat { project: None, .. } => {
            tr!(
                l,
                "不属于任何项目，在一个新的空文件夹里做。",
                "It belongs to no project, and works in a new empty folder."
            )
        }
    }
}

impl Steward {
    /// The steward's handoffs page: how handing off goes (and what it sends where), each project
    /// with its switch for work that goes without asking, and the runs it dispatched and the chats
    /// it started this week; with the goals waiting for the person's go (shown over the conversation), each with its
    /// project and who it goes to; and whom work in a project goes to, for one the person moves there.
    pub(crate) fn projects_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let projects = self.library.projects()?;
        let rows: Vec<Value> = self
            .library
            .in_order(&projects)
            .into_iter()
            .map(|p| json!({ "id": p.id, "name": p.name, "autoDispatch": s.auto_dispatches(&p.id) }))
            .collect();
        let step = |title: String, detail: String| json!({ "title": title, "detail": detail });
        let drafts: Vec<Value> = self
            .open_drafts()?
            .iter()
            .map(|d| {
                let code = d.code.unwrap_or_default();
                let to = self.passed(d, l);
                json!({
                    "id": d.id,
                    "code": code,
                    "to": to.goes(l),
                    "how": how(&to, l),
                    // Empty for a temporary chat, whose name says so.
                    "project": d.to.project,
                    "projectName": self.project_name(&d.to.project, l),
                    "who": d.to.who,
                    "whoName": self.who_name(&d.to.who, l),
                    "title": goal_title(&d.goal),
                    "goal": d.goal,
                    "files": (!d.files.is_empty()).then(|| {
                        tr!(l, "附上文件：{}", "With the files {}", super::handed::names(&d.files, l))
                    }),
                    "words": d.asked.said().map(|m| quoted(&m.words, m.via, m.at, c, l)),
                    "at": c.date_time(d.created_at, l),
                    "hint": d.asked.via().channel().map(|k| {
                        let reply = dispatch_reply(code, l);
                        tr!(l, "也可以在{}里回复「{reply}」", "Or reply \"{reply}\" in {}", k.name(l))
                    }),
                })
            })
            .collect();
        // The runs dispatched and the chats started this week, newest first, each with how it stands.
        let lately = self.dispatched_lately()?;
        let states = self.ports.shown.states(&lately.iter().map(|(_, row)| row).collect::<Vec<_>>(), l)?;
        let dispatched: Vec<Value> = lately
            .iter()
            .zip(states)
            .map(|((d, row), pill)| {
                let chat = d.to.target() == DispatchTarget::Chat;
                json!({
                    "run": (!chat).then_some(&row.id),
                    "solo": chat.then_some(&row.id),
                    "to": self.passed(d, l).goes(l),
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
                step(tr!(l, "你说一句", "You say it"), here!(
                    l,
                    "在 Mac 上或连好的聊天软件里，像平时一样说要做什么。只有回答你的消息时，管家才会把事转交出去；写简报和归纳时都不会。",
                    "On the Mac or in a chat app you connected, say what you want done as you always do. The steward hands work off only when answering you; never while writing a brief or organizing."
                )),
                step(tr!(l, "管家选项目、写诉求", "It picks a project and writes what you want"), tr!(
                    l,
                    "你没说谁来做，项目里的事就交给项目主控：由它弄清背景，再派给 Agent 或团队，做完由它核对。你点名了 Agent 或团队，管家就直接交给它，结果由你自己看。不需要项目文件夹的，开一个临时对话，交给一个 Agent。Janus 把你的原话原样附上，以原话为准。",
                    "When you do not say who does it, work in a project goes to the project hub, who finds out the background, has an Agent or a team do it and checks the result. Name an Agent or a team and the steward hands it straight to them, and the result is yours to judge. Work that needs no project's folder goes to a temporary chat with one Agent. Janus attaches your own words as they are, and they win."
                )),
                step(tr!(l, "先写成草稿，等你确认", "Drafted first, for your go"), tr!(
                    l,
                    "目标写成草稿列在对话末尾，可以改目标、项目和交给谁；你点「派出」或回复「派N」才转交，不想转就点「不用了」或回复「不派N」。项目页上打开了「让管家直接开工」的项目，马上开始，不停在草稿。",
                    "The goal is a draft at the end of the conversation: you may edit it, its project and whom it goes to. It is handed off once you click Dispatch or reply \"dispatch N\". Click No Thanks, or reply \"skip N\", to drop it. In a project whose page has \"Let the steward start work directly\" on, it starts right away, with no draft."
                )),
                step(tr!(l, "做完了，消息回到对话", "It works, and you hear back"), tr!(
                    l,
                    "任务提问、等你审批或输入、交付、失败和停止时，Janus 把消息写进对话，从聊天软件里说的也发到那边，回复「#N」就能回答，管家照你的话转过去，不替你拿主意。对话每答完一轮，Janus 把回复的开头写回来；你在对话里自己说了话，就算你接手了，不再写回。",
                    "When a run asks, waits for your approval or input, delivers, fails or stops, Janus writes it into the conversation, and to your chat app when you asked in one; reply to #N to answer, and the steward passes it on as you said it, deciding nothing for you. Each time a chat finishes a turn, Janus writes back the start of its reply, until you speak in the chat yourself and take it over."
                )),
                step(tr!(l, "其他任务，也能问、也能推", "Other runs: ask, and move them on"), tr!(
                    l,
                    "管家看得到所有项目的任务、值班和对话，问它「现在怎样」「这个项目怎样」「有什么要我处理」就行；你自己开的对话它只看，不在里面说话。不是管家派出的任务，你也能让它转话、回复 #N、停止、重试，或让值班现在跑一次；它只照你这一轮说的话做。",
                    "The steward sees every project's runs, Loops and chats: ask it how things stand, how a project is or what waits on you. The chats you started it only looks at, and never speaks in. For runs it did not dispatch too, it can pass your words on, answer #N, stop, retry or wake a Loop now, only as you say it this time."
                )),
            ],
            "rows": rows,
            "note": tr!(
                l,
                "管家看得到每个项目的名字、文件夹名、共享资料的开头、值班和任务（目标、看板、等你处理的事和交付），以及各 Agent 的名字；你问起时和每天写简报时，它还能读这些任务和对话里的内容，不管是谁开的，包括 Agent 的回答和工具记录，密钥不遮。它查看时这些会发给管家的模型（{}）；转交的目标（你的原话和它补充的背景）会发给做事的 Agent 的模型。",
                "The steward sees each project's name, folder name, the start of its shared context, its Loops and runs (goal, board, what waits on you and deliveries), and your Agents' names; when you ask, and when it writes the daily brief, it can also read what is in those runs and chats, whoever started them, agents' answers and tool records included, keys not masked. These go to the steward's model ({}) when it looks; a goal it hands off (your words and the background it adds) goes to the models of the agents that do it.",
                format!("{} · {}", s.endpoint(), s.model)
            ),
            "drafts": drafts,
            // What a draft or a follow-up done in no project is called where a project is picked.
            "temporary": self.project_name("", l),
            "projectHub": self.project_hub_view(l)?,
            "dispatched": dispatched,
            "dispatchedNote": tr!(
                l,
                "最近 {DISPATCHED_DAYS} 天管家派出的任务和开始的对话，新的在前",
                "Runs the steward dispatched and chats it started in the last {DISPATCHED_DAYS} days, newest first"
            ),
        }))
    }

    /// Whom work in a project goes to: 项目主控, by what the person calls it, with why it can take none
    /// now; null once deleted, but for that.
    fn project_hub_view(&self, l: Lang) -> Result<Value> {
        let there = self.library.project_hub(l)?;
        Ok(json!({
            "who": there.as_ref().map(|e| Who::Employee(e.id.clone())),
            "name": there.map_or_else(|| project_hub_name(l).into(), |e| e.name),
            "problem": self.project_hub_ready().err().map(|e| format!("{e:#}")),
        }))
    }
}
