//! Follow-ups: what the steward finds the person has to follow up (a promise, someone waiting,
//! a deadline), noted with the team it is for when it recognizes one. The person ticks one off,
//! or passes it to a team in one step: the goal is shown to them first, written by Janus from the
//! follow-up, and goes as a goal run of that team (`Origin::Steward`; again only once that run
//! stopped or failed), whose state the follow-up then shows.
// @project-doc docs/domains/20261202-steward.md#follow_ups

use super::TeamAccess;
use crate::db::{FollowUp, LogKind};
use crate::lang::{Lang, tr};
use crate::orchestrator::{App, Origin};
use crate::run_view::{goal_title, row_label};
use crate::status::RunStatus;
use crate::text::Clock;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// The longest follow-up, and the longest goal the person may send.
const TEXT_MAX: usize = 300;
const GOAL_MAX: usize = 2000;
const DAY_MS: i64 = 24 * 3600 * 1000;

impl App {
    /// The `add_follow_up` tool: `text`, `due` (Janus's time zone), the `team` it is for (a team
    /// the person lets the steward see) and the wiki `page` it is about, both optional.
    pub(super) fn add_follow_up(&self, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let text = s("text");
        if text.is_empty() {
            bail!("text 要写");
        }
        // One follow-up a thing: the same words as one still open are not noted again.
        let same = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        if let Some(f) =
            self.db.follow_ups(now_ms())?.iter().find(|f| f.done_at.is_none() && same(&f.text) == same(&text))
        {
            bail!("已经记着这一条了：「{}」，不用再记", f.text);
        }
        let due = match s("due").as_str() {
            "" => None,
            raw => Some(super::tools::due_ms(raw, &self.time_zone())?),
        };
        let team = match s("team").as_str() {
            "" => None,
            name => {
                let settings = self.steward_settings()?;
                let (w, _) = self
                    .steward_teams(&settings)?
                    .into_iter()
                    .find(|(w, _)| w.id == name || w.name == name)
                    .context("没有这个团队：只能写用户允许你看的团队，认不出就不写")?;
                Some(w.id)
            }
        };
        // The page by its title, when there is one by that name.
        let page = Some(s("page"))
            .filter(|p| !p.is_empty())
            .map(|p| self.wiki().resolve(&p).map(|n| super::wiki::store::title(&n).to_string()).unwrap_or(p));
        let f = FollowUp {
            id: new_id("t"),
            text: crate::text::clip(&text, TEXT_MAX),
            due,
            done_at: None,
            created_at: now_ms(),
            team,
            page,
            run: None,
        };
        self.db.put_follow_up(&f)?;
        super::tools::log(self, LogKind::FollowUp, json!({ "followUp": f.id, "text": f.text }))?;
        Ok(tr!(
            l,
            "已记进跟进：用户能看到，可以一键派给团队，也能撤回。",
            "Noted as a follow-up: the person sees it, may pass it to a team in one step, or take it back."
        ))
    }

    /// The follow-ups still open, for a brief's prompt: what is noted already is not noted again.
    pub(super) fn open_follow_ups_text(&self, l: Lang) -> Result<String> {
        let open: Vec<String> = self
            .db
            .follow_ups(now_ms())?
            .iter()
            .filter(|f| f.done_at.is_none())
            .map(|f| format!("- {}", f.text))
            .collect();
        if open.is_empty() {
            return Ok(String::new());
        }
        Ok(tr!(
            l,
            "\n\n已经记着、还没做完的跟进（不要重复记）：\n{}",
            "\n\nFollow-ups noted and still open (do not note them again):\n{}",
            open.join("\n")
        ))
    }

    /// The teams the steward may name in a follow-up, for its prompt: a line each.
    pub(super) fn follow_up_teams(&self, l: Lang) -> Result<String> {
        let settings = self.steward_settings()?;
        let teams = self.steward_teams(&settings)?;
        if teams.is_empty() {
            return Ok(String::new());
        }
        let lines: Vec<String> = teams
            .iter()
            .map(|(w, _)| {
                let brief = crate::text::one_line(w.brief.trim(), 80);
                if brief.is_empty() { format!("- {}", w.name) } else { format!("- {}：{brief}", w.name) }
            })
            .collect();
        Ok(tr!(
            l,
            "\n\n用户的团队（跟进是哪个团队的事，就在 add_follow_up 的 team 里写它的名字）：\n{}",
            "\n\nThe person's teams (when a follow-up is one team's business, name it in add_follow_up's `team`):\n{}",
            lines.join("\n")
        ))
    }

    /// Tick follow-up `id` off (`done: true`) or bring it back; with no body, drop it.
    pub fn edit_follow_up(&self, id: &str, body: Option<&Value>) -> Result<Value> {
        let mut f = self.db.follow_up(id)?.context("没有这条跟进")?;
        match body {
            None => self.db.drop_follow_up(id)?,
            Some(b) => {
                f.done_at = b["done"].as_bool().unwrap_or(true).then(now_ms);
                self.db.put_follow_up(&f)?;
            }
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person passes follow-up `id` to team `workspace` with `goal` (the one they were shown,
    /// maybe edited): a goal run of that team, once.
    pub fn send_follow_up(&self, id: &str, body: &Value) -> Result<Value> {
        let _one = self.steward.delegating.lock().unwrap();
        let f = self.db.follow_up(id)?.context("没有这条跟进")?;
        if f.done_at.is_some() {
            bail!("这条跟进已经完成了");
        }
        if self.follow_up_out(&f)? {
            bail!("这条跟进已经派出去了");
        }
        let ws = self.workspace(body["workspace"].as_str().unwrap_or_default()).context("没有这个团队")?;
        let goal = body["goal"].as_str().map(str::trim).unwrap_or_default();
        if goal.is_empty() {
            bail!("目标是空的");
        }
        if goal.chars().count() > GOAL_MAX {
            bail!("目标最多 {GOAL_MAX} 字");
        }
        // Sent again after its run stopped or failed: a key of its own, after that run.
        let key = match &f.run {
            None => format!("follow-up:{}", f.id),
            Some(was) => format!("follow-up:{}:{was}", f.id),
        };
        if self.db.dispatched(&ws.id, &key)?.is_some() {
            bail!("这条跟进已经派给这个团队了");
        }
        let run = self.enqueue_now(&ws.id, goal, &[], Origin::Steward { key })?;
        if !self.db.follow_up_sent(&f.id, &run, f.run.as_deref())? {
            bail!("这条跟进已经派出去了");
        }
        let mut sent = self.db.follow_up(&f.id)?.context("这条跟进刚被删了")?;
        sent.team = Some(ws.id.clone());
        self.db.put_follow_up(&sent)?;
        super::tools::log_by(
            self,
            LogKind::Delegated,
            json!({ "followUp": f.id, "run": run, "team": ws.name, "goal": goal_title(goal) }),
            None,
        )?;
        self.steward_changed();
        Ok(json!({ "run": run }))
    }

    /// Whether follow-up `f` is out with a team: its run is there and did not stop or fail. One
    /// whose run stopped, failed or was deleted can go again.
    pub(super) fn follow_up_out(&self, f: &FollowUp) -> Result<bool> {
        let Some(run) = &f.run else { return Ok(false) };
        Ok(self.db.run(run)?.is_some_and(|r| !matches!(r.status, RunStatus::Cancelled | RunStatus::Failed)))
    }

    /// The goal a follow-up would go with, for the person to read before it goes: what to do, by
    /// when, what the wiki says of what it is about, and where it came from.
    fn follow_up_goal(&self, f: &FollowUp, c: &Clock, l: Lang) -> String {
        let mut goal = f.text.clone();
        if let Some(due) = f.due {
            goal.push_str(&tr!(l, "\n\n截止：{}", "\n\nDue: {}", c.date_time(due, l)));
        }
        let store = self.wiki();
        let page = f
            .page
            .as_deref()
            .and_then(|p| store.resolve(p))
            .and_then(|n| store.read(&n).ok().flatten())
            .filter(|p| !p.parsed.private);
        if let Some(p) = page.filter(|p| !p.parsed.summary_text.is_empty()) {
            goal.push_str(&tr!(
                l,
                "\n\n背景（{}）：{}",
                "\n\nBackground ({}): {}",
                super::wiki::store::title(&p.name),
                crate::text::clip(&p.parsed.summary_text, 400)
            ));
        }
        goal.push_str(&tr!(
            l,
            "\n\n这件事是用户的管家从用户的信息里整理出的跟进，用户确认后派来。拿不准的地方问用户。",
            "\n\nThe person's steward found this follow-up in their information; the person sent it. Ask the person when unsure."
        ));
        goal
    }

    /// The follow-ups on the conversation's page: open ones and those done in the last day, each
    /// with the team it is for, the goal it would go with, and the run it went to.
    pub(super) fn follow_up_rows(&self, c: &Clock, l: Lang) -> Result<Vec<Value>> {
        let now = c.now;
        let workspaces = self.workspaces()?;
        let settings = self.steward_settings()?;
        self.db
            .follow_ups(now - DAY_MS)?
            .iter()
            .map(|f| {
                let team = f.team.as_deref().and_then(|t| workspaces.iter().find(|w| w.id == t));
                let run = match &f.run {
                    Some(r) => self.db.run(r)?.map(|row| json!({ "id": r, "line": row_label(&row, l).text })),
                    None => None,
                };
                Ok(json!({
                    "id": f.id,
                    "text": f.text,
                    "done": f.done_at.is_some(),
                    "due": f.due.map(|d| c.date_time(d, l)),
                    "overdue": f.done_at.is_none() && f.due.is_some_and(|d| d < now),
                    "page": f.page,
                    // The team it is for, while the person lets the steward see it.
                    "team": team.filter(|w| settings.team(&w.id) != TeamAccess::Off).map(|w| json!({ "id": w.id, "name": w.name })),
                    "run": run,
                    // Not done and not out with a team: never sent, or its run stopped or failed.
                    "sendable": f.done_at.is_none() && !self.follow_up_out(f)?,
                    "goal": self.follow_up_goal(f, c, l),
                }))
            })
            .collect()
    }

    /// The follow-ups a brief lists as ready to go: open, not sent, with the team they are for.
    pub(super) fn sendable_follow_ups(&self, c: &Clock, l: Lang) -> Result<Vec<Value>> {
        Ok(self.follow_up_rows(c, l)?.into_iter().filter(|f| f["sendable"] == true && !f["team"].is_null()).collect())
    }

    /// The teams a follow-up can go to: every workspace, as the person sends it themselves.
    pub(super) fn follow_up_targets(&self) -> Result<Vec<Value>> {
        Ok(self.workspaces()?.iter().map(|w| json!({ "id": w.id, "name": w.name })).collect())
    }
}
