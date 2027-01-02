//! Tidying the digital employees up: what the recruiter suggests (`propose_tidy`), merging people
//! who do the same or archiving someone unused, kept until the person decides on each. Accepting
//! one changes the presets, the projects and the people together, or nothing.

use super::fixed::not_in_a_team;
use super::history::store::keep_version;
use super::history::{Edit, Editor};
use super::{Employee, Face};
use crate::Library;
use crate::clone::{ProjectClone, going_in};
use crate::preset::{Preset, used_in};
use crate::project::Project;
use anyhow::{Context, Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::Change;
use janus_kernel::told::Happened;
use janus_model::who::{MAX_CLONES, One, Seat, Team};
use janus_store::{Db, Setting};
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The most suggestions one set holds.
const MAX_SUGGESTED: usize = 20;

/// One suggestion as the recruiter makes it: one of `merge` and `archive`, and why.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Suggested {
    pub merge: Option<Merge>,
    pub archive: Option<Archive>,
    pub why: String,
}

/// What a suggestion does (`employee_tidy.change`, as JSON).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TidyChange {
    Merge(Merge),
    Archive(Archive),
}

/// Put `into` wherever each of `from` is, and archive them; `duty` is what `into` is for from then
/// on, when it changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    pub from: Vec<String>,
    pub into: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    pub who: String,
}

impl TidyChange {
    /// Those it archives.
    fn leaving(&self) -> &[String] {
        match self {
            TidyChange::Merge(m) => &m.from,
            TidyChange::Archive(a) => std::slice::from_ref(&a.who),
        }
    }

    /// Everyone it names.
    fn people(&self) -> impl Iterator<Item = &String> {
        let into = match self {
            TidyChange::Merge(m) => Some(&m.into),
            TidyChange::Archive(_) => None,
        };
        self.leaving().iter().chain(into)
    }
}

/// A suggestion the person has not decided on yet.
struct Open {
    n: i64,
    change: TidyChange,
    why: String,
    /// The chat it was suggested in.
    chat: String,
}

/// The suggestions as the page lists them (`GET /api/employees/tidy`).
#[derive(Serialize)]
pub struct TidyView {
    /// Above the list; empty when there is nothing to decide.
    pub title: String,
    pub line: String,
    pub suggestions: Vec<SuggestionView>,
}

#[derive(Serialize)]
pub struct SuggestionView {
    pub n: i64,
    /// What it does, in words, and why.
    pub title: String,
    pub why: String,
    /// The button that accepts it.
    pub action: String,
    /// What to ask before it is accepted, saying all it changes; none for one that changes little.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(flatten)]
    pub change: ChangeView,
}

#[derive(Serialize)]
pub struct Confirm {
    pub title: String,
    pub text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeView {
    Merge { from: Vec<Face>, into: Face, duty: Option<String> },
    Archive { who: Face },
}

impl Library {
    /// Check the suggestions a chat with digital employee `me` makes and keep them for the person,
    /// in place of those they had not decided on. What comes back says them in words; an error says
    /// which one is wrong and why, and keeps none.
    pub fn suggest_tidy(
        &self,
        chat: &str,
        me: &str,
        suggested: Vec<Suggested>,
        lang: Lang,
    ) -> std::result::Result<Vec<String>, String> {
        if suggested.is_empty() {
            return Err(lang.pick("suggestions 至少要有一条", "suggestions must hold at least one").into());
        }
        if suggested.len() > MAX_SUGGESTED {
            return Err(tr!(lang, "一次最多 {MAX_SUGGESTED} 条", "At most {MAX_SUGGESTED} at a time"));
        }
        let employees = self.everyone(lang).map_err(|e| e.to_string())?;
        let kept: HashSet<String> = suggested.iter().filter_map(|s| s.merge.as_ref()).map(|m| m.into.clone()).collect();
        let mut leaving = HashSet::new();
        let (mut checked, mut titles) = (vec![], vec![]);
        for (i, s) in suggested.into_iter().enumerate() {
            let n = i + 1;
            let at = |why: String| tr!(lang, "第 {n} 条：{why}", "Suggestion {n}: {why}");
            let mut change = match (s.merge, s.archive) {
                (Some(m), None) => TidyChange::Merge(m),
                (None, Some(a)) => TidyChange::Archive(a),
                _ => return Err(at(lang.pick("merge 和 archive 写一个", "give one of merge and archive").into())),
            };
            let why = s.why.trim().to_string();
            if why.is_empty() {
                return Err(at(lang.pick("why 要说明为什么", "why must say the reason").into()));
            }
            self.check_suggested(&mut change, me, &employees, lang).map_err(at)?;
            for id in change.leaving() {
                let name = name_of(&employees, id);
                if !leaving.insert(id.clone()) {
                    return Err(at(tr!(
                        lang,
                        "「{name}」在这一批里被归档或合并了两次",
                        "“{name}” is archived or merged away twice in this set"
                    )));
                }
                if kept.contains(id) {
                    return Err(at(tr!(
                        lang,
                        "这一批里还要把别人并进「{name}」，不能同时让它走",
                        "“{name}” is also someone others are merged into in this set; it cannot leave too"
                    )));
                }
            }
            titles.push(title(&change, &employees, lang));
            checked.push((change, why));
        }
        self.keep_suggestions(chat, &checked).map_err(|e| e.to_string())?;
        let _ = self.k.changes.send(Change::Employees);
        Ok(titles)
    }

    /// Whether `change` could be accepted now, in words when it could not; a duty that changes
    /// nothing is dropped from it.
    fn check_suggested(
        &self,
        change: &mut TidyChange,
        me: &str,
        employees: &[Employee],
        lang: Lang,
    ) -> std::result::Result<(), String> {
        for id in change.people() {
            let Some(e) = employees.iter().find(|e| e.id == *id) else {
                return Err(tr!(
                    lang,
                    "没有 id 为 {id} 的数字员工，用 list_employees 看看现有的",
                    "No digital employee has the id {id}; list_employees shows who there is"
                ));
            };
            if e.archived() {
                return Err(tr!(lang, "「{}」已经归档了", "“{}” is archived already", e.name));
            }
        }
        if change.leaving().iter().any(|id| id == me) {
            return Err(lang
                .pick("不能把你自己归档或并走", "You cannot suggest archiving or merging away yourself")
                .into());
        }
        if let Some(why) = employees.iter().filter(|e| change.leaving().contains(&e.id)).find_map(|e| e.stays(lang)) {
            return Err(why);
        }
        match change {
            TidyChange::Archive(a) => {
                let p = self.places().map_err(|e| e.to_string())?;
                used_in(&One::Employee(a.who.clone()), &p.presets, &p.projects).map_or(Ok(()), Err)
            }
            TidyChange::Merge(m) => {
                if m.from.is_empty() {
                    return Err(lang.pick("from 至少要有一个人", "from must name at least one").into());
                }
                if m.from.contains(&m.into) {
                    let name = name_of(employees, &m.into);
                    return Err(tr!(lang, "不能把「{name}」并进它自己", "“{name}” cannot be merged into itself"));
                }
                let into = employees.iter().find(|e| e.id == m.into).expect("looked up above");
                m.duty = m.duty.take().map(|d| d.trim().to_string()).filter(|d| !d.is_empty() && *d != into.duty);
                let places = self.places().map_err(|e| e.to_string())?;
                let cannot_lead = self.cannot_lead(&One::Employee(m.into.clone()), lang).map_err(|e| e.to_string())?;
                merged(m, employees, places, cannot_lead, lang).map(drop).map_err(|e| e.to_string())
            }
        }
    }

    fn places(&self) -> Result<Places> {
        Ok(Places { presets: self.presets()?, projects: self.projects()? })
    }

    fn keep_suggestions(&self, chat: &str, suggested: &[(TidyChange, String)]) -> Result<()> {
        let mut conn = self.k.db.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM employee_tidy", [])?;
        for (change, why) in suggested {
            tx.execute(
                "INSERT INTO employee_tidy (change, why, chat, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![serde_json::to_string(change)?, why, chat, now_ms()],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// The suggestions the person has not decided on. One that names someone deleted or archived
    /// since is left out: there is nothing to accept any more. So is one an older Janus kept that
    /// has someone leave who always stays.
    pub fn tidy(&self, lang: Lang) -> Result<TidyView> {
        let employees = self.everyone(lang)?;
        let at_work = |id: &String| employees.iter().any(|e| e.id == *id && !e.archived());
        let stays = |id: &String| employees.iter().any(|e| e.id == *id && e.fixed().is_some());
        let suggestions: Vec<SuggestionView> = open(&self.k.db.conn())?
            .into_iter()
            .filter(|o| o.change.people().all(at_work) && !o.change.leaving().iter().any(stays))
            .map(|o| {
                let face =
                    |id: &String| employees.iter().find(|e| e.id == *id).map(|e| self.face_of(e)).expect("at work");
                SuggestionView {
                    n: o.n,
                    title: title(&o.change, &employees, lang),
                    why: o.why,
                    action: match &o.change {
                        TidyChange::Merge(_) => lang.pick("合并", "Merge"),
                        TidyChange::Archive(_) => lang.pick("归档", "Archive"),
                    }
                    .into(),
                    confirm: match &o.change {
                        TidyChange::Merge(m) => Some(merge_confirm(m, &employees, lang)),
                        TidyChange::Archive(_) => None,
                    },
                    change: match o.change {
                        TidyChange::Merge(m) => ChangeView::Merge {
                            from: m.from.iter().map(face).collect(),
                            into: face(&m.into),
                            duty: m.duty,
                        },
                        TidyChange::Archive(a) => ChangeView::Archive { who: face(&a.who) },
                    },
                }
            })
            .collect();
        let (title, line) = match suggestions.len() {
            0 => Default::default(),
            n => (
                lang.pick("名单可以整理一下", "Your digital employees could be tidied up").to_string(),
                tr!(
                    lang,
                    "招聘顾问看了职责和用量，提了 {n} 条建议。你不点就不会动。",
                    "The recruiter looked at duties and usage. Suggestions: {n}. Nothing changes until you accept one."
                ),
            ),
        };
        Ok(TidyView { title, line, suggestions })
    }

    /// The person accepts suggestion `n`, or turns it down. Accepting does all of it or none: the
    /// presets, the projects and the people are checked and written in one transaction. What was
    /// done, in words; `None` for one turned down.
    pub fn decide_tidy(&self, n: i64, accept: bool, lang: Lang) -> Result<Option<String>> {
        let found = open(&self.k.db.conn())?.into_iter().find(|o| o.n == n);
        // Whom others are merged into may lead or not by its Agent, which is read before the
        // connection is held.
        let cannot_lead = match found {
            Some(Open { change: TidyChange::Merge(m), .. }) if accept => {
                self.cannot_lead(&One::Employee(m.into.clone()), lang)?
            }
            _ => None,
        };
        let mut done = Done::default();
        {
            let _one_at_a_time = self.placing();
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let decided =
                open(&tx)?.into_iter().find(|o| o.n == n).context("这条建议已经处理过了，或者被新的一批替换了")?;
            tx.execute("DELETE FROM employee_tidy WHERE n = ?1", params![n])?;
            if accept {
                done = self.accept_within(&tx, decided, cannot_lead, lang)?;
            }
            tx.commit()?;
        }
        let _ = self.k.changes.send(Change::Employees);
        if done.places_changed {
            let _ = self.k.changes.send(Change::Projects);
        }
        for project in &done.projects {
            self.k.tell(Happened::ProjectSaved(project));
        }
        Ok(accept.then_some(done.text))
    }

    /// Do what the person accepted, in `tx`; what was done.
    fn accept_within(&self, tx: &Transaction<'_>, o: Open, cannot_lead: Option<String>, lang: Lang) -> Result<Done> {
        let now = now_ms();
        let m = match o.change {
            TidyChange::Archive(a) => {
                let name = self.archive_within(tx, &a.who, lang, now)?.name;
                let text = match lang {
                    Lang::Zh => joined_zh(&[&name, "归档了，随时能恢复"]),
                    Lang::En => format!("{name} is archived. Restore it any time."),
                };
                return Ok(Done { text, ..Done::default() });
            }
            TidyChange::Merge(m) => m,
        };
        let employees = self.everyone_within(tx, lang)?;
        let mut into = self.employee_within(tx, &m.into, lang)?;
        if into.archived() {
            bail!("「{}」已归档，先恢复再把别人并进去", into.name);
        }
        let clones = going_in(tx)?;
        let mut places = Places { presets: Db::list_in(tx)?, projects: Db::list_in(tx)? };
        places.projects.extend(clones.iter().map(|c| c.project.clone()));
        let Places { presets, projects } = merged(&m, &employees, places, cannot_lead, lang)?;
        let put = |kind, id: &str, data: serde_json::Value| self.k.db.put_config_in(tx, kind, id, &data, now);
        for p in &presets {
            put(Preset::KIND, &p.id, serde_json::to_value(p)?)?;
        }
        for p in &projects {
            // One still being cloned is written where its clone is, and becomes a project from there.
            match clones.iter().find(|c| c.project.id == p.id) {
                Some(c) => put(
                    ProjectClone::KIND,
                    &p.id,
                    serde_json::to_value(ProjectClone { project: p.clone(), ..c.clone() })?,
                )?,
                None => put(Project::KIND, &p.id, serde_json::to_value(p)?)?,
            }
        }
        if let Some(duty) = m.duty {
            into.duty = duty;
            self.put_within(tx, &into, now)?;
            keep_version(
                tx,
                &self.as_kept(&into),
                &Edit { by: Editor::Proposal { chat: o.chat }, reason: o.why },
                now,
            )?;
        }
        let mut names = vec![];
        for id in &m.from {
            names.push(self.archive_within(tx, id, lang, now)?.name);
        }
        let (names, into) = (names.join(lang.list_sep()), into.name);
        Ok(Done {
            text: match lang {
                Lang::Zh => joined_zh(&["已并进", &into, "，", &names, "归档了，随时能恢复"]),
                Lang::En => format!("Merged into {into}. Archived: {names}. Restore any time."),
            },
            places_changed: !(presets.is_empty() && projects.is_empty()),
            projects: projects
                .into_iter()
                .map(|p| p.id)
                .filter(|id| !clones.iter().any(|c| c.project.id == *id))
                .collect(),
        })
    }
}

/// Where people are put to work: what a merge changes.
struct Places {
    presets: Vec<Preset>,
    projects: Vec<Project>,
}

/// What accepting a suggestion did.
#[derive(Default)]
struct Done {
    text: String,
    /// The projects whose people changed, but those still being cloned.
    projects: Vec<String>,
    /// Whether a project or a preset changed.
    places_changed: bool,
}

/// The presets and projects that change when `m` puts its `into` where each `from` is, as
/// they are then; an error when one of them could no longer work: `into` would lead a team and cannot
/// (`cannot_lead`), would be alone in it, or has no Agent to do what someone with one did.
fn merged(
    m: &Merge,
    employees: &[Employee],
    places: Places,
    cannot_lead: Option<String>,
    lang: Lang,
) -> Result<Places> {
    let find = |id: &String| employees.iter().find(|e| e.id == *id).ok_or_else(|| anyhow!("数字员工 {id} 不存在"));
    let into = find(&m.into)?;
    let from: Vec<&Employee> = m.from.iter().map(find).collect::<Result<_>>()?;
    let leaves = |one: &One| one.employee().is_some_and(|id| m.from.iter().any(|f| f == id));
    let one = One::Employee(m.into.clone());
    let team_of = |team: &Team, place: String| -> Result<Team> {
        let after = replaced(team, &leaves, &one);
        if after.lead != team.lead
            && let Some(why) = &cannot_lead
        {
            bail!("{place}由「{}」带队，换不成「{}」：{why}", name_of(employees, team.lead.id()), into.name);
        }
        if into.chats_alone()
            && !team.has(&one)
            && let Some(why) = not_in_a_team(&[into], lang)
        {
            bail!("{place}里的人换不成「{}」：{why}", into.name);
        }
        if after.seats.len() < 2 {
            bail!("{place}合并后只剩「{}」一个人，先给它换一个成员", into.name);
        }
        Ok(after)
    };
    let mut changed_presets = vec![];
    for mut p in places.presets {
        if !p.seats.iter().any(|s| leaves(&s.who)) {
            continue;
        }
        let team = team_of(&p.team(), format!("团队预设「{}」", p.name))?;
        (p.lead, p.seats) = (team.lead, team.seats);
        changed_presets.push(p);
    }
    let mut changed_projects = vec![];
    for mut p in places.projects {
        if p.keeper.as_ref().is_some_and(leaves) {
            p.keeper = Some(one.clone());
            changed_projects.push(p);
        }
    }
    let used = !(changed_presets.is_empty() && changed_projects.is_empty());
    if used && into.agent.is_empty() && from.iter().any(|e| !e.agent.is_empty()) {
        bail!("「{}」还没有绑定 Agent，接不了别人的活，先给它选一个", into.name);
    }
    Ok(Places { presets: changed_presets, projects: changed_projects })
}

/// `team` with `one` in the place of everyone who `leaves`: one seat, where the first of them was,
/// with their clones together (at most `MAX_CLONES`, one for the lead) and the first of their jobs.
fn replaced(team: &Team, leaves: &impl Fn(&One) -> bool, one: &One) -> Team {
    let lead = if leaves(&team.lead) { one.clone() } else { team.lead.clone() };
    let mut seats: Vec<Seat> = vec![];
    for seat in &team.seats {
        let who = if leaves(&seat.who) { one } else { &seat.who };
        match seats.iter_mut().find(|s| s.who == *who) {
            Some(s) => {
                s.clones = (s.clones + seat.clones).min(MAX_CLONES);
                if s.job.is_empty() {
                    s.job = seat.job.clone();
                }
            }
            None => seats.push(Seat { who: who.clone(), ..seat.clone() }),
        }
    }
    for s in seats.iter_mut().filter(|s| s.who == lead) {
        s.clones = 1;
    }
    Team { lead, seats, preset: team.preset.clone() }
}

/// A suggestion in words: 「把方宁并进顾远」, 「归档江流」.
fn title(change: &TidyChange, employees: &[Employee], lang: Lang) -> String {
    match change {
        TidyChange::Merge(m) => {
            let from: Vec<&str> = m.from.iter().map(|id| name_of(employees, id)).collect();
            let (from, into) = (from.join(lang.list_sep()), name_of(employees, &m.into));
            match lang {
                Lang::Zh => joined_zh(&["把", &from, "并进", into]),
                Lang::En => format!("Merge {from} into {into}"),
            }
        }
        TidyChange::Archive(a) => {
            let name = name_of(employees, &a.who);
            match lang {
                Lang::Zh => joined_zh(&["归档", name]),
                Lang::En => format!("Archive {name}"),
            }
        }
    }
}

/// What merging changes, said before it is done: who takes whose place where, and the duty it writes.
fn merge_confirm(m: &Merge, employees: &[Employee], lang: Lang) -> Confirm {
    let from = m.from.iter().map(|id| name_of(employees, id)).collect::<Vec<_>>().join(lang.list_sep());
    let into = name_of(employees, &m.into);
    let mut text = tr!(
        lang,
        "团队预设、项目和值班里的{from}都换成{into}。{from}归档，随时能恢复。",
        "In team presets, projects and Loops, {into} takes the place of {from}. {from} will be archived; restore any time."
    );
    if let Some(duty) = &m.duty {
        text += "\n\n";
        text += &tr!(lang, "{into}的职责改成：\n{duty}", "The duty of {into} becomes:\n{duty}");
        let now = employees.iter().find(|e| e.id == m.into).map_or("", |e| &e.duty);
        if !now.is_empty() {
            text += "\n\n";
            text += &tr!(lang, "原来是：\n{now}", "It was:\n{now}");
        }
    }
    Confirm { title: tr!(lang, "把{from}并进{into}？", "Merge {from} into {into}?"), text }
}

fn name_of<'a>(employees: &'a [Employee], id: &'a str) -> &'a str {
    employees.iter().find(|e| e.id == id).map_or(id, |e| &e.name)
}

/// The suggestions not decided on, in the order they were made.
fn open(conn: &rusqlite::Connection) -> Result<Vec<Open>> {
    let mut stmt = conn.prepare("SELECT n, change, why, chat FROM employee_tidy ORDER BY n")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)))?;
    rows.map(|r| {
        let (n, change, why, chat) = r?;
        Ok(Open { n, change: serde_json::from_str(&change)?, why, chat })
    })
    .collect()
}

#[cfg(test)]
mod tests;
