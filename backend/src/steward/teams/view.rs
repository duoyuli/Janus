//! The steward's teams page: each team with what the steward may do there, the runs it dispatched
//! this week, and the drafts waiting for the person's go.

use super::*;

impl App {
    /// The steward's teams page: how dispatching goes, each team with what the
    /// steward may do there (the choices, and what turning one on sends where), and the runs it
    /// dispatched this week; with the goals waiting for the person's go (shown over the conversation).
    // @project-doc docs/domains/20261206-steward_teams.md#teams
    pub(in crate::steward) fn teams_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let rows: Vec<Value> = self
            .teams()?
            .iter()
            .map(|team| json!({ "id": team.id, "name": team.name, "path": team.path, "access": s.team(&team.id) }))
            .collect();
        let choice =
            |a: TeamAccess, label: String, detail: String| json!({ "access": a, "label": label, "detail": detail });
        let step = |title: String, detail: String| json!({ "title": title, "detail": detail });
        let team = |id: &str| self.team(id).map(|team| team.name).unwrap_or_default();
        let drafts: Vec<Value> = self
            .open_drafts(s)?
            .iter()
            .map(|d| {
                let code = d.code.unwrap_or_default();
                json!({
                    "id": d.id,
                    "code": code,
                    "team": team(&d.team),
                    "title": goal_title(&d.goal),
                    "goal": d.goal,
                    "context": d.context,
                    "words": quoted(&d.words, d.via, d.said_at, c, l),
                    "at": c.date_time(d.created_at, l),
                    "hint": match d.via {
                        Via::Wechat => Some(tr!(l, "也可以在微信里回复「派{code}」", "Or reply \"dispatch {code}\" in WeChat")),
                        Via::App => None,
                    },
                })
            })
            .collect();
        // The runs dispatched this week, newest first, each with how it stands.
        let dispatched: Vec<Value> = self
            .dispatched_lately()?
            .iter()
            .map(|(d, row)| {
                let pill = row_label(row, l);
                json!({
                    "run": row.id,
                    "team": team(&d.team),
                    "title": row_title(row, l),
                    "state": pill.text,
                    "tone": pill.tone,
                    "at": c.date_time(d.created_at, l),
                    "via": via_name(d.via, l),
                })
            })
            .collect();
        Ok(json!({
            "flow": [
                step(tr!(l, "你说一句", "You say it"), tr!(
                    l,
                    "在 Mac 上或微信里，像平时一样说要做什么。只有回答你的消息时，管家才会把事交给团队；写简报和归纳时都不会。",
                    "On the Mac or in WeChat, say what you want done as you always do. The steward passes work on only when answering you; never while writing a brief or organizing."
                )),
                step(tr!(l, "管家选团队、写目标", "It picks a team and writes the goal"), tr!(
                    l,
                    "它按 Wiki 和这次的对话选一个下面打开了的团队，写好目标和用得上的背景。Janus 把你的原话原样附在目标里，负责人以原话为准。",
                    "From its wiki and this conversation it picks one of the teams opened below, and writes the goal with the background that helps. Janus attaches your own words as they are, and the lead goes by them."
                )),
                step(tr!(l, "你确认了才派出", "Dispatched once you say so"), tr!(
                    l,
                    "目标写成草稿列在对话上方，你点「派出」或回复「派N」才进派发队列；不想派就点「不用了」或回复「不派N」。",
                    "The goal is a draft above the conversation; it goes into the dispatch queue once you click Dispatch or reply \"dispatch N\". Click No Thanks, or reply \"skip N\", to drop it."
                )),
                step(tr!(l, "团队做，消息回到对话", "The team works, and you hear back"), tr!(
                    l,
                    "团队提问、等你审批或输入、交付、失败和停止时，Janus 把消息写进对话，从微信说的也发回微信。回复「#N」就能回答提问、审批或输入，管家照你的话转给团队，不替你拿主意；验收在 Mac 或手机网页上做。",
                    "When the team asks, waits for your approval or input, delivers, fails or stops, Janus writes it into the conversation, and to WeChat when you asked there. Reply to #N to answer a question, an approval or a form, and the steward passes it on as you said it, deciding nothing for you; acceptance is done on the Mac or the phone's web page."
                )),
            ],
            "rows": rows,
            "choices": [
                choice(TeamAccess::Off, tr!(l, "不能派", "Off"), tr!(l, "管家看不到这个团队", "The steward does not see this team")),
                choice(TeamAccess::Ask, tr!(l, "先问我", "Ask me"), tr!(l, "管家写好目标，你确认了才派出", "It writes the goal; dispatched once you say so")),
            ],
            "note": tr!(
                l,
                "打开的团队，管家会看到它的名字、成员、共享资料的开头和最近的目标，这些会发给管家的模型（{}）；派出的目标（你的原话和它补充的背景）会发给团队 Agent 的模型。没打开的团队，管家看不到，名字也不会出现。新建的团队默认先问我。",
                "For a team turned on, the steward sees its name, members, the start of its shared context and latest goals, which go to the steward's model ({}); a goal it dispatches (your words and the background it adds) goes to the team's agents' models. A team left off is not shown to it, not even by name. A new team starts at Ask me.",
                format!("{} · {}", s.endpoint(), s.model)
            ),
            "drafts": drafts,
            "dispatched": dispatched,
            "dispatchedNote": tr!(
                l,
                "最近 {DISPATCHED_DAYS} 天管家派出的任务，新的在前",
                "Runs the steward dispatched in the last {DISPATCHED_DAYS} days, newest first"
            ),
        }))
    }
}
