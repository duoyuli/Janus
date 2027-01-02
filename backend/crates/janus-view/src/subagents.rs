//! The agents an agent handed work to by itself (`janus_session::subagents`), each in one line of the
//! conversation where it was handed the work (`SubagentLine`), and, opened, all it did as a conversation of
//! its own (`Pages::subagent_view`): drawn by what draws every conversation, from events that are not on
//! record.

use super::lines::{Line, SentBy, Stage, label};
use super::sessions::{Act, Button, Composer, Mode, member_key};
use super::{Drawn, Fold, Layout, Pages, RecordView, RunState, Words, data, text};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::{clip, duration, joined_zh};
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::json::truthy;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_session::RecordSnapshot;
use janus_session::subagents::{Doing, OnRecord, Whole, end_of, handed_by};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// How much of what one is on, and of its answer, its line shows.
const ON_A_LINE: usize = 160;

janus_base::wire_enum! {
    /// Where a subagent stands.
    pub enum SubagentState {
        Running = "running",
        /// One of its requests waits for an answer.
        Asking = "asking",
        Done = "done",
        Failed = "failed",
        /// Stopped with the turn that started it, or by the agent that did.
        Stopped = "stopped",
        /// Its agent went before it said how this one ended.
        Lost = "lost",
        /// Handed the work, and its agent says nothing more of it.
        Untold = "untold",
    }
}

/// One subagent, in one line.
#[derive(Clone, Debug, Serialize)]
pub struct SubagentLine {
    pub id: String,
    /// 「子 Agent」.
    pub label: String,
    /// What it is called or works on.
    pub name: String,
    pub state: SubagentState,
    /// What it does now, while it is at work; a newer one comes in the conversation's live preview
    /// (`preview::Preview::subagents`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub doing: String,
    /// The conversation whose live preview that is, while it is at work (`ToolLine::preview`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preview: String,
    /// When it began, which its clock counts from, and how long it took, once it ended.
    pub start: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub took: String,
    /// Where it stands in a word, unless it is at work or went well.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<Pill>,
    /// The first line of its answer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// All it did can be read (`Pages::subagent_view`).
    pub opens: bool,
}

/// One as the log has it.
#[derive(Clone, Debug)]
struct Fact {
    seq: i64,
    id: String,
    parent: Option<String>,
    ended: bool,
}

/// The subagents of a record, as its log has them.
#[derive(Clone, Debug, Default)]
pub(super) struct SubagentFold {
    all: Vec<Fact>,
    /// How each that ended did, by the seq it began at.
    ends: std::collections::BTreeMap<i64, Event>,
}

/// Whether the conversation itself handed `e`'s subagent its work; else another subagent did, whose own page
/// shows it.
pub(super) fn first_hand(e: &Event) -> bool {
    e.kind() == EventKind::SubagentSpawned && !truthy(&data(e)["parent"])
}

impl SubagentFold {
    pub(super) fn apply(&mut self, e: &Event) {
        let d = data(e);
        match e.kind() {
            EventKind::SubagentSpawned => self.all.push(Fact {
                seq: e.seq,
                id: text(&d["id"]),
                parent: d["parent"].as_str().map(str::to_owned),
                ended: false,
            }),
            EventKind::SubagentEnded => {
                let id = text(&d["id"]);
                if let Some(f) = self.all.iter_mut().rfind(|f| f.id == id && !f.ended) {
                    f.ended = true;
                    self.ends.insert(f.seq, e.clone());
                }
            }
            _ => {}
        }
    }

    /// The event that began the one the conversation shows for subagent `id`: its own, or that of the one it
    /// works for.
    pub(super) fn shown_at(&self, id: &str) -> Option<i64> {
        let mut at = self.all.iter().rfind(|f| f.id == id)?;
        // No deeper than there are subagents, whatever the log says.
        for _ in 0..self.all.len() {
            let Some(parent) = &at.parent else { break };
            at = self.all.iter().rfind(|f| f.id == *parent)?;
        }
        Some(at.seq)
    }

    /// Whether the one that began at `e` is still at it.
    pub(super) fn at_work(&self, e: &Event, w: &Words) -> bool {
        let d = data(e);
        let here = || w.subagents.as_ref().is_none_or(|at_work| at_work.contains_key(&text(&d["id"])));
        // Sent more work since, its newest line is the one that says so.
        let newest = || self.all.iter().rfind(|f| f.id == text(&d["id"])).is_some_and(|f| f.seq == e.seq);
        !truthy(&d["untold"]) && !self.ends.contains_key(&e.seq) && newest() && here()
    }

    /// Whether the one that began at `e` came back without doing its work.
    pub(super) fn failed(&self, e: &Event) -> bool {
        self.ends.get(&e.seq).is_some_and(|end| data(end)["state"] == "failed")
    }

    /// Whether one that `member` handed work in `subtask`, or in no subtask, is still at it.
    pub(super) fn any_at_work(&self, evs: &[&Event], w: &Words) -> bool {
        evs.iter().any(|e| first_hand(e) && self.at_work(e, w))
    }
}

/// The composer `mode` of a chat whose turn is over while those its agent handed work to go on: the person can stop
/// them.
pub(super) fn still_at_work(mode: &mut Mode, commands: bool, l: Lang) {
    mode.state = l.pick("子 Agent 还在做", "Its subagents are still working").into();
    mode.tone = Tone::Blue;
    let label = match commands {
        true => l.pick("停止子 Agent 和后台命令", "Stop Subagents and Commands"),
        false => l.pick("停止子 Agent", "Stop Subagents"),
    };
    let label = label.into();
    mode.buttons.insert(0, Button { act: Act::Interrupt, label, primary: false, danger: true });
}

/// What one is doing, in a few words; paths relative to `workdir`.
pub(super) fn doing(d: &Doing, workdir: &str, l: Lang) -> String {
    match d {
        Doing::Starting => l.pick("刚开始", "Starting").into(),
        Doing::Thinking => l.pick("正在想", "Thinking").into(),
        Doing::Writing => l.pick("正在写回复", "Writing its answer").into(),
        Doing::Call { tool, title, input, over } => {
            // Parameters as they come in, before the one that says it, are no words.
            let shown = if input.is_empty() || input.starts_with('{') { title } else { input };
            let stage = if *over { Stage::Over } else { Stage::Running };
            let (verb, what, _) = label(tool, shown, title, stage, workdir, l);
            let said = [verb, what].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
            clip(&said, ON_A_LINE)
        }
    }
}

/// An answer as far as it goes on one line: its words one after another, without the fences around a command's output.
fn in_a_line(said: &str) -> String {
    let lines = said.lines().map(str::trim).filter(|s| !s.is_empty() && !s.starts_with("```"));
    clip(&lines.collect::<Vec<_>>().join(" "), ON_A_LINE)
}

/// The line of the subagent that began with `e`.
pub(super) fn line(e: &Event, st: &RunState, asked: &super::asked::AskedFold, w: &Words) -> SubagentLine {
    let (d, l) = (data(e), w.lang);
    let id = text(&d["id"]);
    let end = st.subagents.ends.get(&e.seq).map(data);
    let at_work = st.subagents.at_work(e, w);
    let waits = if at_work { asked.of_subagent(&id, st, w) } else { None };
    let gray = |zh: &str, en: &str| Some(Pill { text: l.pick(zh, en).into(), tone: Tone::Gray });
    let (state, badge) = match end.map(|d| text(&d["state"])).as_deref() {
        Some("completed") => (SubagentState::Done, None),
        Some("failed") => {
            (SubagentState::Failed, Some(Pill { text: l.pick("失败", "Failed").into(), tone: Tone::Red }))
        }
        Some("cancelled") => (SubagentState::Stopped, gray("已停止", "Stopped")),
        Some(_) => (SubagentState::Lost, gray("中断了", "Cut off")),
        None if truthy(&d["untold"]) => (SubagentState::Untold, gray("已派出", "Started")),
        None if waits.is_some() => (SubagentState::Asking, waits),
        None if at_work => (SubagentState::Running, None),
        None => (SubagentState::Lost, gray("中断了", "Cut off")),
    };
    let now = w.subagents.as_ref().and_then(|all| all.get(&id)).filter(|_| state == SubagentState::Running);
    SubagentLine {
        label: l.pick("子 Agent", "Subagent").into(),
        name: clip(&text(&d["name"]), ON_A_LINE),
        state,
        doing: now.map(|n| doing(&n.doing, &st.run.workdir, l)).unwrap_or_default(),
        preview: match &e.subtask {
            _ if !at_work => String::new(),
            Some(t) => super::sessions::subtask_key(t),
            None => member_key(&e.actor),
        },
        start: e.ts,
        took: end.and_then(|d| d["ms"].as_i64()).map(|ms| duration(ms, l)).unwrap_or_default(),
        badge,
        said: end.filter(|_| state != SubagentState::Stopped).map(|d| in_a_line(&text(&d["said"]))).unwrap_or_default(),
        opens: truthy(&d["opens"]),
        id,
    }
}

/// 「求伯君」 as the head of a request's title, or 「求伯君」的子 Agent when one of its asks (`of`, the
/// request's `subagent`), whose name its card says apart.
pub(super) fn titled(by: &str, of: &Value, l: Lang) -> String {
    match (l, of["id"].is_string()) {
        (Lang::Zh, false) => format!("「{by}」"),
        (Lang::Zh, true) => format!("「{by}」的子 Agent "),
        (Lang::En, false) => by.to_string(),
        (Lang::En, true) => format!("{by}’s subagent"),
    }
}

/// Who asks, when it is a subagent of `by`: 「求伯君的子 Agent「查排序」」. `of` is the request's `subagent`.
pub(super) fn asks(by: &str, of: &Value, l: Lang) -> Option<String> {
    of["id"].as_str()?;
    let name = clip(&text(&of["name"]), 60);
    Some(match (l, name.is_empty()) {
        (Lang::Zh, true) => joined_zh(&[by, "的子 Agent"]),
        (Lang::Zh, false) => joined_zh(&[by, &format!("的子 Agent「{name}」")]),
        (Lang::En, true) => format!("A subagent of {by}"),
        (Lang::En, false) => format!("{by}’s subagent “{name}”"),
    })
}

/// A subagent's page before its view: whose it is, as a record's own answer says it
/// (`GET /api/runs/{id}?events=0`).
#[derive(Serialize)]
pub struct SubagentPage {
    run: Value,
    seq: i64,
    live: bool,
}

/// Who handed a subagent its work.
enum By {
    Member(String),
    /// Another subagent, whose name mostly is the work it was given itself.
    Subagent(String),
}

/// What a subagent's page is made from.
struct Subject {
    of: OnRecord,
    by: By,
    snapshot: Value,
    workdir: String,
}

impl Pages {
    /// Subagent `child` of record `id`, as its record has it; `None` when there is none.
    fn subject(&self, id: &str, child: &str) -> Result<Option<Subject>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let evs = self.k.db.events_of_kinds(id, &[EventKind::SubagentSpawned, EventKind::SubagentEnded])?;
        let of = |e: &Event, key: &str| text(&data(e)[key]);
        let Some(spawned) = evs.iter().rfind(|e| e.kind() == EventKind::SubagentSpawned && of(e, "id") == child) else {
            return Ok(None);
        };
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(member) = snapshot.members().iter().find(|m| m.id == spawned.actor) else { return Ok(None) };
        let parent = of(spawned, "parent");
        let by = evs.iter().rfind(|e| e.kind() == EventKind::SubagentSpawned && of(e, "id") == parent);
        let listed = super::list(&row.snapshot["members"]).iter().find(|m| m["id"] == spawned.actor.as_str());
        // The one it works for, under its own name.
        let mut me = listed.cloned().unwrap_or_else(|| json!({}));
        for key in ["employee", "employeeVersion", "duty"] {
            if let Some(m) = me.as_object_mut() {
                m.remove(key);
            }
        }
        (me["id"], me["lead"], me["name"]) = (json!("lead"), json!(true), json!(of(spawned, "name")));
        Ok(Some(Subject {
            by: by.map_or_else(|| By::Member(member.name.clone()), |e| By::Subagent(of(e, "name"))),
            snapshot: json!({ "members": [me] }),
            workdir: of(spawned, "cwd"),
            of: OnRecord {
                agent: member.agent.clone(),
                by: janus_session::calls::Caller::new(member.kind, id),
                ended: end_of(&evs, spawned),
                own: handed_by(&evs, child),
                spawned: spawned.clone(),
            },
        }))
    }

    /// `GET /{id}/subagents/{child}`.
    pub fn subagent(&self, id: &str, child: &str) -> Result<Option<SubagentPage>> {
        let Some(s) = self.subject(id, child)? else { return Ok(None) };
        let run = json!({ "id": child, "kind": "chat", "snapshot": s.snapshot, "workdir": s.workdir });
        Ok(Some(SubagentPage { run, seq: 0, live: false }))
    }

    /// All subagent `child` of record `id` did, laid out as a record's view is: one conversation, which nothing
    /// can be said in. One still at work is as far as it got; one that is over and no longer in memory is read
    /// back from its agent first, and when that fails its page says so and shows what is on record.
    pub async fn subagent_view(
        self: &Arc<Self>,
        id: String,
        child: String,
        lang: Lang,
        layout: Layout,
    ) -> Result<Option<RecordView>> {
        let (pages, of) = (self.clone(), (id.clone(), child.clone()));
        let found = tokio::task::spawn_blocking(move || pages.subject(&of.0, &of.1)).await??;
        let Some(subject) = found else { return Ok(None) };
        let whole = self.sessions.subagent_whole(&id, &subject.of).await;
        let pages = self.clone();
        let view = tokio::task::spawn_blocking(move || pages.draw_subagent(&id, &subject, whole, lang, layout));
        Ok(Some(view.await??))
    }

    fn draw_subagent(
        &self,
        id: &str,
        s: &Subject,
        whole: Result<Whole>,
        lang: Lang,
        layout: Layout,
    ) -> Result<RecordView> {
        let whole = whole.unwrap_or_else(|why| on_record(&s.of, &why, lang));
        let mut words = Words::of(lang, &s.snapshot, self.k.time_zone());
        words.subagents = Some(self.sessions.subagents.at_work(id));
        words.id = id.to_string();
        let mut fold = Fold::default();
        fold.state.run.kind = RecordKind::Solo(SoloKind::Chat);
        fold.state.run.workdir.clone_from(&s.workdir);
        fold.state.run.start = s.of.spawned.ts;
        fold.state.run.status = Some(if whole.running { RecordStatus::Running } else { RecordStatus::Delivered });
        if whole.cut > 0 {
            let n = whole.cut;
            let title = tr!(lang, "前面还有 {n} 条太早的记录没有保留", "{n} earlier entries were not kept");
            fold.apply(&notice(whole.cut as i64, s.of.spawned.ts, &title, "info"));
        }
        for mut e in whole.events {
            // Its own are first-hand here.
            if e.kind() == EventKind::SubagentSpawned
                && let Some(d) = e.data.as_mut()
            {
                d["parent"] = Value::Null;
            }
            fold.apply(&e);
        }
        let mut view = fold.view(whole.running, false, &words, layout.clone());
        view.title = text(&data(&s.of.spawned)["name"]);
        view.page = fold.page(&view, &words, layout.session.as_deref());
        // It is at work in its parent's session: nothing is said to it from here.
        view.live = false;
        view.read_only = true;
        if let Some(lead) = view.sessions.get_mut(&member_key(Actor::Lead.as_str())) {
            lead.composer = Composer::Ended;
            lead.mode.buttons = Vec::<Button>::new();
            lead.mode.enabled = false;
            lead.requests = vec![];
        }
        let line = match (lang, &s.by) {
            (Lang::Zh, By::Member(name)) => joined_zh(&[name, "派给它的"]),
            (Lang::Zh, By::Subagent(name)) => format!("「{name}」派给它的"),
            (Lang::En, By::Member(name)) => format!("From {name}"),
            (Lang::En, By::Subagent(name)) => format!("From “{name}”"),
        };
        let by = SentBy { line, ..SentBy::default() };
        for line in view.lines.values_mut() {
            if let Line::Bubbles { items } = line {
                for b in items {
                    b.by = Some(by.clone());
                }
            }
        }
        Ok(view)
    }

    /// `GET /{id}/subagents/{child}/drawn`, as `drawn`.
    pub async fn subagent_drawn(
        self: &Arc<Self>,
        id: String,
        child: String,
        lang: Lang,
        layout: Layout,
        had: &[i64],
    ) -> Result<Option<Drawn>> {
        let key = layout.session.clone().unwrap_or_default();
        Ok(self.subagent_view(id, child, lang, layout).await?.map(|view| Drawn::of(view, &key, had)))
    }
}

fn notice(seq: i64, ts: i64, title: &str, severity: &str) -> Event {
    let e = ev(EventKind::SessionNotice, Actor::Lead, title).data(json!({ "title": title, "severity": severity }));
    Event { seq, ts, ..e.into_event("", LogOwner::Solo) }
}

/// What there is of one whose agent could not be had to read it back: its task, why, and its answer.
fn on_record(of: &OnRecord, why: &anyhow::Error, l: Lang) -> Whole {
    let d = data(&of.spawned);
    let (began, mut events) = (of.spawned.ts, vec![]);
    let said = |kind: EventKind, text: &str| ev(kind, Actor::Lead, "").data(json!({ "text": text }));
    let prompt = text(&d["prompt"]);
    if !prompt.is_empty() {
        let e = said(EventKind::UserMessage, &prompt).to(Actor::Lead).into_event("", LogOwner::Solo);
        events.push(Event { seq: 1, ts: began, ..e });
    }
    let why = clip(&format!("{why:#}"), 300);
    let title = tr!(
        l,
        "它的过程没有读出来，下面只有它的结果：{why}",
        "What it did could not be read back; only its answer is below: {why}"
    );
    events.push(notice(2, began, &title, "warning"));
    if let Some(end) = &of.ended {
        let answer = text(&data(end)["said"]);
        if !answer.is_empty() {
            let e = said(EventKind::MemberMessage, &answer).into_event("", LogOwner::Solo);
            events.push(Event { seq: 3, ts: end.ts, ..e });
        }
    }
    Whole { events, cut: 0, running: false }
}
