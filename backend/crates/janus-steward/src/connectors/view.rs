//! What the app shows of the connectors, in the person's language: each one's card (how it
//! stands, what the person wants of it, what came in and what was skipped, what goes to the
//! model, its tools and account), the presets to connect, and who the steward knows the person
//! to be. The app only lays it out.

use super::{CollectEvery, Connector, Fault, Preset, Use};
use crate::Steward;
use crate::sources::Collected;
use crate::store::StewardDb;
use crate::store::{Item, Skipped};
use crate::{Settings, Source};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::problem::{Problem, account};
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::wire_enum;
use serde::Deserialize;
use serde_json::{Value, json};

/// How many items and skipped things a card lists.
const RECENT: usize = 3;
const SKIPPED: usize = 20;

/// What the sheet and the card show of what the person wants of an account: the text, what its
/// preset wants at first, and what the text is for.
pub(super) fn want_view(c: &Connector, l: Lang) -> Value {
    json!({
        "text": c.want,
        "default": c.preset.default_want(l),
        "note": tr!(
            l,
            "收集的 Agent 不是先全收再过滤：它照这段话用账号的只读工具去查，再一条条决定收还是跳过。写清去哪找（仓库、项目、发件人）、要什么、不要什么。它只收进来写一句摘要，不替你处理。改了从下一次收集起生效。",
            "The collecting agent doesn’t take everything and filter it: it looks things up with the account’s read-only tools by this, then keeps or skips each. Say where to look (repositories, projects, senders) and what you want and don’t. It only collects and writes a summary; it doesn’t act for you. A change counts from the next collection."
        ),
    })
}

/// How often an account is collected, picked on its card: the choice, the choices, and what a
/// change does.
fn every_view(c: &Connector, l: Lang) -> Value {
    json!({
        "every": c.every,
        "label": tr!(l, "多久收一次", "How often"),
        "choices": CollectEvery::ALL.iter().map(|&e| json!({ "every": e, "label": e.label(l) })).collect::<Vec<_>>(),
        "note": tr!(
            l,
            "每收一次，收集的 Agent 都要调用模型。改了从下一次收集起生效；「现在收一遍」不受它限制。",
            "Each collection runs the collecting agent, which calls the model. A change counts from the next collection; Collect Now doesn’t wait for it."
        ),
    })
}

/// How an app on this Mac is read, in a line: its fixed rules.
fn rules_line(p: Preset, l: Lang) -> String {
    match p {
        Preset::Calendar => tr!(
            l,
            "过去一天和之后两周的日程；不收拒绝了的邀请和订阅的日历",
            "Events from a day ago to two weeks on; not invitations declined nor subscribed calendars"
        ),
        Preset::Reminders => {
            tr!(l, "没完成的提醒和最近 7 天完成的", "Open reminders, and those done in the last 7 days")
        }
        Preset::Notes => tr!(l, "最近改过的备忘录，空的不收", "Notes changed lately, but empty ones"),
        _ => String::new(),
    }
}

/// What `c` collects, in a line: an app's rules, or that it is only looked into. None for an
/// account collected (the card shows what the person wants of it, to change in place) and for a
/// server of the person's own (its switch says how it is used).
fn collects_line(c: &Connector, l: Lang) -> Option<String> {
    match (c.uses, c.preset) {
        (_, Preset::Custom) => None,
        (Use::Lookup, _) => {
            Some(tr!(l, "不收东西，回答时用你勾的工具查", "Collects nothing; looks things up with the tools you chose"))
        }
        (Use::Collect, p) if p.is_account() => None,
        (Use::Collect, p) => Some(rules_line(p, l)),
    }
}

/// How a server of the person's own is used, switched on its card: only looked into while
/// answering, or collected from too.
fn use_switch(c: &Connector, l: Lang) -> Option<Value> {
    let collect = c.uses == Use::Collect;
    (c.preset == Preset::Custom).then(|| {
        json!({
            "collect": collect,
            "label": tr!(l, "也收", "Collect too"),
            "line": if collect {
                tr!(l, "也收：收集的 Agent 定时照「想收什么」用勾上的工具去查、去收", "Collected too: the collecting agent looks with the tools you ticked, by what you want, on a schedule")
            } else {
                tr!(l, "只查不收：回答你时用勾上的工具查", "Look up only: the tools you ticked are used when answering you")
            },
        })
    })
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
    match c.preset {
        Preset::Gmail => tr!(
            l,
            "收集时，搜到的邮件的发件人、收件人、标题和时间，以及它读的邮件正文",
            "When collecting: the sender, recipients, subject and time of the mail it finds, and the text of the mail it reads"
        ),
        Preset::Github | Preset::Notion | Preset::Custom => {
            tr!(l, "收集时，它调用的只读工具返回的内容", "When collecting: what the read-only tools it calls return")
        }
        Preset::Calendar => tr!(
            l,
            "标题、时间、地点、日历名、参加人数和组织者、备注前 1500 字",
            "Title, time, place, calendar, how many attend and who organizes, the first 1500 characters of its notes"
        ),
        Preset::Reminders => tr!(
            l,
            "标题、清单、截止时间、是否完成、备注前 1500 字",
            "Title, list, due date, whether done, the first 1500 characters of its notes"
        ),
        Preset::Notes => {
            tr!(l, "标题、文件夹、修改时间、正文前 1500 字", "Title, folder, when changed, the first 1500 characters")
        }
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
        /// A mail address and its app password.
        Password = "password",
        /// macOS's permission to read an app on this Mac.
        Allow = "allow",
        /// Signing in in the browser.
        Login = "login",
        /// What the person wants collected from an account, in their words.
        Want = "want",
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
        Step::Password => tr!(l, "应用专用密码", "App password"),
        Step::Allow => tr!(l, "允许访问", "Allow"),
        Step::Login => tr!(l, "登录", "Sign in"),
        Step::Want => tr!(l, "想收什么", "What to collect"),
        Step::Preview => tr!(l, "预览", "Preview"),
        Step::Address => tr!(l, "地址", "Address"),
        Step::Check => tr!(l, "检测", "Check"),
        Step::Tools => tr!(l, "工具", "Tools"),
        Step::Use => tr!(l, "怎么用", "How to use"),
    };
    json!(of.iter().map(|&s| json!({ "key": s, "label": label(s) })).collect::<Vec<_>>())
}

/// A thing a collection skipped that the person wants collected from then on, by its key.
#[derive(Deserialize)]
pub struct CollectKindAsk {
    pub key: String,
}

/// What the person sets of privacy: who they are.
#[derive(Deserialize)]
pub struct PrivacyAsk {
    pub me: Vec<String>,
}

/// What `fault` of connector `c` (source `id`), whose last collection said `error`, means and what
/// to do.
pub(crate) fn connector_problem(
    id: &str,
    c: &Connector,
    fault: Fault,
    error: Option<&anyhow::Error>,
    l: Lang,
) -> Problem {
    // The account was reached and the model was not: what it says is of that.
    if let (Fault::Down, Some(p)) = (fault, error.and_then(|e| e.downcast_ref::<Problem>())) {
        return p.clone();
    }
    let name = c.preset.name(l);
    let error = &error.map(|e| format!("{e:#}")).unwrap_or_default();
    let at = (janus_base::problem::Place::StewardSources, Some(id));
    match fault {
        Fault::Login if c.way == super::Way::Apple => Problem::user(
            tr!(l, "macOS 没有允许 Janus 读{name}", "macOS doesn't allow Janus to read {name}"),
            l.pick(
                "到「系统设置 › 隐私与安全性」里允许 Janus，再回来点「再检查一次」。",
                "Allow Janus in System Settings › Privacy & Security, then come back and choose Check Again.",
            ),
        ),
        Fault::Login => account::signed_out(&name, at.0, at.1, l).detail(error),
        Fault::Limited => account::limited(&name, at.0, at.1, l).detail(error),
        Fault::Down => account::failed(error, &name, l)
            .unwrap_or_else(|| Problem::unknown(tr!(l, "{name} 没连上", "Couldn't reach {name}"), error, l)),
    }
}

impl Steward {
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
        let busy = self.state.sources.is_held(&s.id);
        let signed_in = self.connector_signed(&s.id, c.login());
        let fault = if signed_in { got.and_then(Collected::fault) } else { Some(Fault::Login) };
        let listed = self.state.connectors.tools.lock().unwrap().get(&s.id).cloned();
        let fresh: Vec<String> = listed
            .iter()
            .flatten()
            .filter(|t| t.read_only && !c.known.contains(&t.name))
            .map(|t| t.name.clone())
            .collect();
        let looked_today: usize = self
            .k
            .db
            .messages(midnight)?
            .iter()
            .flat_map(|m| m.looked.iter())
            .filter(|x| x.source == s.id)
            .map(|x| x.count)
            .sum();
        let when = got.map(|g| clock.date_time_within(g.at, l));
        let system = c.way == super::Way::Apple;
        let (kind, label, line) = match (s.enabled, fault) {
            (false, _) => (
                "off",
                tr!(l, "暂停", "Paused"),
                tr!(l, "暂停了：不收也不查", "Paused: neither collected nor looked into"),
            ),
            (_, Some(Fault::Login)) if system => (
                "login",
                tr!(l, "需要允许", "Allow"),
                tr!(
                    l,
                    "macOS 没有允许 Janus 读{} · {count} 条留着",
                    "macOS doesn’t allow Janus to read {} · {count} items kept",
                    c.preset.name(l)
                ),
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
                    got.and_then(|g| g.said()).unwrap_or_default()
                ),
            ),
            // The account was reached; the model was not (`connector_problem`).
            (_, Some(Fault::Down)) if got.and_then(Collected::error).is_some_and(|e| e.is::<Problem>()) => (
                "down",
                tr!(l, "没收成", "Not collected"),
                tr!(
                    l,
                    "{} 没收成：{}",
                    "Not collected {}: {}",
                    when.clone().unwrap_or_default(),
                    got.and_then(|g| g.said()).unwrap_or_default()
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
                    got.and_then(|g| g.said()).unwrap_or_default()
                ),
            ),
            // Before Janus restarted: what went wrong was not kept, only that it is collected again.
            _ if c.uses == Use::Collect && !busy && got.is_some_and(Collected::came_to_nothing) => (
                "down",
                tr!(l, "没收成", "Not collected"),
                match self
                    .k
                    .db
                    .checks()?
                    .get(&s.id)
                    .map(|k| self.next_check(c, k))
                    .filter(|at| *at > janus_base::util::now_ms())
                {
                    Some(at) => tr!(
                        l,
                        "{} 没收成，{} 再收",
                        "Didn’t go through {}; collected again {}",
                        when.clone().unwrap_or_default(),
                        clock.date_time_within(at, l)
                    ),
                    None => tr!(
                        l,
                        "{} 没收成，马上再收一次",
                        "Didn’t go through {}; collected again shortly",
                        when.clone().unwrap_or_default()
                    ),
                },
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
                    0 => tr!(l, "只查不收 · 今天还没查过", "Look up only · not today yet"),
                    n => tr!(l, "只查不收 · 今天查过 {n} 次", "Look up only · {n} times today"),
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
                    Some(w) => tr!(l, "{count} 条 · {w} 看过", "{count} items · looked {w}"),
                    None => tr!(l, "{count} 条 · 等下一次收", "{count} items · next collection soon"),
                } + &if c.preset.is_account() {
                    tr!(l, " · {}收一次", " · collected {}", c.every.words(l))
                } else {
                    String::new()
                },
            ),
        };
        // What a fault means and what to do, for the card to show under its line.
        let error = got.and_then(Collected::error).map(|e| e.as_ref());
        let problem = fault.filter(|_| s.enabled).map(|fault| connector_problem(&s.id, c, fault, error, l));
        // What was skipped this week, newest first, each with collecting its kind from then on.
        let skipped: Vec<Value> = self
            .k
            .db
            .skipped(&s.id, 0, SKIPPED)?
            .iter()
            .map(|k| {
                json!({
                    "key": k.key,
                    "title": k.title,
                    "reason": k.reason,
                    "when": clock.date_time(k.at, l),
                    "collectKind": tr!(l, "以后收这类", "Collect These"),
                })
            })
            .collect();
        let recent: Vec<Value> = self
            .k.db
            .latest_items(&s.id, RECENT)?
            .iter()
            .map(|it| json!({ "title": it.title, "meta": format!("{} · {}", item_meta(it), clock.date_time(it.at, l)), "link": it.link }))
            .collect();
        let on: Vec<&String> = c.tools.iter().filter(|t| c.read_only.contains(t)).collect();
        let off = c.known.len().saturating_sub(c.read_only.len());
        let signed = match (c.signed_at, system) {
            (0, _) => String::new(),
            (at, true) => tr!(l, "{} 允许", "allowed {}", clock.date_time_within(at, l)),
            (at, false) => tr!(l, "{} 登录", "signed in {}", clock.date_time_within(at, l)),
        };
        Ok(json!({
            "preset": c.preset,
            "account": c.account,
            "status": { "kind": kind, "label": label, "line": line, "tone": status_tone(kind), "alert": status_alerts(kind), "problem": problem },
            "collects": collects_line(c, l),
            "use": use_switch(c, l),
            "want": (c.uses == Use::Collect && c.preset.is_account()).then(|| want_view(c, l)),
            "every": (c.uses == Use::Collect && c.preset.is_account()).then(|| every_view(c, l)),
            "today": (c.uses == Use::Collect).then(|| json!({
                "line": tr!(l, "今天收进 {today} 条", "{today} in today"),
                "skipped": skipped,
                "skippedNote": tr!(l, "收集的 Agent 最近 7 天看过但没收的。「以后收这类」会在「想收什么」后面加一句。", "What the collecting agent read but left in the last 7 days. “Collect these” adds a sentence to what you want."),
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
            // macOS's permission is taken back in System Settings, not by signing out.
            "canSignOut": !system,
            "signInAgain": if system { tr!(l, "重新允许", "Allow again") } else { tr!(l, "重新登录", "Sign in again") },
            "revoke": if system {
                tr!(l, "要收回授权，到{}里关掉 Janus。", "To take the permission back, turn Janus off in {}.", c.preset.revoke_where(l))
            } else {
                tr!(l, "服务那边的授权要你自己撤销：{}。", "Revoke its access on the service yourself: {}.", c.preset.revoke_where(l))
            },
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
        let mut presets = json!([
            {
                "preset": Preset::Github,
                "name": "GitHub",
                "sub": if has(Preset::Github) { tr!(l, "再加一个账号", "Another account") } else { tr!(l, "通知、issue、PR", "Notifications, issues, PRs") },
                "title": tr!(l, "连接 GitHub", "Connect GitHub"),
                "lead": tr!(l, "GitHub 官方的 MCP 服务器 · 只读", "GitHub’s own MCP server · read-only"),
                "say": say(
                    tr!(l, "你在「想收什么」里写的；先写好的是提到你的、请你审的、指派给你的、你参与的。收集的 Agent 用只读工具去找", "What you write under What to collect; to start with, mentions, review requests, assignments, threads you’re in. The collecting agent looks with read-only tools"),
                    tr!(l, "GitHub 官方的服务器 api.githubcopilot.com，数据本来就在 GitHub", "GitHub’s own server api.githubcopilot.com; the data is GitHub’s already"),
                    egress_line(&Connector::sample(Preset::Github), l),
                    tr!(l, "评论、合并、关 issue、改代码。Janus 只请求读通知的权限，服务器的工具只开只读的", "Comment, merge, close issues, change code. Janus asks only to read notifications, and opens only the server’s read-only tools"),
                ),
                "steps": steps(&[Step::About, Step::Login, Step::Want, Step::Preview], l),
            },
            {
                "preset": Preset::Gmail,
                "name": "Gmail",
                "sub": if has(Preset::Gmail) { tr!(l, "再加一个账号", "Another account") } else { tr!(l, "收件箱「主要」和你发出的", "Primary inbox and sent mail") },
                "title": tr!(l, "连接 Gmail", "Connect Gmail"),
                "lead": tr!(l, "用邮箱和应用专用密码 · 只读", "With your address and an app password · read-only"),
                "say": say(
                    tr!(l, "你在「想收什么」里写的；先写好的是收件箱「主要」里的邮件和你发出的邮件。收集的 Agent 用 Gmail 的搜索去找", "What you write under What to collect; to start with, mail in the Primary inbox and mail you sent. The collecting agent looks with Gmail’s search"),
                    tr!(l, "Google 的邮件服务器 imap.gmail.com（IMAP），数据本来就在 Google", "Google’s mail server imap.gmail.com (IMAP); the data is Google’s already"),
                    egress_line(&Connector::sample(Preset::Gmail), l),
                    tr!(l, "发信、回复、删除、改标签。Janus 只看不改，连「已读」都不会标", "Send, reply, delete or label. Janus only looks, and doesn’t even mark mail read"),
                ),
                "steps": steps(&[Step::About, Step::Password, Step::Want, Step::Preview], l),
            },
            {
                "preset": Preset::Notion,
                "name": "Notion",
                "sub": if has(Preset::Notion) { tr!(l, "再加一个工作区", "Another workspace") } else { tr!(l, "你最近看过或改过的页", "Pages you recently viewed or edited") },
                "title": tr!(l, "连接 Notion", "Connect Notion"),
                "lead": tr!(l, "Notion 官方的 MCP 服务器 · 只读", "Notion’s own MCP server · read-only"),
                "say": say(
                    tr!(l, "你在「想收什么」里写的；先写好的是你最近看过或改过的页。收集的 Agent 用只读工具去找", "What you write under What to collect; to start with, pages you recently viewed or edited. The collecting agent looks with read-only tools"),
                    tr!(l, "Notion 官方的服务器 mcp.notion.com，数据本来就在 Notion", "Notion’s own server mcp.notion.com; the data is Notion’s already"),
                    egress_line(&Connector::sample(Preset::Notion), l),
                    tr!(l, "建页、改页、评论、移动页面。服务器有这些工具，Janus 只开只读的", "Create, edit, comment on or move pages. The server has such tools; Janus opens only read-only ones"),
                ),
                "steps": steps(&[Step::About, Step::Login, Step::Want, Step::Preview], l),
            },
            {
                "preset": Preset::Calendar,
                "name": tr!(l, "日历", "Calendar"),
                "sub": tr!(l, "今天前后两周的日程", "Events around the next two weeks"),
                "title": tr!(l, "连接日历", "Connect Calendar"),
                "lead": tr!(l, "这台 Mac 上的日历 · 只读", "Calendar on this Mac · read-only"),
                "say": say(
                    tr!(l, "过去一天和之后两周的日程：标题、时间、地点、参加人数、备注", "Events from a day ago to two weeks on: title, time, place, attendance, notes"),
                    tr!(l, "macOS 的日历数据（EventKit），macOS 先问你允不允许；不经过别的服务器", "macOS’s calendar data (EventKit), once macOS asks you; no other server"),
                    egress_line(&Connector::sample(Preset::Calendar), l),
                    tr!(l, "建、改、删日程或回复邀请；不读通讯录", "Create, change or delete events, or answer invitations; it doesn’t read Contacts"),
                ),
                "steps": steps(&[Step::About, Step::Allow, Step::Preview], l),
            },
            {
                "preset": Preset::Reminders,
                "name": tr!(l, "提醒事项", "Reminders"),
                "sub": tr!(l, "没完成的和最近完成的", "Open, and done lately"),
                "title": tr!(l, "连接提醒事项", "Connect Reminders"),
                "lead": tr!(l, "这台 Mac 上的提醒事项 · 只读", "Reminders on this Mac · read-only"),
                "say": say(
                    tr!(l, "没完成的提醒和最近 7 天完成的：标题、清单、截止时间、备注", "Open reminders and those done in the last 7 days: title, list, due date, notes"),
                    tr!(l, "macOS 的提醒事项数据（EventKit），macOS 先问你允不允许；不经过别的服务器", "macOS’s reminders data (EventKit), once macOS asks you; no other server"),
                    egress_line(&Connector::sample(Preset::Reminders), l),
                    tr!(l, "新建、勾掉、改或删提醒", "Create, complete, change or delete reminders"),
                ),
                "steps": steps(&[Step::About, Step::Allow, Step::Preview], l),
            },
            {
                "preset": Preset::Notes,
                "name": tr!(l, "备忘录", "Notes"),
                "sub": tr!(l, "最近改过的备忘录", "Notes changed lately"),
                "title": tr!(l, "连接备忘录", "Connect Notes"),
                "lead": tr!(l, "这台 Mac 上的备忘录 · 只读", "Notes on this Mac · read-only"),
                "say": say(
                    tr!(l, "最近改过的备忘录：标题、文件夹、正文", "Notes changed lately: title, folder, text"),
                    tr!(l, "macOS 的「备忘录」应用（Apple Events），macOS 先问你允不允许；不经过别的服务器", "macOS’s Notes app (Apple Events), once macOS asks you; no other server"),
                    egress_line(&Connector::sample(Preset::Notes), l),
                    tr!(l, "读加了密码的备忘录和「最近删除」；新建、改或删备忘录", "Read locked notes or Recently Deleted; create, change or delete notes"),
                ),
                "steps": steps(&[Step::About, Step::Allow, Step::Preview], l),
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
        ]);
        if !self.k.cfg.features.apple_apps
            && let Some(all) = presets.as_array_mut()
        {
            all.retain(|p| p["preset"].as_str().and_then(Preset::parse).is_some_and(|p| !p.on_this_mac()));
        }
        Ok(presets)
    }

    /// Who the steward knows the person to be, for the settings' privacy section and the context
    /// page.
    pub(crate) fn privacy_view(&self, s: &Settings, l: Lang) -> Result<Value> {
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
        Ok(json!({ "me": me }))
    }

    /// Save who the person says they are.
    pub fn save_steward_privacy(&self, ask: PrivacyAsk) -> Result<Value> {
        let _acting = self.state.acting.lock().unwrap();
        let mut s = self.steward_settings()?;
        let mut kept: Vec<String> = vec![];
        for m in ask.me.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
            if m.chars().count() > 100 {
                bail!("太长了：{m}");
            }
            if !kept.iter().any(|k| k.eq_ignore_ascii_case(m)) {
                kept.push(m.to_string());
            }
        }
        s.me = kept;
        self.k.db.put_app_setting(&s, janus_base::util::now_ms())?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Collect the kind of what source `id` skipped as `ask.key` from then on: a sentence added to
    /// what the person wants of it, and the skipped thing no longer listed.
    pub fn collect_kind(&self, id: &str, ask: CollectKindAsk) -> Result<Value> {
        let _acting = self.state.acting.lock().unwrap();
        let l = self.k.language();
        let mut s = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
        let skipped = self.k.db.skipped(id, 0, SKIPPED)?;
        let k = skipped.iter().find(|k| k.key == ask.key).context("这一条已经不在跳过的列表里了")?;
        let c = s.connector_mut().context("这个信息源不是连接的账号")?;
        let more = tr!(
            l,
            "像「{}」这类也要收（之前因为「{}」跳过了）。",
            "Collect things like “{}” too (skipped before because: {}).",
            k.title,
            k.reason
        );
        c.want = super::checked_want(&format!("{}{}{more}", c.want.trim_end(), l.pick("", " ")))?;
        self.k.db.replace(&s, janus_base::util::now_ms())?;
        self.k.db.forget_skipped(id, &ask.key)?;
        self.steward_changed();
        Ok(json!({ "ok": true, "line": tr!(l, "从下一次收集起生效", "From the next collection on") }))
    }

    /// What a preview found, as the sheet shows it: how many would come in and be skipped, a few
    /// of each, and what happens next.
    pub(crate) fn preview_view(&self, c: &Connector, kept: &[Item], skipped: &[Skipped]) -> Result<Value> {
        let l = self.k.language();
        let (n, skip) = (kept.len(), skipped.len());
        let every = c.every.words(l);
        let (line, note) = match c.preset {
            Preset::Calendar => (
                tr!(l, "过去一天和之后两周：收进 {n}", "A day back and two weeks on: {n} in"),
                tr!(
                    l,
                    "之后{every}看一遍这段时间的日程，改了的跟着更新。",
                    "After that it looks at these weeks {every} and follows changes."
                ),
            ),
            Preset::Reminders => (
                tr!(l, "收进 {n}", "{n} in"),
                tr!(
                    l,
                    "之后{every}看一遍，新的和改了的跟着更新。",
                    "After that it looks {every} and follows what is new or changed."
                ),
            ),
            Preset::Notes => (
                tr!(l, "最近 7 天：收进 {n}", "The last 7 days: {n} in"),
                tr!(l, "之后{every}收一次改过的。", "After that it collects what changed {every}."),
            ),
            _ => (
                tr!(l, "最近 7 天：收进 {n}，跳过 {skip}", "The last 7 days: {n} in, {skip} skipped"),
                tr!(
                    l,
                    "这次预览让收集的 Agent 跑了一遍，调用了一次模型，结果没有存下。连上之后{every}收一次新的；多久收一次和「想收什么」在卡片上随时能改。",
                    "This preview ran the collecting agent once, which called the model; nothing was kept. Once connected it collects what is new {every}; change how often and what you want on the card any time."
                ),
            ),
        };
        Ok(json!({
            "line": line,
            "in": n,
            "samples": kept.iter().take(3).map(|it| json!({ "title": it.title, "meta": item_meta(it) })).collect::<Vec<_>>(),
            "skipped": skipped.iter().take(3).map(|k| json!({ "title": k.title, "reason": k.reason })).collect::<Vec<_>>(),
            "note": note,
        }))
    }

    /// What a reply looked into, as tags under it: 「查了 GitHub 2 次」.
    pub(crate) fn looked_tags(&self, looked: &[crate::store::Looked], sources: &[Source], l: Lang) -> Vec<Value> {
        looked
            .iter()
            .map(|x| {
                let s = sources.iter().find(|s| s.id == x.source);
                let name = s.map_or_else(|| tr!(l, "已移除的来源", "a removed source"), |s| s.label(l));
                json!({
                    "source": x.source,
                    "preset": s.and_then(|s| s.connector()).map(|c| c.preset),
                    "line": tr!(l, "查了 {name} {} 次", "Looked into {name} {} times", x.count),
                })
            })
            .collect()
    }
}

impl Connector {
    /// A preset's connector as first set up: what its sheet describes.
    pub(crate) fn sample(preset: Preset) -> Connector {
        Connector {
            preset,
            url: String::new(),
            way: preset.way(),
            uses: if preset == Preset::Custom { Use::Lookup } else { Use::Collect },
            tools: vec![],
            known: vec![],
            read_only: vec![],
            account: String::new(),
            me: vec![],
            want: String::new(),
            signed_at: 0,
            every: preset.default_every(),
        }
    }
}

/// The colour a connector's status (`kind`) is drawn in.
fn status_tone(kind: &str) -> Tone {
    match kind {
        "ok" | "lookup" => Tone::Green,
        "first" => Tone::Blue,
        "login" | "down" => Tone::Red,
        "limited" | "newTools" => Tone::Amber,
        _ => Tone::Gray,
    }
}

/// Whether a connector's status (`kind`) asks for the person: its card is tinted.
fn status_alerts(kind: &str) -> bool {
    matches!(kind, "login" | "down" | "limited" | "newTools")
}

/// An item in a few words, for a card or a preview: what a collection said of it, else the first
/// line of its text.
fn item_meta(it: &Item) -> String {
    let line = if it.summary.is_empty() { it.body.lines().next().unwrap_or_default() } else { &it.summary };
    janus_base::text::one_line(line, 60)
}
