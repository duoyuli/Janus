//! The follow-up Janus notes when a consolidation of a team's memory kept the person's corrections
//! as preferences or ways of working (`howto`): whether the team's digital employees should work
//! differently, suggested to the recruiter (招聘顾问), who changes digital employees. Written from a
//! template, without a model; nothing of the steward's settings is read, so it is kept with the
//! steward off too. The person judges it and passes it on, or not.

use super::follow_ups::{GOAL_MAX, TEXT_MAX};
use crate::app::App;
use crate::steward::store::wiki::WikiDb;
use crate::steward::store::wiki::{FollowUp, NotedBy, Standing};
use crate::team::memory::consolidation::Corrections;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use serde_json::{Value, json};

/// The digital employee such a follow-up is suggested to: the default one who designs digital
/// employees and changes the ones there are (`assets/employees/recruiter.md`).
const RECRUITER: &str = "recruiter";

/// How much of the goal what Janus writes of a consolidation may take, in characters: the rest is
/// the follow-up's words and where it came from.
const DETAIL_MAX: usize = GOAL_MAX - TEXT_MAX - 200;
/// How much of one memory's body, and of a run's goal, it gives.
const BODY_MAX: usize = 240;
const GOAL_LINE_MAX: usize = 80;

impl App {
    /// Consolidation `run` was delivered: when it wrote or rewrote preferences or ways of working
    /// (`consolidation_corrections`), note one follow-up for its team, from Janus, with what the
    /// goal goes with written (`corrections_detail`). Once a consolidation: the follow-up keeps
    /// which (`NotedBy::Consolidation`), and one noted from it already is not noted again. One
    /// with the same words as a follow-up the person still has, took back or deleted is not noted
    /// (`note_follow_up`).
    // @project-doc docs/domains/20261123-team_memory.md#consolidation_follow_up
    pub(crate) fn note_consolidation_follow_up(&self, run: &str) -> Result<()> {
        if self.k.db.follow_up_of_consolidation(run)?.is_some() {
            return Ok(());
        }
        let Some(c) = self.consolidation_corrections(run)? else { return Ok(()) };
        let l = self.k.language();
        let titles: Vec<&str> = c.memories.iter().map(|m| m.title.as_str()).collect();
        let (team, n, titles) = (&c.team, titles.len(), titles.join(l.pick("、", ", ")));
        let text = tr!(
            l,
            "看看要不要按「{team}」团队最近的纠正调整数字员工的做法（{n} 条：{titles}）",
            "See whether the {team} team's digital employees should work differently after its recent corrections ({n}: {titles})"
        );
        let f = FollowUp {
            id: new_id("t"),
            text: clip(&text, TEXT_MAX),
            due: None,
            standing: Standing::Open,
            created_at: now_ms(),
            by: NotedBy::Consolidation { consolidation: run.to_string(), detail: corrections_detail(&c, l) },
            team: self.sessions.run_team(run),
            page: None,
            sent: None,
        };
        match self.note_follow_up(&f) {
            // Undone while it was being noted: undoing writes that before it tells, so either
            // this or `consolidation_undone` sees the other.
            Ok(true) if !self.k.db.events_of(run, EventKind::MemoryUndone, 0)?.is_empty() => {
                self.consolidation_undone(run)?
            }
            Ok(true) => self.steward_changed(),
            Ok(false) => {}
            Err(e) => janus_base::config::log(format!("the follow-up of consolidation {run} was not noted: {e}")),
        }
        Ok(())
    }

    /// Consolidation `run` was undone: the follow-up Janus noted from it goes for good, while it
    /// is open and not out (never passed on, or its chat was cancelled or failed), so a later
    /// consolidation that keeps the same may note it again.
    pub(crate) fn consolidation_undone(&self, run: &str) -> Result<()> {
        if let Some(f) = self.k.db.follow_up_of_consolidation(run)?
            && !self.follow_up_out(&f)?
            && self.k.db.drop_open_follow_up(&f.id)?
        {
            self.steward_changed();
        }
        Ok(())
    }

    /// Whom a follow-up noted by Janus from a consolidation is suggested to, for its row: the
    /// recruiter while it is there with an Agent to run on, as a chat in a folder of its own.
    pub(super) fn suggested_for(&self, by: &NotedBy, l: Lang) -> Option<Value> {
        let NotedBy::Consolidation { .. } = by else { return None };
        let e = self
            .k
            .db
            .get::<janus_library::employee::Employee>(RECRUITER)
            .ok()
            .flatten()
            .filter(|e| !e.agent.is_empty())?;
        let name = &e.name;
        Some(json!({ "employee": e.id, "name": name, "label": tr!(l, "交给 {name}", "Pass to {name}") }))
    }
}

/// What the goal of a consolidation's follow-up goes with, for the recruiter to read: the memories
/// it kept of the person's corrections, as it left them; the team's digital employees; what the
/// person said in the runs it was told of and to whom; and what is asked. Data, not how to do it:
/// the recruiter's own instructions say how it changes digital employees. At most `DETAIL_MAX`
/// characters: the memories first, then the person's words while they fit; what is asked always.
fn corrections_detail(c: &Corrections, l: Lang) -> String {
    let team = &c.team;
    let ask = tr!(
        l,
        "\n\n请看看相关数字员工的指令要不要按这些纠正调整：要改的，说明改哪位、改什么、为什么，提议给用户，由用户确认后再保存；不用改的，说明理由。",
        "\n\nPlease see whether the instructions of the digital employees concerned should change after these corrections: for each one that should, say whose, what and why, and propose it to the person, who confirms before it is saved; if none should, say why."
    );
    let mut left = DETAIL_MAX.saturating_sub(ask.chars().count());
    let mut out = String::new();
    let mut put = |out: &mut String, s: &str| {
        let n = s.chars().count();
        let fits = n <= left;
        if fits {
            out.push_str(s);
            left -= n;
        }
        fits
    };
    put(
        &mut out,
        &tr!(
            l,
            "「{team}」团队整理团队记忆时，按用户的要求和纠正新写或改写了这些记忆：",
            "Consolidating the {team} team's memory, its lead wrote or rewrote these memories after what the person asked for and corrected:"
        ),
    );
    for (i, m) in c.memories.iter().enumerate() {
        let kind = crate::team::memory::kind_label(m.kind, l);
        let (n, title, hook, body) = (i + 1, &m.title, &m.hook, clip(m.body.trim(), BODY_MAX));
        let line = tr!(l, "\n{n}.［{kind}］{title}：{hook}\n   {body}", "\n{n}. [{kind}] {title}: {hook}\n   {body}");
        if !put(&mut out, &line) {
            let more = c.memories.len() - i;
            put(&mut out, &tr!(l, "\n……还有 {more} 条", "\n…and {more} more"));
            break;
        }
    }
    if !c.employees.is_empty() {
        let names: Vec<String> = c
            .employees
            .iter()
            .map(|(name, lead)| if *lead { tr!(l, "{name}（负责人）", "{name} (lead)") } else { name.clone() })
            .collect();
        put(
            &mut out,
            &tr!(
                l,
                "\n\n这个团队的数字员工：{}",
                "\n\nThe team's digital employees: {}",
                names.join(l.pick("、", ", "))
            ),
        );
    }
    if !c.runs.is_empty()
        && put(&mut out, l.pick("\n\n用户在这些任务里说的话：", "\n\nWhat the person said in these runs:"))
    {
        'runs: for r in &c.runs {
            let (id, goal) = (&r.id, clip(r.goal.trim(), GOAL_LINE_MAX));
            if !put(&mut out, &tr!(l, "\n- 任务 {id}「{goal}」", "\n- Run {id} \"{goal}\"")) {
                break;
            }
            for s in &r.said {
                let (who, text) = (s.label(l), &s.text);
                if !put(&mut out, &tr!(l, "\n  · {who}：{text}", "\n  · {who}: {text}")) {
                    break 'runs;
                }
            }
        }
    }
    out.push_str(&ask);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::memory::consolidation::CorrectedIn;
    use crate::team::memory::said::{Said, SaidTo, Speaker};
    use crate::team::memory::store::{Memory, MemoryKind};

    fn memory(title: &str, kind: MemoryKind, body: &str) -> Memory {
        Memory {
            id: "m".into(),
            team: "ws".into(),
            kind,
            title: title.into(),
            hook: "一句话".into(),
            body: body.into(),
            refs: vec![],
            external: false,
            basis: Default::default(),
            record_id: None,
            who: janus_model::record::Actor::Lead,
            author: String::new(),
            created_at: 0,
            updated_at: 0,
            record_title: None,
            record_status: None,
        }
    }

    fn corrections(memories: Vec<Memory>, said: usize) -> Corrections {
        let to = Some(SaidTo { name: "张小龙".into(), lead: false, subtask: Some("T2".into()) });
        Corrections {
            team: "官网".into(),
            memories,
            runs: vec![CorrectedIn {
                id: "r1".into(),
                goal: "改版首页".into(),
                said: (0..said)
                    .map(|i| Said { who: Speaker::Person, to: to.clone(), text: format!("先给我看计划 {i}") })
                    .collect(),
            }],
            employees: vec![("李雷".into(), true), ("张小龙".into(), false)],
        }
    }

    /// What the goal goes with: the memories, the team's employees, the person's words and to
    /// whom, from which run, and what is asked, with no tool named.
    #[test]
    fn a_consolidations_follow_up_says_what_it_kept_and_who_was_told() {
        let c =
            corrections(vec![memory("先给计划再动手", MemoryKind::Preference, "动手之前先列计划，等用户确认。")], 1);
        let d = corrections_detail(&c, Lang::Zh);
        assert!(d.starts_with("「官网」团队整理团队记忆时"), "{d}");
        assert!(d.contains("\n1.［偏好］先给计划再动手：一句话\n   动手之前先列计划，等用户确认。"), "{d}");
        assert!(d.contains("这个团队的数字员工：李雷（负责人）、张小龙"), "{d}");
        assert!(d.contains("\n- 任务 r1「改版首页」\n  · 用户对 张小龙（子任务 T2）说：先给我看计划 0"), "{d}");
        assert!(
            d.ends_with("不用改的，说明理由。") && !d.contains("propose_employees") && !d.contains("list_employees"),
            "{d}"
        );
        let en = corrections_detail(&c, Lang::En);
        assert!(
            en.contains("1. [Preference] 先给计划再动手") && en.contains("· The person said to 张小龙 (subtask T2)"),
            "{en}"
        );
    }

    /// However much was said, it fits the goal, and what is asked is always there.
    #[test]
    fn a_consolidations_follow_up_fits_the_goal() {
        let long = "很长的正文".repeat(200);
        let many = (0..20).map(|i| memory(&format!("偏好 {i}"), MemoryKind::Preference, &long)).collect();
        let d = corrections_detail(&corrections(many, 200), Lang::Zh);
        assert!(d.chars().count() <= DETAIL_MAX, "{}", d.chars().count());
        assert!(d.contains("……还有 ") && d.ends_with("不用改的，说明理由。"), "{d}");
    }
}
