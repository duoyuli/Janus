//! How much of its account's quota an Agent says is used, and when each window resets: what its
//! runtime reports over ACP (`quota/status`, `quota/status_update`), for the kinds whose runtime
//! does (`Profile::plan_pool`). Janus keeps the last report of each Agent and never estimates.

use crate::Agents;
use crate::kinds::AgentKind;
use anyhow::Result;
use janus_base::text::Clock;
use janus_base::util::now_ms;
use janus_store::{ConfigKind, Setting};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// What an Agent said last of its account's quota (`configs` kind `agent_quota`), until its account
/// may be another one.
// @project-doc docs/interfaces/20261213-usage.md#quota_left
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentQuota {
    /// The Agent.
    pub id: String,
    /// When it reported `windows`.
    pub read_at: i64,
    /// The account's own first, then those of single models; empty before the first report.
    pub windows: Vec<QuotaWindow>,
    /// The last turn it refused for want of quota, when it said until when.
    pub refused: Option<Refused>,
}

/// One window of a quota as it was reported.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    /// What it limits, by the runtime's name for it (a model); none for the whole account.
    pub of: Option<String>,
    /// What the runtime calls it, to tell two of one length apart.
    pub label: String,
    /// How long it is.
    pub minutes: i64,
    /// Whole percents, rounded down: 100 is all of it.
    pub used: Option<u32>,
    pub resets_at: Option<i64>,
    pub state: Option<WindowState>,
}

janus_base::wire_enum! {
    /// Where a window stands, as the runtime says (`status` of a meter).
    pub enum WindowState {
        Ok = "ok",
        Warning = "warning",
        Exceeded = "exceeded",
    }
}

/// The percent used from which a window is almost used up, where the runtime does not say.
const LOW: u32 = 90;

/// A turn an Agent refused at `at` for want of quota: it can be tried again at `resets_at`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    pub at: i64,
    pub resets_at: i64,
}

/// An Agent's report with the moment it is read at, for `view::shown`.
pub struct Standing {
    pub quota: AgentQuota,
    pub clock: Clock,
}

impl AgentQuota {
    /// Whether the account that ran out at `at` has quota again by `now`, going by the last reset
    /// it told of: one it gave as it refused, or that of a window of its own used up. The Agent was
    /// not used since, or it would have answered. Not known when it told of none.
    pub fn reset_since(&self, at: i64, now: i64) -> bool {
        let own = self.windows.iter().filter(|w| w.of.is_none() && w.standing() == WindowState::Exceeded);
        let resets = own.map(|w| w.ends(self.read_at)).chain(self.refused.map(|r| r.resets_at));
        resets.max().is_some_and(|last| at < last && last <= now)
    }
}

impl Setting for AgentQuota {
    const KIND: ConfigKind = ConfigKind::AgentQuota;
    fn id(&self) -> &str {
        &self.id
    }
}

impl QuotaWindow {
    /// The window reported at `read_at` is over at `now`: what was used of it says nothing of the
    /// new one. Without a reset time it is once it can only have reset.
    pub fn over(&self, read_at: i64, now: i64) -> bool {
        self.ends(read_at) <= now
    }

    /// When the window reported at `read_at` is over at the latest.
    pub fn ends(&self, read_at: i64) -> i64 {
        self.resets_at.unwrap_or(read_at.saturating_add(self.minutes.saturating_mul(60_000)))
    }

    /// Where it stands: as the runtime says, else by how much of it is used (Codex says no more).
    pub fn standing(&self) -> WindowState {
        match (self.state, self.used) {
            (Some(WindowState::Exceeded), _) | (_, Some(100..)) => WindowState::Exceeded,
            (Some(state), _) => state,
            (None, Some(LOW..)) => WindowState::Warning,
            (None, _) => WindowState::Ok,
        }
    }
}

/// The windows a report (`QuotaStatusResponse`) tells of, those of pool `plan` as the account's own.
/// None when it does not have the shape, which is unstable: then it says nothing. A part of it that
/// does not is left out, and so is what has no window or no use to tell (credits, spend limits).
fn windows(report: &Value, plan: &str) -> Option<Vec<QuotaWindow>> {
    let mut found = vec![];
    for pool in report["pools"].as_array()? {
        let Some(id) = pool["poolId"].as_str() else { continue };
        let name = pool["label"].as_str().unwrap_or(id);
        for meter in pool["meters"].as_array().into_iter().flatten() {
            let Some(minutes) = meter["window"].as_str().and_then(minutes) else { continue };
            let used = meter["usedPercent"].as_f64().filter(|p| p.is_finite() && *p >= 0.0);
            let state = meter["status"].as_str().and_then(WindowState::parse);
            if used.is_none() && state.is_none() {
                continue;
            }
            // Claude Code calls a model's weekly pool 「Opus weekly」, and its window says that.
            let of = (id != plan).then(|| name.strip_suffix(" weekly").filter(|_| minutes == WEEK).unwrap_or(name));
            found.push(QuotaWindow {
                of: of.map(|of| janus_base::text::clip(of, 60)),
                label: janus_base::text::clip(meter["label"].as_str().unwrap_or_default(), 60),
                minutes,
                used: used.map(|p| p as u32),
                resets_at: moment(&meter["resetsAt"]),
                state,
            });
        }
    }
    found.sort_by_key(|w| w.of.is_some());
    Some(found)
}

pub(super) const DAY: i64 = 24 * 60;
pub(super) const WEEK: i64 = 7 * DAY;

/// The minutes of an ISO 8601 duration of a fixed length (`PT5H`, `P7D`); none for one of months.
fn minutes(iso: &str) -> Option<i64> {
    let span: jiff::Span = iso.parse().ok()?;
    if span.get_years() != 0 || span.get_months() != 0 {
        return None;
    }
    let minutes = i64::from(span.get_weeks()) * WEEK
        + i64::from(span.get_days()) * DAY
        + i64::from(span.get_hours()) * 60
        + span.get_minutes();
    (minutes > 0).then_some(minutes)
}

/// A moment written with its offset (RFC 3339), in milliseconds.
fn moment(v: &Value) -> Option<i64> {
    Some(v.as_str()?.parse::<jiff::Timestamp>().ok()?.as_millisecond())
}

/// Which account each Agent is on, as a number that moves on when it may be another one: what a
/// session of the one before still reports is not this one's.
#[derive(Default)]
pub(crate) struct Accounts(Mutex<HashMap<String, u64>>);

/// Takes what one process of an Agent reports of its quota.
pub struct QuotaReporter {
    agents: Arc<Agents>,
    id: String,
    /// The pool of the account's own windows (`Profile::plan_pool`).
    plan: &'static str,
    /// The Agent's account as the process started (`Accounts`).
    account: u64,
    /// The process declared that it reports (`agentCapabilities.quota`).
    declared: AtomicBool,
}

impl std::fmt::Debug for QuotaReporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "QuotaReporter({})", self.id)
    }
}

impl QuotaReporter {
    /// The process started, with these `agentCapabilities`: whether it reports its quota.
    pub fn declares(&self, capabilities: &Value) -> bool {
        let does = capabilities["quota"].is_object();
        self.declared.store(does, Ordering::Relaxed);
        does
    }

    /// The process reported `report`. One with no window says nothing: Claude Code has none before
    /// its first session, and an account without a subscription none at all.
    pub fn said(&self, report: &Value) {
        let Some(windows) = windows(report, self.plan).filter(|w| !w.is_empty()) else { return };
        self.keep(|q| {
            let moved = q.windows != windows;
            (q.windows, q.read_at) = (windows, now_ms());
            moved
        });
    }

    /// The process refused a turn for want of quota (ACP's -32003), with `data`, which may say until
    /// when.
    pub fn refused(&self, data: &Value) {
        let refused = moment(&data["resetsAt"]).map(|resets_at| Refused { at: now_ms(), resets_at });
        // The record it happened in says so itself.
        self.keep(|q| {
            q.refused = refused;
            false
        });
    }

    /// Change what is kept of the Agent, if it is still on this account; `f` says whether the app
    /// should read it again.
    fn keep(&self, f: impl FnOnce(&mut AgentQuota) -> bool) {
        if !self.declared.load(Ordering::Relaxed) {
            return;
        }
        let kept = self.agents.keep_quota(&self.id, Some(self.account), f);
        janus_base::config::logged(kept, "keeping what an Agent reports of its quota");
    }
}

impl Agents {
    /// Who takes what a process of Agent `id` about to start reports of its quota; none for a kind
    /// whose runtime does not.
    pub fn quota_reporter(self: &Arc<Self>, id: &str, kind: AgentKind) -> Option<Arc<QuotaReporter>> {
        let account = self.accounts.0.lock().unwrap().get(id).copied().unwrap_or_default();
        Some(Arc::new(QuotaReporter {
            agents: self.clone(),
            id: id.to_string(),
            plan: kind.profile().plan_pool?,
            account,
            declared: AtomicBool::new(false),
        }))
    }

    /// Agent `id` may be on another account from now on: what was reported of the one before goes.
    pub fn forget_quota(&self, id: &str) -> Result<()> {
        let mut accounts = self.accounts.0.lock().unwrap();
        *accounts.entry(id.to_string()).or_default() += 1;
        self.k.db.delete_config(ConfigKind::AgentQuota, id)
    }

    /// Agent `id` has quota again: a turn it refused before `before` says nothing any more.
    pub(super) fn drop_refusal(&self, id: &str, before: i64) -> Result<()> {
        if !self.k.db.get::<AgentQuota>(id)?.is_some_and(|q| q.refused.is_some_and(|r| r.at < before)) {
            return Ok(());
        }
        self.keep_quota(id, None, |q| {
            q.refused = q.refused.filter(|r| r.at >= before);
            false
        })
    }

    /// Change what is kept of Agent `id`'s quota under the lock its account changes under, unless it
    /// is on another one than `account`; the app hears when `f` says so.
    fn keep_quota(&self, id: &str, account: Option<u64>, f: impl FnOnce(&mut AgentQuota) -> bool) -> Result<()> {
        let tell = {
            let accounts = self.accounts.0.lock().unwrap();
            if account.is_some_and(|a| a != accounts.get(id).copied().unwrap_or_default()) {
                return Ok(());
            }
            let kept = self.k.db.get::<AgentQuota>(id)?;
            let mut q =
                kept.unwrap_or_else(|| AgentQuota { id: id.to_string(), read_at: 0, windows: vec![], refused: None });
            let tell = f(&mut q);
            self.k.db.put(&q, now_ms())?;
            tell
        };
        if tell {
            let _ = self.k.changes.send(janus_kernel::Change::Agents(id.to_string()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::view::{resets_line, shown};
    use crate::testkit::{agents, test_agent};
    use janus_base::lang::Lang;
    use janus_base::testkit::{input, scratch};
    use jiff::tz::TimeZone;
    use serde_json::json;

    /// 2026-12-23 14:02 in Shanghai.
    const NOW: i64 = 1_798_005_720_000;
    const HOUR: i64 = 3_600_000;

    fn iso(ms: i64) -> String {
        jiff::Timestamp::from_millisecond(ms).unwrap().to_string()
    }

    /// What claude-agent-acp 0.119.2 answers with a subscription (`dist/quota-status.js`).
    fn claude() -> Value {
        json!({ "pools": [
            { "poolId": "plan", "label": "Plan usage", "url": "https://claude.ai/settings/usage", "state": "available", "meters": [
                { "meterId": "five_hour", "label": "5-hour limit", "usedPercent": 37.9, "window": "PT5H", "resetsAt": iso(NOW + 4 * HOUR), "status": "ok" },
                { "meterId": "seven_day", "label": "Weekly limit", "usedPercent": 91.2, "window": "P7D", "resetsAt": iso(NOW + 48 * HOUR), "status": "warning" },
            ] },
            { "poolId": "seven_day_opus", "label": "Opus weekly", "state": "exhausted", "meters": [
                { "meterId": "seven_day", "label": "Weekly limit", "usedPercent": 100, "window": "P7D", "resetsAt": iso(NOW + 48 * HOUR), "status": "exceeded" },
            ] },
            { "poolId": "extra_usage", "label": "Extra usage", "state": "available", "meters": [
                { "meterId": "monthly_cap", "label": "Monthly spend limit", "usedPercent": 12.4, "used": 12.4, "limit": 100, "unit": "USD" },
            ] },
        ] })
    }

    /// What codex-acp 2.17.0 answers with a ChatGPT account (`quotaSnapshot` in `dist/index.js`).
    fn codex() -> Value {
        json!({ "pools": [
            { "poolId": "a-model", "label": "A-Model", "meters": [
                { "meterId": "primary", "label": "5h limit", "usedPercent": 0, "window": "PT5H", "resetsAt": iso(NOW + HOUR) },
            ] },
            { "poolId": "codex", "state": "available", "meters": [
                { "meterId": "primary", "label": "5h limit", "usedPercent": 12, "window": "PT5H", "resetsAt": iso(NOW + HOUR) },
                { "meterId": "secondary", "label": "Weekly limit", "usedPercent": 3, "window": "P7D" },
            ] },
            { "poolId": "credits", "label": "Credits", "state": "available", "meters": [
                { "meterId": "balance", "unit": "credits", "remaining": 5 },
                { "meterId": "spend_cap", "label": "Monthly spend limit", "window": "P1M", "unit": "USD", "used": 1, "limit": 2 },
            ] },
        ] })
    }

    /// `report` of a kind whose own pool is `plan`, read at `NOW` and shown at `now`: each window in
    /// one line, then the note.
    fn lines(report: &Value, plan: &str, now: i64, l: Lang) -> Vec<String> {
        let windows = windows(report, plan).unwrap_or_default();
        let quota = AgentQuota { id: "a".into(), read_at: NOW, windows, refused: None };
        let clock = Clock { now, zone: TimeZone::get("Asia/Shanghai").unwrap() };
        let Some(s) = shown(&Standing { quota, clock }, l) else { return vec![] };
        let line = |w: &crate::quota::view::Line| format!("{} | {} | {} | {:?}", w.name, w.used, w.resets, w.tone);
        s.windows.iter().map(line).chain([s.note]).collect()
    }

    /// Almost used up is what the runtime says; by the percent, only where it says nothing.
    #[test]
    fn a_window_is_short_by_the_runtime_or_from_ninety_percent() {
        let window = |used, state| QuotaWindow {
            of: None,
            label: String::new(),
            minutes: 300,
            used,
            resets_at: Some(NOW + HOUR),
            state,
        };
        let stands = |used, state| window(used, state).standing();
        assert_eq!(stands(Some(89), None), WindowState::Ok);
        assert_eq!(stands(Some(90), None), WindowState::Warning);
        assert_eq!(stands(Some(95), Some(WindowState::Ok)), WindowState::Ok, "the runtime knows better");
        assert_eq!(stands(Some(80), Some(WindowState::Warning)), WindowState::Warning);
        assert_eq!(stands(Some(100), None), WindowState::Exceeded);
        assert_eq!(stands(None, None), WindowState::Ok, "never guessed");
        let quota =
            AgentQuota { id: "a".into(), read_at: NOW, windows: windows(&claude(), "plan").unwrap(), refused: None };
        let at = |now| Standing {
            quota: quota.clone(),
            clock: Clock { now, zone: TimeZone::get("Asia/Shanghai").unwrap() },
        };
        let words =
            |now| crate::quota::view::short(&at(now), Lang::Zh).into_iter().map(|s| s.words).collect::<Vec<_>>();
        assert_eq!(words(NOW), ["每周还剩 9%，12月25日 14:02 重置", "Opus，每周用完了，12月25日 14:02 重置"]);
        assert!(words(NOW + 48 * HOUR).is_empty(), "a window over says nothing of the new one");
    }

    #[test]
    fn each_window_says_what_is_used_and_when_it_resets() {
        assert_eq!(
            lines(&claude(), "plan", NOW, Lang::Zh),
            [
                "5 小时 | 用了 37% | 今天 18:02 重置 | Gray",
                "每周 | 用了 91% | 12月25日 14:02 重置 | Amber",
                "Opus，每周 | 用完了 | 12月25日 14:02 重置 | Amber",
                "今天 14:02 的数",
            ]
        );
        assert_eq!(
            lines(&codex(), "codex", NOW, Lang::En),
            [
                "5 hours | 12% used | Resets: Today at 15:02 | Gray",
                "Weekly | 3% used |  | Gray",
                "A-Model, 5 hours | 0% used | Resets: Today at 15:02 | Gray",
                "As reported: Today at 14:02",
            ],
            "the account's own first; credits and spend limits are no windows"
        );
        // Two windows as long go by the runtime's names; one with no percent by its state.
        let twins = json!({ "pools": [{ "poolId": "plan", "meters": [
            { "meterId": "a", "label": "Weekly limit", "window": "P7D", "status": "ok" },
            { "meterId": "b", "label": "Weekly limit (overage included)", "window": "P7D", "status": "exceeded" },
        ] }] });
        assert_eq!(
            lines(&twins, "plan", NOW, Lang::Zh)[..2],
            ["Weekly limit | 还有 |  | Gray", "Weekly limit (overage included) | 用完了 |  | Amber"]
        );
        let twins: Value = twins.to_string().replace("\"ok\"", "\"exceeded\"").parse().unwrap();
        let quota =
            AgentQuota { id: "a".into(), read_at: NOW, windows: windows(&twins, "plan").unwrap(), refused: None };
        let at = Standing { quota, clock: Clock { now: NOW, zone: TimeZone::UTC } };
        let said = |l| crate::quota::view::short(&at, l).remove(0).words;
        assert_eq!((said(Lang::Zh), said(Lang::En)), ("Weekly limit 用完了".into(), "Weekly limit: used up".into()));
    }

    /// A window that reset is not shown as it was; one without a reset time once its length passed.
    #[test]
    fn a_window_that_is_over_is_not_shown() {
        let after = |hours: i64| lines(&codex(), "codex", NOW + hours * HOUR, Lang::Zh);
        assert_eq!(after(2), ["每周 | 用了 3% |  | Gray", "今天 14:02 的数"]);
        assert_eq!(after(7 * 24), ["上次读到的额度都已经重置，下次用到时更新"]);
    }

    /// The shape is unstable: what does not have it says nothing, and one odd part does not take the
    /// rest with it.
    #[test]
    fn another_shape_says_nothing() {
        for odd in [json!(null), json!([]), json!({}), json!({ "pools": {} }), json!({ "pools": "x" })] {
            assert_eq!(windows(&odd, "plan"), None, "{odd}");
        }
        let odd = json!({ "pools": [7, { "meters": [] }, { "poolId": "plan", "meters": "x" }, { "poolId": "plan", "meters": [
            null,
            { "label": "no window", "usedPercent": 1 },
            { "window": "five hours", "usedPercent": 1 },
            { "window": "P0D", "usedPercent": 1 },
            { "window": "PT5H", "usedPercent": "1" },
            { "window": "PT5H", "usedPercent": -4 },
            { "window": "PT5H", "usedPercent": 8, "resetsAt": "tomorrow", "status": "new" },
        ] }] });
        assert_eq!(lines(&odd, "plan", NOW, Lang::Zh), ["5 小时 | 用了 8% |  | Gray", "今天 14:02 的数"]);
    }

    fn over(name: &str) -> Arc<Agents> {
        let app = agents(&scratch::dir(name));
        for (id, kind) in [("cc", "claude"), ("grok", "grok")] {
            app.k.db.put_config(ConfigKind::Agent, id, &test_agent(id, kind, json!({})), 1).unwrap();
        }
        app
    }

    fn kept(app: &Agents) -> Option<AgentQuota> {
        app.k.db.get("cc").unwrap()
    }

    /// Only what a process declared is taken, for a kind known to report; an empty report leaves the
    /// last one, and the app hears only of one that reads differently.
    #[test]
    fn a_report_is_kept_as_it_came_last() {
        let app = over("quota-reports");
        assert!(app.quota_reporter("grok", AgentKind::Grok).is_none());
        let process = app.quota_reporter("cc", AgentKind::Claude).unwrap();
        assert!(!process.declares(&json!({ "loadSession": true })));
        process.said(&claude());
        assert_eq!(kept(&app), None, "not declared");

        assert!(process.declares(&json!({ "quota": {} })));
        process.said(&json!({ "pools": [] }));
        assert_eq!(kept(&app), None, "an API key has no subscription's windows");
        let mut heard = app.k.changes.subscribe();
        process.said(&claude());
        let first = kept(&app).unwrap();
        assert_eq!(first.windows.len(), 3);
        assert!(matches!(heard.try_recv(), Ok(janus_kernel::Change::Agents(id)) if id == "cc"));
        let mut same = claude();
        same["pools"][0]["meters"][0]["usedPercent"] = json!(37.1);
        process.said(&same);
        process.said(&json!({ "pools": [] }));
        process.said(&json!({ "unknown": 1 }));
        assert_eq!(kept(&app).unwrap().windows, first.windows);
        assert!(heard.try_recv().is_err(), "it reads the same");
    }

    /// Until when the Agent said it has no quota, as it refused: until it answers again, and gone
    /// with a refusal that does not say.
    #[test]
    fn a_refusal_says_until_when() {
        let app = over("quota-refused");
        let process = app.quota_reporter("cc", AgentKind::Claude).unwrap();
        process.declares(&json!({ "quota": {} }));
        let clock = |now| Clock { now, zone: TimeZone::get("Asia/Shanghai").unwrap() };
        let line = |now| resets_line(&app.k, "cc", "Claude", &clock(now), Lang::Zh).unwrap();
        assert_eq!(line(NOW), "");
        let refuse = || process.refused(&json!({ "poolId": "plan", "resetsAt": iso(NOW + HOUR) }));
        refuse();
        assert_eq!(line(NOW), "Claude 给的重置时间：今天 15:02。");
        assert_eq!(line(NOW + 2 * HOUR), "Claude 给的重置时间（今天 15:02）已经过了。");
        let en = |now| resets_line(&app.k, "cc", "Claude", &clock(now), Lang::En).unwrap();
        assert_eq!(en(NOW), "Claude says its quota resets today at 15:02.");
        assert_eq!(en(NOW + 2 * HOUR), "The reset time Claude gave, today at 15:02, has passed.");
        app.answered("cc", 1).unwrap();
        assert_ne!(line(NOW), "", "a turn from before says nothing");
        app.answered("cc", now_ms() + 1).unwrap();
        assert_eq!(line(NOW), "");
        refuse();
        process.refused(&Value::Null);
        assert_eq!(line(NOW), "");
        refuse();
        app.quota_back("cc").unwrap();
        assert_eq!(line(NOW), "", "the person says it is back");
    }

    /// Saved again it may sign in as someone else: the report goes, and what a session of the
    /// account before still says is not taken for the new one's. It goes with the Agent too.
    #[test]
    fn another_account_starts_over() {
        let app = over("quota-accounts");
        let before = app.quota_reporter("cc", AgentKind::Claude).unwrap();
        before.declares(&json!({ "quota": {} }));
        before.said(&claude());
        let save = json!({ "id": "cc", "kind": "claude", "auth": "apikey", "envText": "ANTHROPIC_AUTH_TOKEN=other" });
        app.save_agent(&input(save)).unwrap();
        assert_eq!(kept(&app), None);
        before.said(&claude());
        assert_eq!(kept(&app), None, "a session of the account before");
        let after = app.quota_reporter("cc", AgentKind::Claude).unwrap();
        after.declares(&json!({ "quota": {} }));
        after.said(&claude());
        assert!(kept(&app).is_some());
        app.remove_agent("cc").unwrap();
        assert_eq!(kept(&app), None);
    }
}
