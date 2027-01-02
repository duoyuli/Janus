//! How Janus itself is, as the steward knows it: the Agents (signed in, checked, their quota), the
//! runtimes, the sources, the wiki's sync, the chat channels and its own background work. It is what the
//! settings and the steward's page already say of each, picked out here, never worked out anew.
//!
//! The overview lists it all (`janus_lines`), and what the person has to deal with is told in the
//! conversation, and to the channel that gets such, by Janus without the model (`tell_troubles`,
//! in the minute's tick): each once, and again only when it was right in between. The steward sees and
//! tells; it changes nothing of these.

use crate::connectors::{Fault, connector_problem};
use crate::sources::{Collected, Outcome};
use crate::store::channels::{ChannelKind, ChannelsDb, Lapse};
use crate::store::troubles::{TroubleKey, TroubleKind, TroublesDb};
use crate::store::{Message, MessageKind, StewardDb, Via};
use crate::wiki::remote::SyncStanding;
use crate::{Source, Steward};
use anyhow::Result;
use janus_agents::{AgentCheck, AgentPhase, AgentView, LoginState};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::problem::{Owner, Problem};
use janus_base::text::one_line;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use std::collections::HashSet;

const MINUTE: i64 = 60_000;
/// How long what may pass by itself (a server out of reach, a network down) goes on before the
/// person is told, with Janus running and the Mac awake.
const PATIENCE: i64 = 60 * MINUTE;
/// How long after a quota's window ended it is still taken for that window: the reset times an
/// Agent reports of one window differ by a little.
const SLACK: i64 = 10 * MINUTE;
/// The longest line on one thing.
const LINE_MAX: usize = 400;

/// What a trouble says; what a quota has to say is one line for each Agent (`told_text`).
#[derive(Clone, Debug)]
enum Words {
    Said(String),
    Low {
        agent: String,
        window: String,
    },
    /// `when` is the window used up and when it resets, when the Agent said.
    Out {
        agent: String,
        when: Option<String>,
    },
}

#[derive(Clone, Debug)]
struct Trouble {
    key: TroubleKey,
    words: Words,
    /// How long it goes on before the person is told.
    patience: i64,
    until: Option<i64>,
}

/// What a look at Janus found.
#[derive(Default)]
struct Checkup {
    troubles: Vec<Trouble>,
    /// What cannot be told right now (being checked, signed in or collected, or not tried since Janus
    /// started): what was wrong with it stays as it was.
    unsettled: HashSet<(TroubleKind, String)>,
    /// The Agents that reported a quota of the account they are on.
    reporting: HashSet<String>,
}

fn key(kind: TroubleKind, subject: &str, part: &str) -> TroubleKey {
    TroubleKey { kind, subject: subject.into(), part: part.into() }
}

/// What the person can put right is told at once; what may pass by itself once it went on a while.
fn patience(p: &Problem) -> i64 {
    if p.owner == Owner::User && !p.may_pass { 0 } else { PATIENCE }
}

/// `p` on one line, with nothing a credential could be in: a tool's own words may hold one, and
/// they go to the model and to a chat channel from here.
fn line(p: &Problem) -> String {
    one_line(&without_credentials(&p.line()), LINE_MAX)
}

/// `text` with the user and query of each address, and each word that looks like a key, left out.
fn without_credentials(text: &str) -> String {
    const KEYS: [&str; 9] = ["sk-", "ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "xox", "ya29.", "eyJ"];
    let ends = |c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | ',' | '，' | '。' | '；' | '）' | ')')
    };
    let mut out = String::with_capacity(text.len());
    let mut bearer = false;
    for piece in text.split_inclusive(ends) {
        let word = piece.trim_end_matches(ends);
        let after = &piece[word.len()..];
        let looks_like_a_key =
            || word.split(['=', ':', '(', '（', '：']).any(|w| KEYS.iter().any(|k| w.starts_with(k)));
        if word.is_empty() {
            out.push_str(piece);
            continue;
        }
        if bearer || looks_like_a_key() {
            out.push_str("<secret>");
        } else if let Some((scheme, rest)) = word.split_once("://") {
            let host = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let from = rest[..host].rfind('@').map_or(0, |at| at + 1);
            let upto = rest.find(['?', '#']).unwrap_or(rest.len());
            out.push_str(&format!("{scheme}://{}", &rest[from..upto]));
        } else {
            out.push_str(word);
        }
        bearer = word.eq_ignore_ascii_case("bearer");
        out.push_str(after);
    }
    out
}

/// Where the person deals with what is said of an Agent.
fn agent_quota_fix(agent: &str, l: Lang) -> String {
    tr!(
        l,
        "等额度恢复，或在「设置 › Agent」给 {agent} 换一个账号或密钥。",
        "Wait for it to reset, or give {agent} another account or key in Settings › Agents."
    )
}

/// What the person is told of `troubles`: a line each, the windows of one Agent's quota in one.
fn told_text(troubles: &[&Trouble], l: Lang) -> String {
    let mut lines: Vec<String> = vec![];
    let mut done: HashSet<(TroubleKind, &str)> = HashSet::new();
    for t in troubles {
        let whose = (t.key.kind, t.key.subject.as_str());
        let of_agent = || troubles.iter().filter(|o| (o.key.kind, o.key.subject.as_str()) == whose);
        match &t.words {
            Words::Said(text) => lines.push(text.clone()),
            _ if !done.insert(whose) => {}
            Words::Low { agent, .. } => {
                let windows: Vec<&str> = of_agent()
                    .filter_map(|o| if let Words::Low { window, .. } = &o.words { Some(window.as_str()) } else { None })
                    .collect();
                let windows = windows.join(l.pick("；", "; "));
                lines.push(tr!(
                    l,
                    "{agent} 的额度快用完了：{windows}。",
                    "{agent}'s quota is almost used up: {windows}."
                ));
            }
            Words::Out { agent, .. } => {
                let when: Vec<&str> = of_agent()
                    .filter_map(|o| if let Words::Out { when, .. } = &o.words { when.as_deref() } else { None })
                    .collect();
                let fix = agent_quota_fix(agent, l);
                lines.push(match when.is_empty() {
                    true => tr!(l, "{agent} 的额度用完了。{fix}", "{agent}'s quota is used up. {fix}"),
                    false => {
                        let when = when.join(l.pick("；", "; "));
                        tr!(l, "{agent} 的额度用完了：{when}。{fix}", "{agent}'s quota is used up: {when}. {fix}")
                    }
                });
            }
        }
    }
    match lines.as_slice() {
        [one] => one.clone(),
        many => {
            let list: Vec<String> = many.iter().map(|x| format!("- {x}")).collect();
            tr!(
                l,
                "Janus 有 {} 件事要你知道：\n{}",
                "{} things about Janus you should know:\n{}",
                many.len(),
                list.join("\n")
            )
        }
    }
}

/// What is wrong with source `s`, an account `signed` in or not, whose last collection was `got`; none
/// while it is right.
fn source_problem(s: &Source, signed: bool, got: Option<&Collected>, l: Lang) -> Option<Problem> {
    let p = match (s.connector(), got.map(|g| &g.outcome)) {
        // Not collected until it is signed in again, so how the last went says nothing of it.
        (Some(c), _) if !signed => connector_problem(&s.id, c, Fault::Login, "", l),
        (Some(c), Some(Outcome::Failed { error, fault })) => {
            connector_problem(&s.id, c, *fault, &format!("{error:#}"), l)
        }
        (None, Some(Outcome::Failed { error, .. })) => Problem::of_error(error, l),
        (_, None | Some(Outcome::Went | Outcome::CameToNothing)) => return None,
    };
    let label = s.label(l);
    // Which source, where the title does not name it.
    let title = if p.title.contains(&label) {
        p.title.clone()
    } else {
        tr!(l, "信息源「{label}」：{}", "Source {label}: {}", p.title)
    };
    let fix = if p.fix.is_empty() {
        tr!(l, "到「管家 › 信息源」里看。", "See it in Steward › Sources.")
    } else {
        p.fix.clone()
    };
    Some(Problem { title, fix, ..p })
}

impl Checkup {
    fn found(&mut self, key: TroubleKey, p: &Problem) {
        self.troubles.push(Trouble { key, words: Words::Said(line(p)), patience: patience(p), until: None });
    }

    fn agent(&mut self, a: &AgentView, l: Lang) {
        let (id, agent) = (a.agent.id.as_str(), &a.agent);
        // The person is at it: nothing to tell, and nothing right again yet.
        if matches!(a.phase, AgentPhase::LoggingIn | AgentPhase::Checking) {
            use TroubleKind::*;
            self.unsettled.extend([SignedOut, CheckFailed, OutOfQuota, LowQuota].map(|k| (k, id.to_string())));
        }
        let gave_up =
            matches!(agent.login_state(), Some(LoginState::Failed | LoginState::Timeout | LoginState::Cancelled));
        match a.phase {
            // Signed in and checked once, its credentials are gone now. One never signed in, or whose
            // sign-in the person just gave up, they know of.
            AgentPhase::LoggedOut if agent.check_state() == AgentCheck::Ok && !gave_up => {
                let who = janus_base::problem::agent::Who { name: &agent.name, agent: Some(id) };
                self.found(key(TroubleKind::SignedOut, id, ""), &janus_agents::sign_in::refused(who, l));
            }
            AgentPhase::Ok if agent.signed_out_at.is_some() => {
                if let Some(p) = a.problem(l) {
                    self.found(key(TroubleKind::SignedOut, id, ""), &p);
                }
            }
            // A check the person started, they saw fail.
            AgentPhase::Error if agent.checked_by_janus => {
                if let Some(p) = a.problem(l) {
                    let title = tr!(
                        l,
                        "Janus 升级后重新检查 {}，没有通过：{}",
                        "Janus checked {} again after its upgrade and it failed: {}",
                        agent.name,
                        p.title
                    );
                    self.found(key(TroubleKind::CheckFailed, id, ""), &Problem { title, ..p });
                }
            }
            _ => {}
        }
        if a.phase == AgentPhase::Ok {
            self.quota(a, l);
        }
    }

    /// The quota of Agent `a`, as it reported it: what it never said is not guessed.
    fn quota(&mut self, a: &AgentView, l: Lang) {
        let (id, name) = (a.agent.id.as_str(), a.agent.name.clone());
        let short = a.quota.as_ref().map(|q| janus_agents::quota::view::short(q, l)).unwrap_or_default();
        let read_at = a.quota.as_ref().map(|q| q.quota.read_at).unwrap_or_default();
        if a.quota.as_ref().is_some_and(|q| !q.quota.windows.is_empty() || q.quota.refused.is_some()) {
            self.reporting.insert(id.into());
        }
        // The account's own windows used up are the Agent out of quota; one of a single model is not.
        let own: Vec<_> = short.iter().filter(|s| s.gone && s.window.of.is_none()).collect();
        let back = |at| a.quota.as_ref().is_some_and(|q| q.quota.reset_since(at, now_ms()));
        let out = a.agent.out_of_quota_at.is_some_and(|at| !back(at)) || !own.is_empty();
        let part = |s: &janus_agents::quota::view::Short| {
            format!("{}/{}/{}", s.window.of.as_deref().unwrap_or_default(), s.window.label, s.window.minutes)
        };
        if out {
            let when: Vec<String> = own.iter().map(|s| s.words.clone()).collect();
            let refused = a.quota.as_ref().and_then(|q| q.quota.refused).map(|r| r.resets_at);
            self.troubles.push(Trouble {
                key: key(TroubleKind::OutOfQuota, id, ""),
                words: Words::Out {
                    agent: name.clone(),
                    when: (!when.is_empty()).then(|| when.join(l.pick("；", "; "))),
                },
                patience: 0,
                until: own.iter().map(|s| s.window.ends(read_at)).max().or(refused),
            });
        }
        for s in short.iter().filter(|s| !s.gone || s.window.of.is_some()) {
            let until = Some(s.window.ends(read_at));
            let words = match s.gone {
                true => Words::Out { agent: name.clone(), when: Some(s.words.clone()) },
                // Out of quota already, what is left of the others is no news.
                false if out => continue,
                false => Words::Low { agent: name.clone(), window: s.words.clone() },
            };
            let kind = if s.gone { TroubleKind::OutOfQuota } else { TroubleKind::LowQuota };
            self.troubles.push(Trouble { key: key(kind, id, &part(s)), words, patience: 0, until });
        }
    }
}

impl Steward {
    fn check_up(&self, l: Lang) -> Result<Checkup> {
        let mut found = Checkup::default();
        for a in &self.agents.agents()? {
            found.agent(a, l);
        }
        let collected = self.collected()?;
        for s in self.k.db.list::<Source>()?.iter().filter(|s| s.enabled) {
            let k = key(TroubleKind::Source, &s.id, "");
            let signed = self.signed_in(s);
            match collected.get(&s.id).filter(|_| !self.state.sources.is_held(&s.id)) {
                Some(got) if !signed || !got.came_to_nothing() => {
                    if let Some(p) = source_problem(s, signed, Some(got), l) {
                        found.found(k, &p);
                    }
                }
                // The person signed it out themselves: that forgets how it was collected.
                _ => {
                    found.unsettled.insert((k.kind, k.subject));
                }
            }
        }
        match self.sync_standing(l)? {
            SyncStanding::Off | SyncStanding::Fine => {}
            SyncStanding::Unsettled => {
                found.unsettled.insert((TroubleKind::WikiSync, String::new()));
                found.unsettled.insert((TroubleKind::WikiAsks, String::new()));
            }
            SyncStanding::Failed(p) => {
                let title = tr!(l, "Wiki 没能同步：{}", "The wiki did not sync: {}", p.title);
                found.found(key(TroubleKind::WikiSync, "", ""), &Problem { title, ..p });
            }
            SyncStanding::Asks(p) => found.found(key(TroubleKind::WikiAsks, "", ""), &p),
        }
        for link in self.k.db.channel_links()? {
            let id = link.channel.as_str();
            match link.lapse.map(|x| x.how) {
                None => {}
                Some(Lapse::Paused) => {
                    found.unsettled.insert((TroubleKind::Channel, id.into()));
                }
                Some(Lapse::Stopped) => {
                    found.found(key(TroubleKind::Channel, id, ""), &channel_stopped(link.channel, l))
                }
            }
        }
        match self.background_problem(l) {
            Some(p) => found.found(key(TroubleKind::Background, "", ""), &p),
            // Failures are not kept over a restart: it is right again once a look over what came in went
            // well since.
            None => {
                let looked = self.k.db.last_look()?;
                let since = self.k.db.troubles()?.into_iter().find(|k| k.key.kind == TroubleKind::Background);
                if since.is_some_and(|k| looked.is_none_or(|at| at < k.since)) {
                    found.unsettled.insert((TroubleKind::Background, String::new()));
                }
            }
        }
        Ok(found)
    }

    /// Whether source `s` can be read with what signs it in; one that needs no sign-in can.
    fn signed_in(&self, s: &Source) -> bool {
        s.connector().is_none_or(|c| self.connector_signed(&s.id, c.login()))
    }

    /// Why its last look over what came in failed, when the person has to do something about it: the
    /// others are tried again by themselves.
    fn background_problem(&self, l: Lang) -> Option<Problem> {
        let failure = self.state.failure.lock().unwrap();
        let p = Problem::of_error(&failure.get(&crate::agent::work::Job::Organize)?.error, l);
        let title = tr!(l, "管家没能归纳新内容：{}", "The steward could not organize what came in: {}", p.title);
        (p.owner == Owner::User).then_some(Problem { title, ..p })
    }

    /// Tell the person of what went wrong with Janus itself since, once each: a line of Janus's in the
    /// conversation, without the model, and to the channel that gets such. What is right again is
    /// forgotten, to be told of anew.
    // @project-doc docs/domains/20261202-steward.md#health
    pub(super) fn tell_troubles(&self) -> Result<()> {
        let (now, l) = (now_ms(), self.k.language());
        let found = self.check_up(l)?;
        let kept = self.k.db.troubles()?;
        let right: Vec<TroubleKey> = kept
            .iter()
            .filter(|k| {
                let now_is = found.troubles.iter().find(|t| t.key == k.key);
                let runs = k.until.is_some_and(|u| now < u + SLACK);
                match now_is {
                    // The window it was told of is over: the one short now is another.
                    Some(t) => !runs && k.until.zip(t.until).is_some_and(|(was, is)| is > was + SLACK),
                    // A window is told of once, however its use is counted meanwhile.
                    None if runs && found.reporting.contains(&k.key.subject) => false,
                    None => !found.unsettled.contains(&(k.key.kind, k.key.subject.clone())),
                }
            })
            .map(|k| k.key.clone())
            .collect();
        let new: Vec<(TroubleKey, Option<i64>)> = found.troubles.iter().map(|t| (t.key.clone(), t.until)).collect();
        self.k.db.note_troubles(&right, &new, now)?;

        let mut due: Vec<&Trouble> = vec![];
        let kept = self.k.db.troubles()?;
        let up_since = self.k.up_since();
        for t in &found.troubles {
            let Some(k) = kept.iter().find(|k| k.key == t.key && k.told_at.is_none()) else { continue };
            // Asleep or not running, Janus does not know that it went on.
            if now - k.since.max(up_since) < t.patience {
                continue;
            }
            if self.told_by_a_run(&k.key)? {
                self.k.db.trouble_known(&k.key, now)?;
                continue;
            }
            due.push(t);
        }
        if due.is_empty() {
            return Ok(());
        }
        let to = self.push_news_to()?;
        let m = Message {
            id: new_id("j"),
            kind: MessageKind::Trouble,
            text: told_text(&due, l),
            at: now,
            via: Via::App,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        let of: Vec<TroubleKey> = due.iter().map(|t| t.key.clone()).collect();
        if self.k.db.tell_troubles(&m, &of, to)? {
            if let Some(to) = to {
                self.queue_waiting(to)?;
            }
            self.steward_changed();
        }
        Ok(())
    }

    /// Whether a message on a run or a chat already said that this Agent is out of quota, or signed out.
    fn told_by_a_run(&self, k: &TroubleKey) -> Result<bool> {
        if !k.part.is_empty() {
            return Ok(false);
        }
        // It may be said just before it is kept on the Agent.
        match k.kind {
            TroubleKind::OutOfQuota => match self.agents.agent(&k.subject)?.out_of_quota_at {
                Some(at) => self.k.db.team_told_out_of_quota(&k.subject, at - MINUTE),
                None => Ok(false),
            },
            TroubleKind::SignedOut => match self.agents.agent(&k.subject)?.signed_out_at {
                Some(at) => self.told_signed_out(&k.subject, at - MINUTE),
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }

    /// Whether something message `id` told of is still wrong: told late, what is right again is not
    /// sent to a chat app.
    pub(crate) fn trouble_current(&self, id: &str) -> Result<bool> {
        let found = self.check_up(self.k.language())?;
        Ok(self.k.db.troubles()?.iter().filter(|k| k.message.as_deref() == Some(id)).any(|k| {
            found.troubles.iter().any(|t| t.key == k.key)
                || found.unsettled.contains(&(k.key.kind, k.key.subject.clone()))
        }))
    }

    /// How Janus itself is, for the overview: a line for each Agent, and what else is set up, each with
    /// what is wrong and where the person puts it right.
    pub(super) fn janus_lines(&self, l: Lang) -> Result<Vec<String>> {
        let mut out = vec![];
        let agents = self.agents.agents()?;
        if agents.is_empty() {
            out.push(tr!(
                l,
                "- 还没有接入 Agent：在「设置 › Agent」里加一个。",
                "- No Agent yet: the person adds one in Settings › Agents."
            ));
        }
        for a in &agents {
            let mut parts = vec![a.pill(l).text];
            parts.extend(a.problem(l).map(|p| line(&p)));
            if let Some(q) = a.quota.as_ref().and_then(|q| janus_agents::quota::view::shown(q, l)) {
                let windows = q.windows.iter().map(|w| {
                    let resets = if w.resets.is_empty() { String::new() } else { tr!(l, "，{}", ", {}", w.resets) };
                    tr!(l, "{} {}{resets}", "{} {}{resets}", w.name, w.used)
                });
                let said: Vec<String> = windows.chain([q.note]).collect();
                parts.push(tr!(l, "额度：{}", "quota: {}", said.join(l.pick("；", "; "))));
            }
            out.push(format!("- Agent {} · {}", a.agent.name, parts.join(" · ")));
        }
        let kinds: HashSet<_> = agents.iter().map(|a| a.agent.kind).collect();
        for r in self.agents.runtimes().iter().filter(|r| kinds.contains(&r.id)) {
            let said = janus_agents::runtimes::view::said(r, now_ms(), l);
            let problem = said.problem.map(|p| format!(" · {}", line(&p))).unwrap_or_default();
            out.push(tr!(l, "- {} 的运行组件 · {}{problem}", "- {}'s runtime · {}{problem}", r.name, said.words));
        }
        let (collected, clock) = (self.collected()?, self.k.clock());
        for s in &self.k.db.list::<Source>()? {
            let got = collected.get(&s.id);
            let stands = match (source_problem(s, self.signed_in(s), got, l), got) {
                _ if !s.enabled => tr!(l, "用户暂停了", "paused by the person"),
                (Some(p), _) => line(&p),
                (None, None) => tr!(l, "还没收过", "not collected yet"),
                (None, Some(got)) if got.came_to_nothing() => {
                    tr!(l, "上次没收成，会再试", "the last collection came to nothing; it is tried again")
                }
                (None, Some(got)) => tr!(l, "正常，{} 收过", "fine, collected {}", clock.date_time_within(got.at, l)),
            };
            out.push(tr!(l, "- 信息源 {} · {stands}", "- Source {} · {stands}", s.label(l)));
        }
        let sync = match self.sync_standing(l)? {
            SyncStanding::Off => tr!(l, "没有设置同步", "not set up"),
            SyncStanding::Unsettled => tr!(l, "正在同步", "syncing"),
            SyncStanding::Fine => tr!(l, "正常", "fine"),
            SyncStanding::Failed(p) | SyncStanding::Asks(p) => line(&p),
        };
        out.push(tr!(l, "- Wiki 同步 · {sync}", "- Wiki sync · {sync}"));
        for &kind in ChannelKind::ALL {
            let stands = match self.k.db.channel_link(kind)? {
                None => tr!(l, "没有连接", "not connected"),
                Some(link) => match link.lapse.map(|x| x.how) {
                    None => match self.channel_problem(kind, l) {
                        None => tr!(l, "已连接", "connected"),
                        Some(p) => line(&p),
                    },
                    Some(Lapse::Paused) => tr!(
                        l,
                        "连接失效，一小时后自动再试；也可以在「设置 › 管家 › 聊天渠道」重新连接",
                        "lapsed; it tries again in an hour, or the person connects again in Settings › Steward › Chat channels"
                    ),
                    Some(Lapse::Stopped) => line(&channel_stopped(kind, l)),
                },
            };
            out.push(format!("- {} · {stands}", kind.name(l)));
        }
        out.extend(self.background_problem(l).map(|p| format!("- {}", line(&p))));
        Ok(out)
    }
}

/// The connection of channel `kind` lapsed for good.
fn channel_stopped(kind: ChannelKind, l: Lang) -> Problem {
    let name = kind.name(l);
    Problem::user(
        tr!(
            l,
            "{name}的连接失效了，{name}里发给管家的消息收不到",
            "The {name} connection lapsed: the steward no longer gets what you write there"
        ),
        here!(
            l,
            "在这台 Mac 上打开「设置 › 管家 › 聊天渠道」，{}。",
            "On this Mac, open Settings › Steward › Chat channels and {}.",
            kind.words(l).reconnect
        ),
    )
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;
