//! What a chat's digital employee dispatched, as the chat's page shows it: each piece of work with
//! who does it and how it stands now, read off that record's own fold; and on the page of a piece of
//! work, which chat dispatched it. A record keeps nothing of this itself: its state is its own log's.

use super::board::request_fact;
use super::lines::{Sender, SentBy, Speaker, how_far, label};
use super::pages::Pages;
use super::turns::{Role, role};
use super::words::approver;
use super::{Fold, RequestKind, RunState, Words, data, text};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::{first_line, joined_zh, opening, plain};
use janus_base::tr;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::employee::Face;
use janus_library::employee::looks::Looks;
use janus_library::loops::LoopDef;
use janus_model::pending::{PendingFact, PendingKind};
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::run::status::MergeState;
use janus_model::shown::Destination;
use janus_model::tools::{CalledTool, janus_echo};
use janus_model::worktrees::{PlaceWhy, Placed};
use janus_session::{RecordSnapshot, row_title};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// All a chat dispatched (`Page::dispatched`).
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dispatched {
    /// 「2 件在做」; empty when nothing is.
    pub line: String,
    /// 「1 件等你」; empty when nothing does.
    pub waiting_line: String,
    pub running: usize,
    pub waiting: usize,
    /// What waits for the person first, then what goes on, and what is finished last.
    pub items: Vec<Item>,
}

/// One piece of dispatched work.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub owner: LogOwner,
    pub title: String,
    /// The one person's name, or the team's.
    pub who: String,
    /// 「派给 Codex」, 「派给团队「产品研发队」」.
    pub to: String,
    /// That it changes the person's own folder, when it works in no copy; empty otherwise.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place: String,
    pub people: Vec<Face>,
    pub state: Pill,
    /// What it is at, what it changed or why it stopped; empty when there is nothing to say.
    pub detail: String,
    /// It waits for the person.
    pub waiting: bool,
    /// The person can stop it: it is at work, or will be.
    pub can_stop: bool,
    #[serde(skip)]
    at: At,
}

/// The chat or the Loop that dispatched the record a page is of, deleted since or not.
#[derive(Clone, Debug)]
pub struct DispatchedFrom {
    /// Where it is read (`Page::from`); none once it is deleted.
    pub record: Option<FromRecord>,
    /// It, as what it said there names it (`Words::sender`).
    pub by: Speaker,
}

/// The record a chat is, or a Loop's own.
#[derive(Clone, Debug, Serialize)]
pub struct FromRecord {
    pub id: String,
    /// A chat's, or a goal run's once others were brought into it.
    pub owner: LogOwner,
    pub title: String,
    /// Its digital employee's name.
    pub who: String,
}

/// How far a piece of work is, in the order the page lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    Waiting,
    Running,
    /// Its turn over, with something still to come of it.
    Resting,
    Finished,
}

/// What the state of a record says of it, before it is put in words.
#[derive(Clone, Debug)]
pub(super) struct Standing {
    at: At,
    pub(super) state: Pill,
    pub(super) detail: String,
    can_stop: bool,
    /// `Item::place`.
    place: String,
}

impl Standing {
    fn new(at: At, text: impl Into<String>, tone: Tone, detail: String) -> Standing {
        Standing { at, state: Pill { text: text.into(), tone }, detail, can_stop: false, place: String::new() }
    }
}

/// The chat whose page it is, as far as the state of what it dispatched depends on it.
pub(super) struct Dispatcher {
    pub name: String,
    /// In a turn: it goes over what came back.
    pub in_turn: bool,
}

impl Pages {
    /// `rows`, which the chat `by` is of dispatched, as its page shows them.
    pub(super) fn dispatched(&self, rows: &[RecordRow], by: &Dispatcher, lang: Lang) -> Result<Dispatched> {
        let looks = self.library.looks()?;
        let mut items = vec![];
        for row in rows {
            let who = self.library.who_does(row, lang)?;
            let to = Destination::Here { who: &who, team: row.kind.owner() == LogOwner::Run }.text(lang);
            items.push(self.item(row, self.standing(row, by, lang)?, (who, to), &looks, lang));
        }
        items.sort_by_key(|i| i.at);
        let count = |at| items.iter().filter(|i| i.at == at).count();
        let (running, waiting) = (count(At::Running), count(At::Waiting));
        let say = |n: usize, line: String| if n == 0 { String::new() } else { line };
        Ok(Dispatched {
            line: say(running, tr!(lang, "{running} 件在做", "{running} in progress")),
            waiting_line: say(waiting, tr!(lang, "{waiting} 件等你", "{waiting} waiting for you")),
            running,
            waiting,
            items,
        })
    }

    /// `row` as its card, how it stands being `s`; `(who, to)`: who does it, and where it went in words.
    pub(super) fn item(
        &self,
        row: &RecordRow,
        s: Standing,
        (who, to): (String, String),
        looks: &Looks,
        lang: Lang,
    ) -> Item {
        Item {
            id: row.id.clone(),
            owner: row.kind.owner(),
            title: row_title(row, lang),
            who,
            to,
            place: s.place,
            people: self.library.people_of(&row.snapshot, looks),
            state: s.state,
            detail: s.detail,
            waiting: s.at == At::Waiting,
            can_stop: s.can_stop,
            at: s.at,
        }
    }

    /// What the Loop that handed `row` out was called then: a team's goal says it where it was queued, an Agent's
    /// first message on the message. None for one from before either did.
    fn loop_was_called(&self, row: &RecordRow) -> Result<Option<String>> {
        let kinds = [EventKind::RunQueued, EventKind::UserMessage];
        let first = self.k.db.events_of_kinds_within(&row.id, &kinds, (0, i64::MAX), 1)?;
        Ok(first.first().and_then(loop_named))
    }

    /// The chat or the Loop that dispatched `row`; none when the person or their steward did. What it dispatched
    /// stays once it is deleted, and is still not the person's own.
    pub(super) fn dispatched_from(&self, row: &RecordRow, lang: Lang) -> Result<Option<DispatchedFrom>> {
        let sender = match (row.origin.loop_id(), row.origin.chat_id()) {
            (Some(_), _) => Sender::Loop,
            (None, Some(_)) => Sender::Chat,
            (None, None) => return Ok(None),
        };
        let of_loop = row.origin.loop_id().map(|id| self.k.db.get::<LoopDef>(id)).transpose()?.flatten();
        let id = of_loop.as_ref().map(|of| of.solo.as_str()).or(row.origin.chat_id());
        let Some(chat) = id.map(|id| self.k.db.record(id)).transpose()?.flatten() else {
            let title = if sender == Sender::Loop { self.loop_was_called(row)? } else { None };
            let by = Speaker::Line(SentBy::deleted(sender, title.as_deref(), lang));
            return Ok(Some(DispatchedFrom { record: None, by }));
        };
        let snapshot = RecordSnapshot::of(&chat.snapshot)?;
        let who = snapshot.members().iter().find(|m| m.lead).map(|m| m.name.clone()).unwrap_or_default();
        let owner = chat.kind.owner();
        if let Some(of) = of_loop {
            let by = Speaker::Line(SentBy::of_loop(&of.title(), lang));
            let record = Some(FromRecord { id: chat.id, owner, title: of.title(), who });
            return Ok(Some(DispatchedFrom { record, by }));
        }
        let people = self.library.people_of(&chat.snapshot, &self.library.looks()?);
        let by = Speaker::Named { name: who.clone(), people, back: true };
        let title = row_title(&chat, lang);
        Ok(Some(DispatchedFrom { record: Some(FromRecord { id: chat.id, owner, title, who }), by }))
    }

    /// How `row`, dispatched by `by`, stands now.
    pub(super) fn standing(&self, row: &RecordRow, by: &Dispatcher, l: Lang) -> Result<Standing> {
        let place = self.views.current(&row.id, |f| in_folder(f, l))?;
        Ok(Standing { place, ..self.stands(row, by, l)? })
    }

    fn stands(&self, row: &RecordRow, by: &Dispatcher, l: Lang) -> Result<Standing> {
        let live = self.records.live(&row.id);
        let asks = self.views.asks_of(row, live, l)?;
        if let Some(asked) = asks.pending.iter().find(|p| p.you) {
            let can_stop = live && (row.status.is_active() || self.views.current(&row.id, |f| goes_on(&f.state))?);
            let s = Standing::new(At::Waiting, asked.label.clone(), Tone::Amber, waits_for(asked));
            return Ok(Standing { can_stop, ..s });
        }
        let taken_over = self.k.db.taken_over(&row.id)?;
        self.views.current(&row.id, |f| {
            let w = Words::of(l, &row.snapshot, jiff::tz::TimeZone::UTC);
            match row.kind.owner() {
                LogOwner::Run => goal_standing(row, &f.state, live, &w),
                LogOwner::Solo => chat_standing(&f.state, by, (live, taken_over), || f.doing(&w), &w),
            }
        })
    }
}

impl Fold {
    /// The call a chat's turn is on; else the last one it made, unless that was to one of Janus's own tools,
    /// whose doing shows elsewhere once done. None before the turn's first.
    pub(super) fn doing(&self, w: &Words) -> Option<String> {
        let begun = self.shown.values().filter(|e| e.kind() != EventKind::UserMessage && role(e) == Role::Opener);
        let begun = begun.map(|e| e.seq).max().unwrap_or(0);
        let calls = || self.shown.values().filter(|e| e.seq > begun && role(e) == Role::Tool && !janus_echo(data(e)));
        let over = |e: &Event| {
            calls()
                .any(|x| x.kind() != EventKind::ToolStarted && data(x)["callId"] == data(e)["callId"] && x.seq > e.seq)
        };
        let on = calls().filter(|e| e.kind() == EventKind::ToolStarted && !over(e)).max_by_key(|e| e.seq);
        let (last, running) = (on.or_else(|| calls().max_by_key(|e| e.seq))?, on.is_some());
        let d = data(last);
        if CalledTool::janus_call(&text(&d["tool"])).is_some() {
            return running.then(|| super::acts::label(last, true, &self.state, w).0);
        }
        let run = &self.state.run;
        let (_, stage, input) = how_far(&self.state, &self.asked, last, running);
        let (verb, what, _) = label(&text(&d["tool"]), &run.relative(&input), &last.text, stage, &run.workdir, w.lang);
        Some([verb, what].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "))
    }
}

/// The Loop event `e`, the first of what it handed out, names.
fn loop_named(e: &Event) -> Option<String> {
    let d = e.data.as_ref()?;
    let name = if e.kind() == EventKind::RunQueued { &d["origin"]["name"] } else { &d["byName"] };
    name.as_str().filter(|n| !n.is_empty()).map(str::to_string)
}

/// What is asked, in a line: whose it is and that it waits are on the card already.
fn waits_for(asked: &PendingFact) -> String {
    let said = match asked.kind {
        // To the letter: what looks like a mark in it is part of the command.
        PendingKind::Approval if !asked.text.is_empty() => return first_line(&asked.text),
        PendingKind::Approval | PendingKind::Input => &asked.text,
        PendingKind::Question if !asked.question.is_empty() => &asked.question,
        PendingKind::Question => &asked.text,
        _ => &asked.title,
    };
    first_line(&plain(if said.is_empty() { &asked.title } else { said }))
}

/// 「直接改这个文件夹」, for one that does (`Placed::in_copy`).
fn in_folder(f: &Fold, l: Lang) -> String {
    let created = f.shown.values().find(|e| e.kind() == EventKind::RunCreated);
    let placed = created.and_then(|e| Placed::deserialize(&e.data.as_ref()?["place"]).ok());
    placed.filter(|p| !p.in_copy() && p.why != PlaceWhy::Dispatcher).map(|p| p.words(l)).unwrap_or_default()
}

/// 「改了 3 个文件」.
fn changed(n: usize, l: Lang) -> String {
    match (l, n) {
        (Lang::En, 1) => "1 file changed".into(),
        _ => tr!(l, "改了 {n} 个文件", "{n} files changed"),
    }
}

fn stopped(l: Lang, half_done: bool) -> Standing {
    let kept = l.pick("改到一半的内容留在副本里", "What it had changed stays in its copy");
    Standing::new(
        At::Finished,
        l.pick("已停止", "Stopped"),
        Tone::Gray,
        if half_done { kept.into() } else { String::new() },
    )
}

impl Standing {
    /// How a chat that hands work out stands with `below`, what it handed out, once its own turn is over: it
    /// waits when one of them waits for the person, and is at work while any goes on.
    pub(super) fn over(self, below: &[Standing], l: Lang) -> Standing {
        if self.at != At::Finished {
            return self;
        }
        if let Some(waits) = below.iter().find(|s| s.at == At::Waiting) {
            return Standing { can_stop: false, place: self.place, ..waits.clone() };
        }
        let n = below.iter().filter(|s| s.at == At::Running).count();
        if n == 0 {
            return self;
        }
        let detail = match (l, n) {
            (Lang::En, 1) => "1 job it handed out is in progress".into(),
            _ => tr!(l, "派出的 {n} 件在做", "{n} jobs it handed out are in progress"),
        };
        Standing { place: self.place, ..Standing::new(At::Running, l.pick("干活中", "Working"), Tone::Blue, detail) }
    }
}

/// Whether whoever leads it is in a turn, or about to begin one.
fn goes_on(st: &RunState) -> bool {
    let turn = st.lead_turn();
    !turn.idle || turn.opening
}

fn broke_off(st: &RunState, w: &Words) -> Standing {
    let raw = &st.run.error;
    let why = match w.cannot_lead(st.run.kind) {
        Some(off) => off.briefly(w.lang),
        _ if raw.is_empty() => String::new(),
        _ => w.failure(raw, "").title,
    };
    Standing::new(At::Resting, w.lang.pick("中断了", "Broke off"), Tone::Red, why)
}

/// How one person's chat stands; `(live, taken_over)`: whether it is in memory, and whether the
/// person took it over from the chat that dispatched it.
fn chat_standing(
    st: &RunState,
    by: &Dispatcher,
    (live, taken_over): (bool, bool),
    doing: impl FnOnce() -> Option<String>,
    w: &Words,
) -> Standing {
    let l = w.lang;
    let left = st.run.left.as_ref();
    let who = &by.name;
    if st.run.status == Some(RecordStatus::Cancelled) || st.lead_stopped {
        return stopped(l, left.is_some());
    }
    if live && goes_on(st) {
        // Nothing runs while whoever handed it out has a step of it to approve.
        let asks = st.inbox.iter().find(|r| r.kind == RequestKind::Approval && r.first.is_some());
        let (state, detail) = match asks {
            Some(r) => (approver(r.first.as_ref(), l), waits_for(&request_fact(st, r))),
            None => (l.pick("干活中", "Working").into(), doing().unwrap_or_default()),
        };
        let s = Standing::new(At::Running, state, Tone::Blue, detail);
        return Standing { can_stop: true, ..s };
    }
    // One Janus closed between turns did not break off; one whose last turn failed did, opened again since or not.
    let broken = matches!(st.run.status, Some(RecordStatus::Failed | RecordStatus::Interrupted)) && !st.run.parked;
    if broken || !st.run.error.is_empty() {
        return broke_off(st, w);
    }
    let Some(left) = left else {
        // All of it is on the person's branch, or there was nothing to bring there.
        return match &st.run.brought {
            Some(c) => {
                let there = c.branch.as_deref().unwrap_or(l.pick("你的文件夹", "your folder"));
                let n = changed(c.files, l);
                let detail = tr!(l, "{n} · 进了 {there}", "{n} · on {there}");
                Standing::new(At::Finished, l.pick("已合并", "Merged"), Tone::Green, detail)
            }
            None => {
                let said = st.lead_reply.as_ref().map(|r| opening(&r.text)).unwrap_or_default();
                Standing::new(At::Finished, l.pick("做完了", "Done"), Tone::Green, said)
            }
        };
    };
    let n = changed(left.files, l);
    if taken_over {
        let detail = tr!(l, "{n} · 你接手了", "{n} · you took it over");
        return Standing::new(At::Resting, l.pick("还没合并", "Not merged"), Tone::Gray, detail);
    }
    if by.in_turn {
        let checks = l.pick(&joined_zh(&[who, "在核对"]), &format!("{who} is checking it")).to_string();
        let detail = format!("{n} · {checks}");
        return Standing::new(At::Running, l.pick("核对中", "Checking"), Tone::Blue, detail);
    }
    Standing::new(At::Resting, l.pick("还没合并", "Not merged"), Tone::Gray, n)
}

/// What delivery `d` says first: its report has a headline only when the lead wrote that section.
pub(super) fn delivery_opening(d: &Value) -> String {
    let said = [&d["headline"], &d["summary"]].into_iter().map(|x| opening(&text(x)));
    said.into_iter().find(|x| !x.is_empty()).unwrap_or_default()
}

/// How a team's goal stands; `live`: whether it is in memory.
pub(super) fn goal_standing(row: &RecordRow, st: &RunState, live: bool, w: &Words) -> Standing {
    let l = w.lang;
    let done = st.subtasks.iter().filter(|t| t.status.is_ended()).count();
    let all = st.subtasks.len();
    let progress = || match all {
        0 => {
            let lead = RecordSnapshot::of(&row.snapshot)
                .ok()
                .and_then(|s| s.members().iter().find(|m| m.lead).map(|m| m.name.clone()));
            match lead {
                Some(lead) => l.pick(&joined_zh(&[&lead, "在拆任务"]), &format!("{lead} is splitting it up")).into(),
                None => String::new(),
            }
        }
        _ => tr!(l, "子任务做完 {done}/{all}", "{done} of {all} subtasks done"),
    };
    let going =
        |state: &str, detail| Standing { can_stop: true, ..Standing::new(At::Running, state, Tone::Blue, detail) };
    match row.status {
        RecordStatus::Queued => going(l.pick("排队中", "Queued"), String::new()),
        s if s.is_active() => going(l.pick("干活中", "Working"), progress()),
        RecordStatus::Cancelled => stopped(l, false),
        RecordStatus::Failed | RecordStatus::Interrupted => broke_off(st, w),
        // Sent back after its delivery.
        _ if live && goes_on(st) => going(l.pick("干活中", "Working"), String::new()),
        _ if st.lead_stopped => Standing::new(
            At::Finished,
            l.pick("已停止", "Stopped"),
            Tone::Gray,
            l.pick("之前交付的结果不变", "What it had delivered stands").into(),
        ),
        // What it was told after its delivery came to nothing.
        _ if st.run.broke_off() => broke_off(st, w),
        _ => {
            let Some(r) = st.result() else {
                return Standing::new(At::Finished, l.pick("做完了", "Done"), Tone::Green, String::new());
            };
            let said = delivery_opening(&r.d);
            match MergeState::of_delivery(&r.d) {
                Some(MergeState::Merged) => Standing::new(At::Finished, l.pick("已合并", "Merged"), Tone::Green, said),
                None | Some(MergeState::Nothing | MergeState::InPlace) => {
                    Standing::new(At::Finished, l.pick("已交付", "Delivered"), Tone::Green, said)
                }
                Some(_) => Standing::new(At::Resting, l.pick("还没合并", "Not merged"), Tone::Gray, said),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::testkit::ev;
    use serde_json::json;

    /// A Loop that is deleted is named by what it handed out, to a team as to an Agent.
    #[test]
    fn what_a_loop_handed_out_names_it() {
        let goal = |origin: Value| ev("run.queued").actor("lead").data(json!({ "goal": "g", "origin": origin })).0;
        let team = goal(json!({ "kind": "loop", "loop": "l1", "name": "看看 CI" }));
        let agent = ev("user.message").actor("janus").data(json!({ "text": "g", "by": "loop", "byName": "看看 CI" })).0;
        for e in [team, agent] {
            assert_eq!(loop_named(&e).as_deref(), Some("看看 CI"));
        }
        assert_eq!(loop_named(&goal(json!({ "kind": "loop", "loop": "l1" }))), None, "queued before it said so");
    }

    #[test]
    fn a_card_says_what_waits_for_the_person_not_that_it_does() {
        let asked =
            |kind, title: &str| PendingFact { title: title.into(), ..PendingFact::new("k".into(), kind, None, true) };
        let approval = asked(PendingKind::Approval, "「Codex」等你拍板").says("git push origin docs");
        assert_eq!(waits_for(&approval), "git push origin docs");
        let marks = asked(PendingKind::Approval, "x").says("rm `a` **b** [c](d)\necho");
        assert_eq!(waits_for(&marks), "rm `a` **b** [c](d)", "a command to the letter");
        let leads = PendingFact {
            question: "先上哪个地区？\n两个地区的税率不同。".into(),
            ..asked(PendingKind::Question, "负责人等你拍板：先上哪个地区？")
        };
        assert_eq!(waits_for(&leads), "先上哪个地区？");
        assert_eq!(
            waits_for(&asked(PendingKind::Session, "「Codex」这一轮结束，等你回话")),
            "「Codex」这一轮结束，等你回话"
        );
    }
}
