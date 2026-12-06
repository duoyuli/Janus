//! What the app shows of the connectors, in the person's language: each one's card (how it
//! stands, what it reads, what came in and what was skipped today, what goes to the model, its
//! tools and account), the presets to connect, who the steward knows the person to be, and the
//! rules of what is never read. The app only lays it out.
// @project-doc docs/interfaces/20261031-http_api.md#steward

use super::recipes::{Found, Outcome, Why};
use super::{Connector, Fault, Preset, Read, Use};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::steward::sources::Collected;
use crate::steward::{Builtin, NeverRule, RuleKind, Settings, Source};
use crate::text::Clock;
use crate::wire::wire_enum;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};

/// How many items and skipped things a card lists.
const RECENT: usize = 3;
const SKIPPED: usize = 20;

/// What a preset reads, each with whether `c` reads it, for the sheet's boxes: what it collects,
/// then what it leaves aside.
pub(super) fn read_options(c: &Connector, l: Lang) -> Value {
    let row = |r: &Read| json!({ "read": r, "label": r.label(l), "sub": r.sub(l), "on": c.reads.contains(r) });
    let reads = c.preset.reads();
    json!({
        "collect": reads.iter().filter(|r| !r.skips()).map(row).collect::<Vec<_>>(),
        "skip": reads.iter().filter(|r| r.skips()).map(row).collect::<Vec<_>>(),
    })
}

/// What `c` reads, in a line: its kinds turned on, then what it skips.
fn reads_line(c: &Connector, l: Lang) -> String {
    if c.uses == Use::Lookup {
        return tr!(l, "不收东西，回答时用你勾的工具查", "Collects nothing; looks things up with the tools you chose");
    }
    let sep = l.pick("、", ", ");
    let on: Vec<String> =
        c.preset.reads().iter().filter(|r| !r.skips() && c.reads.contains(r)).map(|r| r.label(l)).collect();
    let skip: Vec<String> =
        c.preset.reads().iter().filter(|r| r.skips() && c.reads.contains(r)).map(|r| r.label(l)).collect();
    let mut line = if on.is_empty() { tr!(l, "什么都不收", "Collects nothing") } else { on.join(sep) };
    if !skip.is_empty() {
        line.push_str(&tr!(l, " · 跳过{}", " · skips {}", skip.join(sep)));
    }
    if c.titles_only {
        line.push_str(&tr!(l, " · 只收发件人和标题", " · senders and titles only"));
    }
    line
}

/// What of `c` goes to the model.
fn egress_line(c: &Connector, l: Lang) -> String {
    if c.uses == Use::Lookup {
        return tr!(
            l,
            "查询时发出的参数和服务器返回的内容会进这次回答",
            "What a lookup asks and what the server returns go into that answer"
        );
    }
    if c.titles_only {
        return tr!(l, "发件人或作者、标题、时间", "Sender or author, title, time");
    }
    match c.preset {
        Preset::Github => tr!(l, "标题、仓库、为什么通知你、时间", "Title, repository, why you were notified, time"),
        Preset::Gmail => tr!(
            l,
            "发件人、收件人、标题、时间、正文前 1500 字",
            "Sender, recipients, subject, time, the first 1500 characters"
        ),
        Preset::Notion => tr!(l, "页名、时间、正文前 1500 字", "Page title, time, the first 1500 characters"),
        Preset::Custom => String::new(),
    }
}

/// The settings' model, for saying where things go.
fn model_line(s: &Settings) -> String {
    let host =
        reqwest::Url::parse(s.endpoint()).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    joined(&[&s.model, &host])
}

/// The parts that are not empty, with dots between.
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

wire_enum! {
    /// A step of connecting, as the sheet lays it out.
    pub enum Step {
        /// What it reads, where through, what goes to the model, what it never does.
        About = "about",
        /// A token to paste.
        Token = "token",
        /// The person's own OAuth client (Google's).
        Client = "client",
        /// Signing in in the browser.
        Login = "login",
        /// What it collects and leaves aside.
        Reads = "reads",
        /// What collecting would bring in.
        Preview = "preview",
        /// A server's address, or a pasted config.
        Address = "address",
        /// Reaching it, and signing in when it asks.
        Check = "check",
        /// Its read-only tools to turn on.
        Tools = "tools",
        /// Its name and how it is used.
        Use = "use",
    }
}

/// The steps a sheet goes through, each with its name.
fn steps(of: &[Step], l: Lang) -> Value {
    let label = |s: Step| match s {
        Step::About => tr!(l, "看清楚", "Read this"),
        Step::Token => tr!(l, "令牌", "Token"),
        Step::Client => tr!(l, "准备 Google 客户端", "Your Google client"),
        Step::Login => tr!(l, "登录", "Sign in"),
        Step::Reads => tr!(l, "读什么", "What to read"),
        Step::Preview => tr!(l, "预览", "Preview"),
        Step::Address => tr!(l, "地址", "Address"),
        Step::Check => tr!(l, "检测", "Check"),
        Step::Tools => tr!(l, "工具", "Tools"),
        Step::Use => tr!(l, "怎么用", "How to use"),
    };
    json!(of.iter().map(|&s| json!({ "key": s, "label": label(s) })).collect::<Vec<_>>())
}

/// What the person changes of a connector source in place: what it collects from both of two
/// connectors, or a kind it skipped (`allow`).
#[derive(Deserialize)]
pub struct AllowAsk {
    pub why: Why,
}

/// What the person sets of privacy: the built-in rules turned off, their own rules, who they are.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyAsk {
    pub never_off: Option<Vec<Builtin>>,
    pub never: Option<Vec<NeverAsk>>,
    pub me: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct NeverAsk {
    pub kind: RuleKind,
    pub text: String,
}

impl App {
    /// A connector source's card; `count` items it has, `today` of them in today.
    pub(crate) fn connector_card(
        &self,
        s: &Source,
        c: &Connector,
        got: Option<&Collected>,
        (count, today): (i64, usize),
        clock: &Clock,
        l: Lang,
    ) -> Result<Value> {
        let settings = self.steward_settings()?;
        let (midnight, _) = clock.today();
        let busy = self.steward.connectors.busy.lock().unwrap().contains(&s.id);
        let signed_in = self.cfg.layout.steward_source_secrets(&s.id).exists() || c.login == super::Login::None;
        let fault = if signed_in { got.and_then(|g| g.fault) } else { Some(Fault::Login) };
        let listed = self.steward.connectors.tools.lock().unwrap().get(&s.id).cloned();
        let fresh: Vec<String> = listed
            .iter()
            .flatten()
            .filter(|t| t.read_only && !c.known.contains(&t.name))
            .map(|t| t.name.clone())
            .collect();
        let looked_today: usize = self
            .db
            .messages(midnight)?
            .iter()
            .flat_map(|m| m.looked.iter())
            .filter(|x| x.source == s.id)
            .map(|x| x.count)
            .sum();
        let when = got.map(|g| clock.date_time(g.at, l));
        let (kind, label, line) = match (s.enabled, fault) {
            (false, _) => (
                "off",
                tr!(l, "暂停", "Paused"),
                tr!(l, "暂停了：不收也不查", "Paused: neither collected nor looked into"),
            ),
            (_, Some(Fault::Login)) => (
                "login",
                tr!(l, "需要登录", "Sign in"),
                tr!(l, "登录已失效 · {count} 条留着", "Sign-in expired · {count} items kept"),
            ),
            (_, Some(Fault::Limited)) => (
                "limited",
                tr!(l, "受限", "Limited"),
                tr!(
                    l,
                    "服务器拒绝了一部分请求：{}",
                    "The server refused some requests: {}",
                    got.and_then(|g| g.error.clone()).unwrap_or_default()
                ),
            ),
            (_, Some(Fault::Down)) => (
                "down",
                tr!(l, "连不上", "Unreachable"),
                tr!(
                    l,
                    "{} 没连上：{}",
                    "Couldn’t reach it {}: {}",
                    when.clone().unwrap_or_default(),
                    got.and_then(|g| g.error.clone()).unwrap_or_default()
                ),
            ),
            _ if !fresh.is_empty() => (
                "newTools",
                tr!(l, "新工具", "New tools"),
                tr!(
                    l,
                    "服务器多了 {} 个只读工具，要用的话在「选工具…」里勾上",
                    "The server has {} new read-only tools; turn them on under Choose tools…",
                    fresh.len()
                ),
            ),
            _ if c.uses == Use::Lookup => (
                "lookup",
                tr!(l, "只查", "Look up"),
                match looked_today {
                    0 => tr!(l, "只查不收 · 今天还没查过", "Looked up only · not today yet"),
                    n => tr!(l, "只查不收 · 今天查过 {n} 次", "Looked up only · {n} times today"),
                },
            ),
            _ if busy && count == 0 => (
                "first",
                tr!(l, "第一遍", "First pass"),
                tr!(l, "正在收第一遍：最近 7 天", "Collecting the last 7 days"),
            ),
            _ => (
                "ok",
                tr!(l, "在收", "Collecting"),
                match &when {
                    Some(w) => tr!(l, "{count} 条 · {w}看过", "{count} items · looked {w}"),
                    None => tr!(l, "{count} 条 · 等下一次收", "{count} items · next collection soon"),
                },
            ),
        };
        // Today: what came in and what was skipped, by why.
        let skipped = self.db.skipped(&s.id, midnight, 500)?;
        let mut parts: Vec<(String, usize)> = vec![];
        let mut rows = vec![];
        for k in &skipped {
            let Ok(why) = serde_json::from_value::<Why>(k.why.clone()) else { continue };
            let label = why.label(l);
            match parts.iter_mut().find(|(p, _)| *p == label) {
                Some((_, n)) => *n += 1,
                None => parts.push((label.clone(), 1)),
            }
            if rows.len() < SKIPPED {
                rows.push(json!({
                    "title": k.title,
                    "who": k.who,
                    "why": label,
                    // What collecting it from now on is called, and the reason to send back; a
                    // rule of what is never read is changed in the settings instead.
                    "allow": why.allow_line(c, l).map(|line| json!({ "line": line, "why": why })),
                    "settings": matches!(why, Why::Never { .. }).then(|| tr!(l, "在设置里改", "Change in Settings")),
                }));
            }
        }
        let skip_total: usize = parts.iter().map(|(_, n)| n).sum();
        let recent: Vec<Value> = self
            .db
            .latest_items(&s.id, RECENT)?
            .iter()
            .map(|it| {
                let meta = it.body.lines().next().filter(|m| m.chars().count() <= 80).unwrap_or_default();
                json!({ "title": it.title, "meta": format!("{} · {}", crate::text::one_line(meta, 40), clock.date_time(it.at, l)), "link": it.link })
            })
            .collect();
        let others: Vec<Preset> = self
            .connector_sources()?
            .into_iter()
            .filter(|(o, _)| o.id != s.id && o.enabled)
            .map(|(_, o)| o.preset)
            .collect();
        let dedupe: Vec<Value> = if c.preset == Preset::Gmail {
            [Preset::Github, Preset::Notion]
                .iter()
                .filter(|p| others.contains(p))
                .map(|&p| {
                    let both = c.both.contains(&p);
                    let mut changed: Vec<Preset> = c.both.iter().copied().filter(|x| *x != p).collect();
                    if !both {
                        changed.push(p);
                    }
                    json!({
                        "line": if both {
                            tr!(l, "{} 的通知邮件两边都收", "{}’s notification mail is collected from both", p.name(l))
                        } else {
                            tr!(l, "你连了 {0}：{0} 发来的通知邮件只从 {0} 收，这里跳过", "You connected {0}: its notification mail is collected from {0} only, skipped here", p.name(l))
                        },
                        "action": if both { tr!(l, "只从 {} 收", "Only from {}", p.name(l)) } else { tr!(l, "两边都收", "Collect from both") },
                        "both": changed,
                    })
                })
                .collect()
        } else {
            vec![]
        };
        let on: Vec<&String> = c.tools.iter().filter(|t| c.read_only.contains(t)).collect();
        let off = c.known.len().saturating_sub(c.read_only.len());
        let signed = match c.signed_at {
            0 => String::new(),
            at => tr!(l, "{}登录", "signed in {}", clock.date_time(at, l)),
        };
        Ok(json!({
            "preset": c.preset,
            "account": c.account,
            "status": { "kind": kind, "label": label, "line": line },
            "reads": reads_line(c, l),
            "dedupe": dedupe,
            "today": (c.uses == Use::Collect).then(|| json!({
                "line": tr!(l, "收进 {today} · 跳过 {skip_total}", "{today} in · {skip_total} skipped"),
                "parts": parts.iter().map(|(label, n)| json!({ "label": label, "count": n })).collect::<Vec<_>>(),
                "skipped": rows,
                "skippedNote": tr!(l, "只列标题和原因，没有发给模型。「以后收这类」改的是这个连接器的规则。", "Only titles and reasons, never sent to the model. “Collect these” changes this connector’s rules."),
            })),
            "recent": recent,
            "egress": egress_line(c, l),
            "model": model_line(&settings),
            "tools": {
                "on": on,
                "offLine": (off > 0).then(|| tr!(l, "另有 {off} 个工具会改东西或没说是不是只读，管家不能用", "{off} more tools change things or don’t say they only read; the steward can’t use them")),
            },
            "signed": joined(&[&c.account, &signed]),
            "signedIn": signed_in,
            "revoke": tr!(l, "服务那边的授权要你自己撤销：{}。", "Revoke its access on the service yourself: {}.", c.preset.revoke_where(l)),
            "canPreview": c.uses == Use::Collect,
        }))
    }

    /// The presets the add menu offers, each with what its sheet says it reads, where it goes and
    /// what it never does; the person's model named where things go.
    pub(crate) fn connector_presets(&self, s: &Settings, l: Lang) -> Result<Value> {
        let model = model_line(s);
        let mine = self.connector_sources()?;
        let say = |read: String, via: String, to: String, never: String| {
            json!([
                { "k": l.pick("读", "Reads"), "v": read },
                { "k": l.pick("经过", "Through"), "v": via },
                { "k": l.pick("发给", "Sent to"), "v": format!("{model}：{to}") },
                { "k": l.pick("不会", "Never"), "v": never, "no": true },
            ])
        };
        let has = |p: Preset| mine.iter().any(|(_, c)| c.preset == p);
        Ok(json!([
            {
                "preset": Preset::Github,
                "name": "GitHub",
                "sub": if has(Preset::Github) { tr!(l, "再加一个账号", "Another account") } else { tr!(l, "通知、issue、PR", "Notifications, issues, PRs") },
                "title": tr!(l, "连接 GitHub", "Connect GitHub"),
                "lead": tr!(l, "GitHub 官方的 MCP 服务器 · 只读", "GitHub’s own MCP server · read-only"),
                "say": say(
                    tr!(l, "通知：提到你的、请你审的、指派给你的、你参与的", "Notifications: mentions, review requests, assignments, threads you’re in"),
                    tr!(l, "GitHub 官方的服务器 api.githubcopilot.com，数据本来就在 GitHub", "GitHub’s own server api.githubcopilot.com; the data is GitHub’s already"),
                    egress_line(&Connector::sample(Preset::Github), l),
                    tr!(l, "评论、合并、关 issue、改代码。服务器有这些工具，Janus 只开只读的", "Comment, merge, close issues, change code. The server has such tools; Janus opens only read-only ones"),
                ),
                "steps": steps(&[Step::About, Step::Token, Step::Reads, Step::Preview], l),
            },
            {
                "preset": Preset::Gmail,
                "name": "Gmail",
                "sub": if has(Preset::Gmail) { tr!(l, "再加一个账号", "Another account") } else { tr!(l, "收件箱「主要」和你发出的", "Primary inbox and sent mail") },
                "title": tr!(l, "连接 Gmail", "Connect Gmail"),
                "lead": tr!(l, "Google 官方的 Gmail MCP 服务器 · 只读", "Google’s own Gmail MCP server · read-only"),
                "say": say(
                    tr!(l, "收件箱「主要」里的邮件和你发出的邮件", "Mail in the Primary inbox, and mail you sent"),
                    tr!(l, "Google 官方的服务器 gmailmcp.googleapis.com，数据本来就在 Google", "Google’s own server gmailmcp.googleapis.com; the data is Google’s already"),
                    egress_line(&Connector::sample(Preset::Gmail), l),
                    tr!(l, "发信、回复、转发、删除、改标签、建草稿。Janus 只请求读邮件的权限", "Send, reply, forward, delete, label, draft. Janus asks only to read mail"),
                ),
                "steps": steps(&[Step::About, Step::Client, Step::Login, Step::Reads, Step::Preview], l),
            },
            {
                "preset": Preset::Notion,
                "name": "Notion",
                "sub": if has(Preset::Notion) { tr!(l, "再加一个工作区", "Another workspace") } else { tr!(l, "你最近看过或改过的页", "Pages you recently viewed or edited") },
                "title": tr!(l, "连接 Notion", "Connect Notion"),
                "lead": tr!(l, "Notion 官方的 MCP 服务器 · 只读", "Notion’s own MCP server · read-only"),
                "say": say(
                    tr!(l, "你最近看过或改过的页", "Pages you recently viewed or edited"),
                    tr!(l, "Notion 官方的服务器 mcp.notion.com，数据本来就在 Notion", "Notion’s own server mcp.notion.com; the data is Notion’s already"),
                    egress_line(&Connector::sample(Preset::Notion), l),
                    tr!(l, "建页、改页、评论、移动页面。服务器有这些工具，Janus 只开只读的", "Create, edit, comment on or move pages. The server has such tools; Janus opens only read-only ones"),
                ),
                "steps": steps(&[Step::About, Step::Login, Step::Reads, Step::Preview], l),
            },
            {
                "preset": Preset::Custom,
                "name": tr!(l, "远程 MCP 服务器…", "Remote MCP server…"),
                "sub": tr!(l, "HTTP 或 SSE", "HTTP or SSE"),
                "title": tr!(l, "添加远程 MCP 服务器", "Add a remote MCP server"),
                "lead": tr!(l, "只支持远程服务器：Streamable HTTP 或 SSE", "Remote servers only: Streamable HTTP or SSE"),
                "say": [
                    { "k": l.pick("发给", "Sent to"), "v": format!("{model}：{}", egress_line(&Connector::sample(Preset::Custom), l)) },
                    { "k": l.pick("不会", "Never"), "v": tr!(l, "调用会改东西的工具：只有服务器标了只读的才能勾", "Call tools that change things: only those the server marks read-only can be chosen"), "no": true },
                ],
                "steps": steps(&[Step::Address, Step::Check, Step::Tools, Step::Use], l),
            },
        ]))
    }

    /// Who the steward knows the person to be, and the rules of what it never reads, for the
    /// settings' privacy section and the context page.
    pub(crate) fn privacy_view(&self, s: &Settings, clock: &Clock, l: Lang) -> Result<Value> {
        let (midnight, _) = clock.today();
        let me: Vec<Value> = self
            .steward_me(s)?
            .into_iter()
            .map(|(text, from)| {
                json!({
                    "text": text,
                    "from": from.clone().unwrap_or_else(|| tr!(l, "你加的", "Added by you")),
                    "auto": from.is_some(),
                })
            })
            .collect();
        let mut stopped: Vec<(String, usize)> = vec![];
        for (src, _) in self.connector_sources()? {
            let n = self
                .db
                .skipped(&src.id, midnight, 10_000)?
                .iter()
                .filter(|k| matches!(serde_json::from_value::<Why>(k.why.clone()), Ok(Why::Never { .. })))
                .count();
            if n > 0 {
                stopped.push((src.name.clone(), n));
            }
        }
        let total: usize = stopped.iter().map(|(_, n)| n).sum();
        Ok(json!({
            "me": me,
            "builtin": Builtin::ALL.iter().map(|&b| json!({
                "builtin": b, "label": b.label(l), "sub": b.sub(l), "on": !s.never_off.contains(&b),
            })).collect::<Vec<_>>(),
            "never": s.never.iter().map(|r| json!({
                "kind": r.kind,
                "text": r.text,
                "line": r.line(l),
                "sub": match r.kind {
                    RuleKind::Sender => tr!(l, "你加的 · 发件人", "Yours · sender"),
                    RuleKind::Domain => tr!(l, "你加的 · 发件人域名", "Yours · sender’s domain"),
                    RuleKind::Word => tr!(l, "你加的 · 标题或正文", "Yours · title or text"),
                },
            })).collect::<Vec<_>>(),
            "kinds": RuleKind::ALL.iter().map(|&k| json!({ "kind": k, "label": match k {
                RuleKind::Sender => tr!(l, "发件人", "Sender"),
                RuleKind::Domain => tr!(l, "发件人域名", "Sender’s domain"),
                RuleKind::Word => tr!(l, "关键词", "Word"),
            } })).collect::<Vec<_>>(),
            "stopped": (total > 0).then(|| tr!(l, "今天挡住了 {total} 条：{}", "Stopped {total} today: {}",
                stopped.iter().map(|(n, c)| format!("{n} {c}")).collect::<Vec<_>>().join(" · "))),
        }))
    }

    /// Save what the person set of privacy; what the rules stop applies from the next collection.
    pub fn save_steward_privacy(&self, ask: PrivacyAsk) -> Result<Value> {
        let _acting = self.steward.acting.lock().unwrap();
        let mut s = self.steward_settings()?;
        if let Some(off) = ask.never_off {
            s.never_off = Builtin::ALL.iter().copied().filter(|b| off.contains(b)).collect();
        }
        if let Some(never) = ask.never {
            let mut rules: Vec<NeverRule> = vec![];
            for r in never {
                let rule = NeverRule::tidy(r.kind, &r.text).context("规则是空的")?;
                if !rules.contains(&rule) {
                    rules.push(rule);
                }
            }
            s.never = rules;
        }
        if let Some(me) = ask.me {
            let mut kept: Vec<String> = vec![];
            for m in me.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
                if m.chars().count() > 100 {
                    bail!("太长了：{m}");
                }
                if !kept.iter().any(|k| k.eq_ignore_ascii_case(m)) {
                    kept.push(m.to_string());
                }
            }
            s.me = kept;
        }
        self.db.replace(&s, crate::util::now_ms())?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Collect the kind source `id` skipped for `why` from now on.
    pub fn allow_skipped(&self, id: &str, ask: AllowAsk) -> Result<Value> {
        let _acting = self.steward.acting.lock().unwrap();
        let mut s = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        let c = s.connector.as_mut().context("这个信息源不是连接的账号")?;
        if matches!(ask.why, Why::Never { .. }) {
            bail!("「永远不读」的规则在「设置 › 管家 › 隐私」里改");
        }
        ask.why.allow(c);
        self.db.replace(&s, crate::util::now_ms())?;
        self.steward_changed();
        Ok(json!({ "ok": true, "line": tr!(self.language(), "从下一次收集起生效", "From the next collection on") }))
    }

    /// What a preview found, as the sheet shows it: how many would come in, how many would be
    /// skipped and why, and a few that would come in.
    pub(crate) fn preview_view(&self, c: &Connector, found: Vec<Found>) -> Result<Value> {
        let l = self.language();
        let sorted = self.sort_out("", c, found)?;
        let mut kept = vec![];
        let mut parts: Vec<(String, usize)> = vec![];
        for (f, o) in &sorted {
            match o {
                Outcome::Keep(_) => kept.push(f),
                Outcome::Skip(why) => {
                    let label = why.label(l);
                    match parts.iter_mut().find(|(p, _)| *p == label) {
                        Some((_, n)) => *n += 1,
                        None => parts.push((label, 1)),
                    }
                }
            }
        }
        let skip: usize = parts.iter().map(|(_, n)| n).sum();
        Ok(json!({
            "line": tr!(l, "按现在的设置，最近 7 天：收进 {}，跳过 {skip}", "As set now, the last 7 days: {} in, {skip} skipped", kept.len()),
            "in": kept.len(),
            "parts": parts.iter().map(|(label, n)| json!({ "label": label, "count": n })).collect::<Vec<_>>(),
            "samples": kept.iter().take(3).map(|f| json!({ "title": f.title, "meta": f.meta })).collect::<Vec<_>>(),
            "note": tr!(l, "第一遍收最近 7 天、最多 200 条，之后只收新的。规则以后在卡片上随时能改。", "The first pass takes the last 7 days, at most 200; after that only what is new. Change the rules on the card any time."),
        }))
    }

    /// What a reply looked into, as tags under it: 「查了 GitHub 2 次」.
    pub(crate) fn looked_tags(&self, looked: &[crate::db::Looked], sources: &[Source], l: Lang) -> Vec<Value> {
        looked
            .iter()
            .map(|x| {
                let s = sources.iter().find(|s| s.id == x.source);
                let name = s.map_or_else(|| tr!(l, "已移除的来源", "a removed source"), |s| s.name.clone());
                json!({
                    "source": x.source,
                    "preset": s.and_then(|s| s.connector.as_ref()).map(|c| c.preset),
                    "line": tr!(l, "查了 {name} {} 次", "Looked into {name} {} times", x.count),
                })
            })
            .collect()
    }
}

impl Connector {
    /// A preset's connector as first set up: what its sheet describes.
    fn sample(preset: Preset) -> Connector {
        Connector {
            preset,
            url: String::new(),
            transport: super::Transport::Http,
            login: preset.login(),
            header: String::new(),
            uses: if preset == Preset::Custom { Use::Lookup } else { Use::Collect },
            tools: vec![],
            known: vec![],
            read_only: vec![],
            account: String::new(),
            me: vec![],
            reads: preset.default_reads(),
            titles_only: false,
            both: vec![],
            signed_at: 0,
        }
    }
}
