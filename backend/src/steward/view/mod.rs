//! What the app shows of the steward, written here in the person's language: where setting it up
//! stands, today (the brief, follow-ups with the team each can go to, what it did), the conversation, the sources, the wiki
//! and the activity. The app only lays it out.
// @project-doc docs/interfaces/20261206-http_api_steward.md#steward

use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::problem::Problem;
use crate::base::text::Clock;
use crate::steward::agent::work::Job;
use crate::steward::sidecar::Install;
use crate::steward::store::activity::{Activity, ActivityData, ActivityKind};
use crate::steward::store::wechat::WechatDelivery;
use crate::steward::store::{MessageKind, Via};
use crate::steward::wiki::store::Author;
use crate::steward::{Source, SourceKind};
use anyhow::Result;
use serde_json::{Value, json};

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How many activity rows and conversation messages the view carries.
const ACTIVITY_MAX: usize = 100;
const MESSAGES_DAYS: i64 = 7;

/// What activity row `e` says it did. Whether it can be undone now is `App::undo_blocked`.
fn activity_line(e: &Activity, l: Lang) -> String {
    match &e.data {
        ActivityData::Wiki(w) => {
            let who = match w.author {
                Author::Steward => tr!(l, "改了", "Changed"),
                Author::Person | Author::Relayed => tr!(l, "你改了", "You changed"),
                Author::Sync => tr!(l, "同步了", "Synced"),
            };
            let page = crate::steward::wiki::store::title(&w.page);
            tr!(l, "{who}「{page}」：{}", "{who} {page}: {}", w.line)
        }
        ActivityData::Suggested(g) => {
            tr!(l, "建议改你在「{}」里写的：{}", "Suggested changing what you wrote in {}: {}", g.page, g.text)
        }
        ActivityData::FollowUp(f) => tr!(l, "记了一条跟进：{}", "Noted a follow-up: {}", f.text),
        ActivityData::FollowUpChanged(c) => {
            tr!(l, "改了跟进「{}」：{}", "Changed the follow-up \"{}\": {}", c.text, c.why)
        }
        ActivityData::FollowUpClosed(c) => {
            tr!(l, "关掉了跟进「{}」：{}", "Closed the follow-up \"{}\": {}", c.text, c.why)
        }
        ActivityData::Organized(o) => tr!(l, "归纳了 {} 条新内容", "Organized {} new items", o.count),
        ActivityData::Revisited(r) => match r.changed {
            0 => tr!(l, "回看了 Wiki：没有要改的", "Revisited the wiki: nothing needed changing"),
            n => tr!(l, "回看了 Wiki：改了 {n} 处", "Revisited the wiki: {n} changes"),
        },
        ActivityData::Collected(c) => match c.skipped {
            0 => tr!(l, "收集了「{}」：收进 {} 条", "Collected {}: kept {}", c.name, c.kept),
            n => tr!(l, "收集了「{}」：收进 {} 条，没收 {n} 条", "Collected {}: kept {}, left {n}", c.name, c.kept),
        },
        // The brief's title needs the clock: `log_page` writes this row.
        ActivityData::Brief(_) => String::new(),
        ActivityData::Dispatched(d) => tr!(l, "交给「{}」团队：{}", "Dispatched to the {} team: {}", d.team, d.goal),
        ActivityData::Drafted(d) => tr!(
            l,
            "起草了给「{}」团队的目标（草稿 {}）：{}，等你确认",
            "Drafted a goal for the {} team (draft {}): {}, for your go",
            d.team,
            d.code,
            d.goal
        ),
        ActivityData::Relayed(r) => tr!(l, "转给「{}」团队：{}", "Passed on to the {} team: {}", r.team, r.text),
        ActivityData::Answered(a) => {
            tr!(l, "替你回复了「{}」团队的 #{}：{}", "Replied to the {} team's #{} for you: {}", a.team, a.n, a.answer)
        }
        ActivityData::Stopped(s) => tr!(l, "停止了「{}」团队的任务", "Stopped the {} team's run", s.team),
        ActivityData::TidyLooked(t) => match t.plan {
            Some(_) => tr!(
                l,
                "看了「{}」：提了收拾方案，{} 项，等你确认",
                "Looked at {}: proposed a plan of {} changes, for your go",
                t.name,
                t.count
            ),
            None => tr!(l, "看了「{}」：没有要收拾的", "Looked at {}: nothing to tidy", t.name),
        },
        ActivityData::Tidied(t) => match t.skipped.len() {
            0 => {
                tr!(l, "按你的确认收拾了「{}」：{} 项", "Tidied \"{}\" as you said: {} changes", t.title, t.done.len())
            }
            m => tr!(
                l,
                "按你的确认收拾了「{}」：{} 项，跳过 {m} 项",
                "Tidied \"{}\" as you said: {} changes, {m} left alone",
                t.title,
                t.done.len()
            ),
        },
    }
}

/// A source's line on its card.
fn source_line(
    s: &Source,
    count: i64,
    collected: Option<&crate::steward::sources::Collected>,
    l: Lang,
    c: &Clock,
) -> String {
    if !s.enabled {
        return tr!(l, "已暂停", "Paused");
    }
    if let Some(e) = collected.and_then(|got| got.error.as_ref()) {
        return Problem::of_error(e, l).title;
    }
    if s.kind == SourceKind::Notifications && s.apps.is_empty() {
        return tr!(l, "还没选读哪些应用的通知", "No apps picked yet");
    }
    if s.kind == SourceKind::Sessions && s.records.is_empty() && s.janus.is_empty() {
        return tr!(l, "还没有会话目录，加一个", "No session folders yet; add one");
    }
    match collected {
        Some(got) => tr!(l, "{count} 条 · {}收集", "{count} items · collected {}", c.date_time(got.at, l)),
        None => tr!(l, "{count} 条", "{count} items"),
    }
}

/// Counts in words, the ones above zero joined: 「记了 2 条跟进、提了 1 个收拾方案」.
pub(super) fn joined(parts: Vec<(usize, String)>, l: Lang) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(_, s)| s).collect();
    (!parts.is_empty()).then(|| parts.join(&tr!(l, "、", ", ")))
}

/// The line under the page's title: how many sources it watches and when it last looked.
fn glance(enabled: usize, last: Option<i64>, c: &Clock, l: Lang) -> String {
    match (enabled, last) {
        (0, _) => tr!(l, "还没有在读的信息源", "No source is read yet"),
        (n, Some(at)) => {
            tr!(l, "看着 {n} 个信息源 · {}看过一遍", "Watching {n} sources · looked {}", c.date_time(at, l))
        }
        (n, None) => tr!(l, "看着 {n} 个信息源", "Watching {n} sources"),
    }
}

/// The cards at the head of the context page, one line each: how many sources it reads, how many
/// pages the wiki has, and how many things it did today (collections not counted, as the
/// operations log does not list them).
fn backstage_lines(reading: usize, pages: usize, did_today: usize, l: Lang) -> Value {
    json!({
        "sources": match reading {
            0 => tr!(l, "还没有在读的", "None read yet"),
            n => tr!(l, "{n} 个在读", "{n} read"),
        },
        "wiki": match pages {
            0 => tr!(l, "还没有", "None yet"),
            n => tr!(l, "{n} 页", "{n} pages"),
        },
        "activity": match did_today {
            0 => tr!(l, "今天还没有", "None today"),
            n => tr!(l, "今天 {n} 次", "{n} today"),
        },
    })
}

/// What an activity row is about, as the activity page's column names it; none for a collection.
fn kind_label(kind: ActivityKind, l: Lang) -> Option<String> {
    Some(match kind {
        ActivityKind::Wiki | ActivityKind::Suggested => "Wiki".to_string(),
        ActivityKind::FollowUp | ActivityKind::FollowUpChanged | ActivityKind::FollowUpClosed => {
            tr!(l, "跟进", "Follow-up")
        }
        ActivityKind::Brief => tr!(l, "简报", "Brief"),
        ActivityKind::Revisited => tr!(l, "回看", "Revisit"),
        ActivityKind::Collected => tr!(l, "收集", "Collecting"),
        ActivityKind::Dispatched
        | ActivityKind::Drafted
        | ActivityKind::Relayed
        | ActivityKind::Answered
        | ActivityKind::Stopped => {
            tr!(l, "团队", "Teams")
        }
        ActivityKind::TidyLooked | ActivityKind::Tidied => tr!(l, "收拾文件夹", "Tidy Folders"),
        ActivityKind::Organized => return None,
    })
}

/// What one wake kept, as a reply shows it under its text: each change of the wiki, each
/// follow-up, to undo where it can be (`can_undo`).
fn kept(entries: &[&Activity], can_undo: impl Fn(&Activity) -> bool, l: Lang) -> Vec<Value> {
    entries
        .iter()
        .filter_map(|e| {
            let label = kind_label(e.kind(), l)?;
            let text = match &e.data {
                ActivityData::Wiki(w) => format!("「{}」{}", crate::steward::wiki::store::title(&w.page), w.line),
                ActivityData::Suggested(g) => tr!(l, "建议改「{}」：{}", "Suggests in {}: {}", g.page, g.text),
                ActivityData::FollowUp(f) => f.text.clone(),
                ActivityData::FollowUpChanged(c) => tr!(l, "改了：{}", "Changed: {}", c.text),
                ActivityData::FollowUpClosed(c) => tr!(l, "关掉：{}", "Closed: {}", c.text),
                _ => activity_line(e, l),
            };
            Some(json!({
                "id": e.id,
                "label": label,
                "text": text,
                "canUndo": can_undo(e),
                "undone": e.undone_at.is_some(),
            }))
        })
        .collect()
}

impl App {
    /// Everything the app's steward page shows; `brief` picks the brief it shows (the latest
    /// when none or unknown).
    pub fn steward_view(&self, l: Lang, brief: Option<&str>) -> Result<Value> {
        let c = self.clock();
        let now = c.now;
        let s = self.steward_settings()?;
        let key_set = self.steward_key_set();
        let sources = self.db.list::<Source>()?;
        let presets = self.connector_presets(&s, l)?;
        let step = if s.model.is_empty() || !key_set {
            Some("model")
        } else if s.consented_at.is_none() {
            Some("consent")
        } else if sources.is_empty() {
            Some("sources")
        } else {
            None
        };
        let doing = *self.steward.doing.lock().unwrap();
        let install = self.sidecar_install();
        // What the conversation's agent is at: what the person waits on. The background's work
        // shows where it lands (the wiki's line, an account's card, a folder's tidying).
        let working = match (&install, doing.front) {
            (Install::Installing, _) => Some(tr!(
                l,
                "第一次用，正在准备管家的运行组件（约 100 MB）…",
                "First use: getting the steward ready (about 100 MB)…"
            )),
            (_, Some(Job::Brief)) => Some(tr!(l, "正在写今天的简报…", "Writing today's brief…")),
            (_, Some(_)) => Some(tr!(l, "正在想…", "Thinking…")),
            _ => None,
        };
        let failure = match &install {
            Install::Failed(e) => {
                let title = l.pick("管家的运行组件没装好", "The steward's runtime did not install");
                let log = crate::base::util::file_tail(&self.cfg.layout.steward_log(), 15);
                let p = crate::base::problem::install::read(e, &log, l.pick("管家", "the steward"), title, l);
                Some(
                    Problem { title: title.into(), ..p }
                        .action(l.pick("重试", "Try Again"), crate::base::problem::Target::Retry)
                        .logs(crate::base::problem::Logs::Steward),
                )
            }
            // The conversation's newest, saying which and when: a brief that failed in the morning
            // is not taken for the answer just given. The background's are on the wiki's line and
            // the accounts' cards.
            _ => self.failed_problem(&[Job::Reply, Job::Brief], &c, l),
        };

        let names: std::collections::HashMap<&str, String> =
            sources.iter().map(|s| (s.id.as_str(), s.label(l))).collect();
        let follow_ups = self.follow_up_rows(&c, l)?;
        let (midnight, _) = c.today();
        let entries = self.db.activity(ACTIVITY_MAX)?;

        // The conversation: the person's messages and the replies, each reply with what its run
        // kept; a brief as a line that opens it on its own page.
        let since = now - MESSAGES_DAYS * DAY_MS;
        let week = self.db.activity_between(since, i64::MAX)?;
        let look = self.undo_look();
        // What became of the person's WeChat messages: under the answer, or under the message
        // when it got none.
        let (mut sent, mut unanswered) = (std::collections::HashMap::new(), std::collections::HashMap::new());
        for (said, reply, d) in self.db.wechat_outcomes(since)? {
            match reply {
                Some(r) => sent.insert(r, delivery(d, l)),
                None => unanswered.insert(said, unanswered_because(d, l)),
            };
        }
        // A brief from before the conversation was cleared stays on its own page only.
        let begun = self.db.conversation()?.since;
        let rows: Vec<crate::steward::store::Message> =
            self.db.messages(since)?.into_iter().filter(|m| m.kind != MessageKind::Brief || m.at >= begun).collect();
        let mut messages: Vec<Value> = rows
            .iter()
            .map(|m| {
                let by: Vec<&Activity> = week.iter().filter(|e| e.by.as_deref() == Some(m.id.as_str())).collect();
                Ok(json!({
                    "id": m.id,
                    "kind": m.kind,
                    "text": match m.kind {
                        MessageKind::Brief => tr!(
                            l,
                            "写了{}",
                            "Wrote {}",
                            crate::steward::briefs::title(m.at, &c, l).to_lowercase()
                        ),
                        _ => m.text.clone(),
                    },
                    "at": c.time(m.at),
                    "day": c.day(m.at, l),
                    "kept": kept(&by, |e| self.undo_blocked(e, &look).is_none(), l),
                    "via": m.via,
                    // The person's messages from WeChat are marked so.
                    "viaLabel": (m.kind == MessageKind::User && m.via == Via::Wechat).then(|| tr!(l, "微信", "WeChat")),
                    // How an answer to WeChat went back; none while it is being answered or sent.
                    "delivery": sent.get(&m.id).or(unanswered.get(&m.id)).cloned().flatten(),
                    // The pictures the person sent with it, for the app to fetch and show.
                    "images": m.images.iter().enumerate().map(|(i, p)| json!({
                        "url": format!("/api/steward/images/{}/{}", m.id, i + 1),
                        "mimeType": p.mime_type,
                        "size": p.size,
                    })).collect::<Vec<_>>(),
                    // A team's note's parts, or the brief a brief's line opens; null for the others.
                    "parts": match m.kind {
                        MessageKind::Team => self.team_message_parts(m, l)?,
                        MessageKind::Brief => json!({ "brief": m.id, "open": tr!(l, "查看", "Open") }),
                        _ => Value::Null,
                    },
                    // Which connected accounts an answer looked into: 「查了 GitHub 2 次」.
                    "looked": self.looked_tags(&m.looked, &sources, l),
                }))
            })
            .collect::<Result<_>>()?;
        // Where the older conversation was folded into a summary: a row after the last message
        // it reaches, the summary under it for the person to open.
        if let Some(sum) = self.db.conversation()?.summary {
            let at = rows.iter().position(|m| (m.at, m.id.as_str()) > (sum.upto_at, sum.upto_id.as_str()));
            let row = json!({
                "id": "summary",
                "kind": "summary",
                "text": sum.text,
                "at": c.time(sum.at),
                "day": c.day(sum.upto_at, l),
                "line": tr!(l, "之前的对话已写成摘要", "The conversation before was folded into a summary"),
                "detail": tr!(
                    l,
                    "{} 写成。对话长了，管家把较早的部分写成这份摘要，之后回答时看它和下面的对话；清空对话时一起清掉。",
                    "Folded at {}. The conversation grew long, so the steward folded its older part into this summary and answers from it and what follows; clearing the conversation clears it too.",
                    c.date_time(sum.at, l)
                ),
                "kept": [], "images": [], "looked": [], "parts": null,
            });
            messages.insert(at.unwrap_or(messages.len()), row);
        }

        let plans = self.tidy_plans_view(&sources, &c, l)?;
        let counts = self.db.item_counts(0, i64::MAX)?;
        let today = self.db.item_counts(midnight, i64::MAX)?;
        let collected = self.steward.collected.lock().unwrap().clone();
        let source_rows: Vec<Value> = sources
            .iter()
            .map(|s| {
                let count = counts.get(&s.id).copied().unwrap_or(0);
                // A connected account's card, its line the card's status.
                let card = match &s.connector {
                    Some(k) => Some(self.connector_card(
                        s,
                        k,
                        collected.get(&s.id),
                        (count, today.get(&s.id).copied().unwrap_or(0) as usize),
                        &c,
                        l,
                    )?),
                    None => None,
                };
                let line = match &card {
                    Some(card) => card["status"]["line"].as_str().unwrap_or_default().to_string(),
                    None => source_line(s, count, collected.get(&s.id), l, &c),
                };
                Ok(json!({
                    "id": s.id,
                    "kind": s.kind,
                    "name": s.label(l),
                    "enabled": s.enabled,
                    "path": s.path,
                    "records": s.records.iter().map(|r| json!({ "of": r.of, "path": r.path, "agent": r.of.product_name() })).collect::<Vec<_>>(),
                    // Janus's own conversations, each read (`on`) or not, for a sessions source: not
                    // folders, so marked as Janus's own database (`tag`, `path`), with what of them.
                    "janus": if s.kind == SourceKind::Sessions {
                        crate::steward::JanusRecords::ALL
                            .iter()
                            .map(|&r| json!({
                                "of": r,
                                "label": r.label(l),
                                "tag": tr!(l, "Janus 数据库", "Janus database"),
                                "reads": r.reads(l),
                                "path": self.cfg.layout.db(),
                                "on": s.janus.contains(&r),
                            }))
                            .collect::<Vec<_>>()
                    } else {
                        vec![]
                    },
                    "apps": s.collected_apps().collect::<Vec<_>>(),
                    "count": count,
                    "line": line,
                    // Why a folder, sessions or notifications source was not read; a connected
                    // account says it on its card.
                    "problem": collected
                        .get(&s.id)
                        .and_then(|c| c.error.as_ref())
                        .filter(|_| s.connector.is_none())
                        .map(|e| Problem::of_error(e, l)),
                    "connector": card,
                    // A folder's tidying: how often, the choices, how it stands; null for the rest.
                    "tidy": self.tidy_card(s, &plans, &c, l)?,
                }))
            })
            .collect::<Result<_>>()?;
        let last_look = sources
            .iter()
            .filter(|s| s.enabled)
            .filter_map(|s| collected.get(&s.id).filter(|c| c.error.is_none()).map(|c| c.at))
            .max();
        let briefs = self.db.briefs()?;
        let brief_at = s.brief_at.map(crate::steward::DayMinute::text);
        let no_brief = match &brief_at {
            None => tr!(l, "还没有简报", "No brief yet"),
            Some(at) => tr!(l, "还没有简报，每天 {at} 写一份", "No brief yet; one is written daily at {at}"),
        };
        // Briefs in WeChat are turned on only while connected; off, always.
        let brief_wechat_enabled = s.brief_wechat || self.db.wechat_link()?.is_some();
        let (wiki, pages) = self.wiki_view(&c, l)?;
        let did_today = entries.iter().filter(|e| e.at >= midnight && kind_label(e.kind(), l).is_some()).count();
        let reading = sources.iter().filter(|s| s.enabled).count();
        Ok(json!({
            "name": s.name(),
            "backstage": backstage_lines(reading, pages, did_today, l),
            "look": look_button(self.steward.collecting_now.load(std::sync::atomic::Ordering::SeqCst), doing.back, l),
            "setup": {
                "name": s.name,
                "step": step,
                // The setup's steps in order, `step` among them.
                "steps": [
                    { "id": "model", "label": tr!(l, "选模型", "Pick a model") },
                    { "id": "consent", "label": tr!(l, "同意读取", "Consent") },
                    { "id": "sources", "label": tr!(l, "加信息源", "Add sources") },
                ],
                "api": s.api,
                // The formats the settings offer, each with the path it requests and its defaults.
                "apis": crate::steward::ApiKind::ALL.iter().map(|&k| api_choice(k, l)).collect::<Vec<_>>(),
                "apisNote": tr!(
                    l,
                    "管家用你自己的模型接口，支持三种格式：OpenAI Chat Completions（OpenAI、OpenRouter、DeepSeek 和本机的模型服务大多用它）、OpenAI Responses 和 Anthropic Messages。",
                    "The steward uses your own model endpoint, in one of three formats: OpenAI Chat Completions (what OpenAI, OpenRouter, DeepSeek and most local model servers speak), OpenAI Responses, or Anthropic Messages."
                ),
                "baseUrl": s.base_url,
                "model": s.model,
                "keySet": key_set,
                "consented": s.consented_at.map(|t| c.date_time(t, l)),
                // `HH:MM`, empty for no brief.
                "briefAt": brief_at.clone().unwrap_or_default(),
                // The time the daily brief takes when it is turned back on.
                "briefDefault": crate::steward::Settings::default().brief_at.map(crate::steward::DayMinute::text),
                // The briefs page's button that opens the daily brief's settings.
                "briefLine": match &brief_at {
                    None => tr!(l, "每日简报已关闭", "Daily brief off"),
                    Some(at) => tr!(l, "每天 {at}", "Daily at {at}"),
                },
                // Where else each brief goes, one row per channel, with the field that saves it.
                "briefTo": [{
                    "field": "briefWechat",
                    "label": tr!(l, "微信", "WeChat"),
                    "on": s.brief_wechat,
                    "enabled": brief_wechat_enabled,
                    "note": if brief_wechat_enabled {
                        tr!(
                            l,
                            "简报全文会经过微信的服务器。微信只在你最后一条消息后的 24 小时内能发，超过时等你下次在微信里说话再发。",
                            "The whole brief goes through WeChat's servers. WeChat takes it only within 24 hours of your last message there; after that it waits until you next write."
                        )
                    } else {
                        tr!(l, "先在「设置 › 管家」的「微信」里连上微信。", "Connect WeChat first, under WeChat in Settings › Steward.")
                    },
                }],
                "organizeMinutes": s.organize_minutes,
                "withdrawNote": tr!(l, "撤回从下一次请求开始生效，已经发出的那一次收不回。", "Withdrawing applies from the next request; one already sent cannot be taken back."),
                // The choices of how often it looks over what came in, worded.
                "organizeChoices": crate::steward::Settings::ORGANIZE_CHOICES.iter().map(|&m| json!({ "minutes": m, "label": organize_label(m, l) })).collect::<Vec<_>>(),
                // What the add menu connects, and who the person is.
                "presets": presets,
                "parts": crate::steward::sources::parts(&sources, &presets, l),
                "privacy": self.privacy_view(&s, l)?,
            },
            // The teams page (how passing work on goes, which teams may get it) and the goals
            // waiting for the person's go.
            "teams": self.teams_view(&s, &c, l)?,
            "working": working,
            "failure": failure,
            "glance": glance(sources.iter().filter(|s| s.enabled).count(), last_look, &c, l),
            "today": {
                // The plans to tidy a folder waiting for the person.
                "tidyPlans": plans,
                "followUps": follow_ups,
                // The teams a follow-up can go to.
                "sendTo": self.follow_up_targets()?,
            },
            "brief": self.brief_detail(&briefs, brief, &names, &c, l)?,
            "noBrief": no_brief,
            "briefs": crate::steward::briefs::brief_list(&briefs, &c, l),
            "messages": messages,
            "sources": source_rows,
            "sessions": crate::steward::sources::sessions_words(l),
            "wiki": wiki,
            "activity": self.activity_page(&entries, &briefs, &c, l)?,
            "talkable": step.is_none() || step == Some("sources"),
            "wechat": self.wechat_view(&c, l)?,
        }))
    }

    /// 操作记录: what it did, by day, newest first, with the briefs it wrote; each row with what
    /// can be done about it (undo it, see the brief while it is kept).
    fn activity_page(
        &self,
        entries: &[Activity],
        briefs: &[crate::steward::store::Message],
        c: &Clock,
        l: Lang,
    ) -> Result<Value> {
        let look = self.undo_look();
        let rows: Vec<(i64, Value)> = entries
            .iter()
            .filter_map(|e| {
                let kind = kind_label(e.kind(), l)?;
                if let ActivityData::Brief(brief) = &e.data {
                    let id = brief.brief.as_str();
                    let wrote = tr!(l, "写了{}", "Wrote {}", crate::steward::briefs::title(e.at, c, l).to_lowercase());
                    let kept = briefs.iter().any(|b| b.id == id);
                    let line = if kept { wrote } else { tr!(l, "{wrote}（已删除）", "{wrote} (deleted)") };
                    return Some((
                        e.at,
                        json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                                "action": kept.then_some("brief"), "target": kept.then_some(id), "undone": false }),
                    ));
                }
                let line = activity_line(e, l);
                let (action, target) = match self.undo_blocked(e, &look) {
                    None => (Some("undo"), Some(e.id.clone())),
                    Some(_) => (None, None),
                };
                Some((
                    e.at,
                    json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                            "action": action, "target": target, "undone": e.undone_at.is_some() }),
                ))
            })
            .collect();
        let mut days: Vec<(String, Vec<Value>)> = vec![];
        for (at, row) in rows {
            let day = c.day(at, l);
            match days.last_mut() {
                Some((d, rows)) if *d == day => rows.push(row),
                _ => days.push((day, vec![row])),
            }
        }
        Ok(json!(days.into_iter().map(|(day, rows)| json!({ "day": day, "rows": rows })).collect::<Vec<_>>()))
    }
}

/// How an answer went back to WeChat, as it is written under the answer: that it did, or why
/// not; none while it is on its way.
fn delivery(d: WechatDelivery, l: Lang) -> Option<Value> {
    match (d, why_unsent(d, l)) {
        (WechatDelivery::Pending | WechatDelivery::Sending, _) => None,
        (_, None) => Some(json!({ "ok": true, "text": tr!(l, "已发回微信", "Sent to WeChat") })),
        (_, Some(why)) => {
            Some(json!({ "ok": false, "text": tr!(l, "没发回微信：{why}", "Not sent to WeChat: {why}") }))
        }
    }
}

/// How a brief went to WeChat, as its page says it: sent, waiting, or why not.
pub(super) fn brief_delivery(d: WechatDelivery, l: Lang) -> Value {
    match (d, why_unsent(d, l)) {
        (WechatDelivery::Pending | WechatDelivery::Sending, _) => json!({ "ok": false, "text": tr!(
            l,
            "还没发到微信：微信只在你说话后的 24 小时内能发，你下次在微信里说话时先发它",
            "Not in WeChat yet: WeChat takes it only within 24 hours of your last message; it goes first when you next write there"
        ) }),
        (_, None) => json!({ "ok": true, "text": tr!(l, "已发到微信", "Sent to WeChat") }),
        (_, Some(why)) => json!({ "ok": false, "text": tr!(l, "没发到微信：{why}", "Not sent to WeChat: {why}") }),
    }
}

/// Why something did not go to WeChat; none when it went, or is still on its way.
fn why_unsent(d: WechatDelivery, l: Lang) -> Option<String> {
    Some(match d {
        WechatDelivery::Pending | WechatDelivery::Sending | WechatDelivery::Sent => return None,
        WechatDelivery::Partial => tr!(l, "只发出了前面一部分", "only its first part went"),
        WechatDelivery::Expired => tr!(l, "已超过 24 小时", "more than 24 hours later"),
        WechatDelivery::Lapsed => tr!(l, "微信连接失效了", "the WeChat connection lapsed"),
        WechatDelivery::Network => tr!(l, "连不上微信", "WeChat could not be reached"),
        WechatDelivery::Refused => tr!(l, "微信没有收下", "WeChat did not take it"),
        WechatDelivery::Disconnected => tr!(l, "微信已断开", "WeChat was disconnected"),
        WechatDelivery::Interrupted => tr!(l, "Janus 中途停了", "Janus stopped meanwhile"),
        WechatDelivery::Failed => tr!(l, "管家出错了", "the steward failed"),
    })
}

/// Why a message from WeChat got no answer; none while it waits for one.
fn unanswered_because(d: WechatDelivery, l: Lang) -> Option<Value> {
    let why = match d {
        WechatDelivery::Partial => return None,
        WechatDelivery::Interrupted => {
            tr!(l, "Janus 中途停了，这条不再回答", "Janus stopped meanwhile; it is not answered")
        }
        // The rest failed as a reply would have.
        _ => why_unsent(d, l)?,
    };
    Some(json!({ "ok": false, "text": tr!(l, "没回答：{why}", "Not answered: {why}") }))
}

/// 「现在收一遍」 on the sources page: greyed with what holds it while a collection the person
/// asked for, or the background's work, is under way; a look asked for then would only wait.
fn look_button(collecting: bool, back: Option<Job>, l: Lang) -> Value {
    let label = match back {
        _ if collecting => Some(tr!(l, "正在收…", "Collecting…")),
        Some(Job::Collect) => Some(tr!(l, "正在收…", "Collecting…")),
        Some(Job::Organize | Job::Revisit | Job::Merge) => Some(tr!(l, "归纳中", "Organizing")),
        Some(Job::Reply | Job::Brief) | None => None,
    };
    json!({
        "busy": label.is_some(),
        "label": label.unwrap_or_else(|| tr!(l, "现在收一遍", "Collect Now")),
    })
}

impl App {
    /// The newest failure of `jobs`, as the page says it: which work and when as the title, what
    /// went wrong and what to do after it.
    pub(super) fn failed_problem(&self, jobs: &[Job], c: &Clock, l: Lang) -> Option<Problem> {
        let failure = self.steward.failure.lock().unwrap();
        let (job, f) = jobs.iter().filter_map(|&j| failure.get(&j).map(|f| (j, f))).max_by_key(|(_, f)| f.at)?;
        let what = match job {
            Job::Reply => tr!(l, "回你的消息", "Answering your message"),
            Job::Brief => tr!(l, "写简报", "Writing the brief"),
            Job::Organize => tr!(l, "归纳新内容", "Organizing what came in"),
            Job::Revisit => tr!(l, "回看 Wiki", "Revisiting the wiki"),
            Job::Collect => tr!(l, "收集连接的账号", "Collecting the connected accounts"),
            Job::Merge => tr!(l, "合并 Wiki 的冲突", "Merging the wiki's conflicts"),
        };
        let when = c.date_time(f.at, l);
        let p = Problem::of_error(&f.error, l);
        let why = &p.title;
        let title = tr!(l, "{when} {what}没做成：{why}", "{what} failed ({when}): {why}");
        Some(Problem { title, ..p }.logs(crate::base::problem::Logs::Steward))
    }
}

/// One format the model settings offer: its name with the path it requests, what the address
/// field says, and the placeholders.
fn api_choice(k: crate::steward::ApiKind, l: Lang) -> Value {
    let (label, path, url) = (k.label(), k.path(), k.default_url());
    let detail = match k {
        crate::steward::ApiKind::Anthropic => {
            tr!(l, "请求「地址{path}」；留空用 {url}", "Requests <address>{path}; empty uses {url}")
        }
        _ => tr!(
            l,
            "请求「地址{path}」，地址一般以 /v1 结尾；留空用 {url}",
            "Requests <address>{path}; the address usually ends in /v1; empty uses {url}"
        ),
    };
    json!({
        "api": k,
        "label": tr!(l, "{label}（{path}）", "{label} ({path})"),
        "detail": detail,
        "urlHint": url,
        "modelHint": match k { crate::steward::ApiKind::Anthropic => "claude-sonnet-5-5", _ => "gpt-5" },
    })
}

pub(super) fn organize_label(minutes: u32, l: Lang) -> String {
    match minutes {
        1440 => tr!(l, "每天", "Daily"),
        60 => tr!(l, "每小时", "Hourly"),
        m if m % 60 == 0 => {
            let h = m / 60;
            tr!(l, "每 {h} 小时", "Every {h} hours")
        }
        m => tr!(l, "每 {m} 分钟", "Every {m} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steward::store::wechat::WechatDelivery as D;

    /// Something not sent and a message not answered give the same reasons, except a message
    /// part of whose answer went (answered), and one Janus stopped on (never answered now).
    #[test]
    fn what_did_not_go_to_wechat_says_why() {
        let unanswered = |d| unanswered_because(d, Lang::En).map(|v| v["text"].as_str().unwrap().to_string());
        for d in [D::Pending, D::Sending, D::Sent] {
            assert_eq!((why_unsent(d, Lang::En), unanswered(d)), (None, None), "{d:?}");
        }
        assert_eq!(why_unsent(D::Partial, Lang::En).as_deref(), Some("only its first part went"));
        assert_eq!(unanswered(D::Partial), None);
        assert_eq!(why_unsent(D::Interrupted, Lang::En).as_deref(), Some("Janus stopped meanwhile"));
        assert_eq!(
            unanswered(D::Interrupted).as_deref(),
            Some("Not answered: Janus stopped meanwhile; it is not answered")
        );
        let reasons = [
            (D::Expired, "more than 24 hours later"),
            (D::Lapsed, "the WeChat connection lapsed"),
            (D::Network, "WeChat could not be reached"),
            (D::Refused, "WeChat did not take it"),
            (D::Disconnected, "WeChat was disconnected"),
            (D::Failed, "the steward failed"),
        ];
        for (d, why) in reasons {
            assert_eq!(why_unsent(d, Lang::En).as_deref(), Some(why));
            assert_eq!(unanswered(d), Some(format!("Not answered: {why}")));
        }
        assert_eq!(why_unsent(D::Network, Lang::Zh).as_deref(), Some("连不上微信"));
        let v = unanswered_because(D::Failed, Lang::Zh).unwrap();
        assert_eq!((v["ok"].as_bool(), v["text"].as_str()), (Some(false), Some("没回答：管家出错了")));
    }

    /// Each activity row says what the steward did, with the names and counts it did it with.
    #[test]
    fn each_log_row_says_what_was_done() {
        use crate::steward::store::activity::AnsweredLog;
        use crate::steward::store::activity::BriefLog;
        use crate::steward::store::activity::CollectedLog;
        use crate::steward::store::activity::DispatchedFrom;
        use crate::steward::store::activity::DispatchedLog;
        use crate::steward::store::activity::DraftedLog;
        use crate::steward::store::activity::FollowUpChangedLog;
        use crate::steward::store::activity::FollowUpClosedLog;
        use crate::steward::store::activity::FollowUpLog;
        use crate::steward::store::activity::FollowUpWas;
        use crate::steward::store::activity::OrganizedLog;
        use crate::steward::store::activity::RelayedLog;
        use crate::steward::store::activity::RevisitedLog;
        use crate::steward::store::activity::StoppedLog;
        use crate::steward::store::activity::SuggestedLog;
        use crate::steward::store::activity::TidiedLog;
        use crate::steward::store::activity::TidyLookedLog;
        use crate::steward::store::activity::WikiLog;
        use crate::store::db::*;
        let row = |data: ActivityData| {
            activity_line(&Activity { id: "l".into(), by: None, data, at: 0, undone_at: None }, Lang::En)
        };
        let s = |x: &str| x.to_string();
        let wiki = |author| {
            ActivityData::Wiki(WikiLog { page: s("people/ada.md"), commit: s("c"), author, line: s("added her role") })
        };
        assert!(row(wiki(Author::Steward)).starts_with("Changed "), "{}", row(wiki(Author::Steward)));
        assert!(row(wiki(Author::Person)).starts_with("You changed "));
        assert!(row(wiki(Author::Sync)).ends_with(": added her role"));
        let rows = [
            (
                ActivityData::Suggested(SuggestedLog { suggestion: s("g"), page: s("Ada"), text: s("fix the date") }),
                "Suggested changing what you wrote in Ada: fix the date",
            ),
            (
                ActivityData::FollowUp(FollowUpLog { follow_up: s("f"), text: s("call Bob") }),
                "Noted a follow-up: call Bob",
            ),
            (
                ActivityData::FollowUpChanged(FollowUpChangedLog {
                    follow_up: s("f"),
                    text: s("call Bob"),
                    due: None,
                    was: FollowUpWas { text: s("x"), due: None },
                    why: s("moved"),
                }),
                "Changed the follow-up \"call Bob\": moved",
            ),
            (
                ActivityData::FollowUpClosed(FollowUpClosedLog {
                    follow_up: s("f"),
                    text: s("call Bob"),
                    why: s("done"),
                }),
                "Closed the follow-up \"call Bob\": done",
            ),
            (ActivityData::Organized(OrganizedLog { since: 0, until: 1, count: 4 }), "Organized 4 new items"),
            (ActivityData::Revisited(RevisitedLog { changed: 0 }), "Revisited the wiki: nothing needed changing"),
            (ActivityData::Revisited(RevisitedLog { changed: 2 }), "Revisited the wiki: 2 changes"),
            (
                ActivityData::Collected(CollectedLog { source: s("s"), name: s("Mail"), kept: 3, skipped: 0 }),
                "Collected Mail: kept 3",
            ),
            (
                ActivityData::Collected(CollectedLog { source: s("s"), name: s("Mail"), kept: 3, skipped: 1 }),
                "Collected Mail: kept 3, left 1",
            ),
            (ActivityData::Brief(BriefLog { brief: s("b"), collected: vec![] }), ""),
            (
                ActivityData::Dispatched(DispatchedLog {
                    from: DispatchedFrom::FollowUp(s("f")),
                    run: s("r"),
                    team: s("Site"),
                    goal: s("ship"),
                }),
                "Dispatched to the Site team: ship",
            ),
            (
                ActivityData::Drafted(DraftedLog { dispatch: s("d"), team: s("Site"), goal: s("ship"), code: 3 }),
                "Drafted a goal for the Site team (draft 3): ship, for your go",
            ),
            (
                ActivityData::Relayed(RelayedLog { run: s("r"), team: s("Site"), text: s("hurry") }),
                "Passed on to the Site team: hurry",
            ),
            (
                ActivityData::Answered(AnsweredLog { run: s("r"), team: s("Site"), n: 2, answer: s("yes") }),
                "Replied to the Site team's #2 for you: yes",
            ),
            (ActivityData::Stopped(StoppedLog { run: s("r"), team: s("Site") }), "Stopped the Site team's run"),
            (
                ActivityData::TidyLooked(TidyLookedLog {
                    source: s("s"),
                    name: s("Downloads"),
                    plan: Some(s("p")),
                    count: 5,
                }),
                "Looked at Downloads: proposed a plan of 5 changes, for your go",
            ),
            (
                ActivityData::TidyLooked(TidyLookedLog { source: s("s"), name: s("Downloads"), plan: None, count: 0 }),
                "Looked at Downloads: nothing to tidy",
            ),
            (
                ActivityData::Tidied(TidiedLog {
                    plan: s("p"),
                    source: s("s"),
                    path: s("/d"),
                    title: s("Downloads"),
                    done: vec![],
                    skipped: vec![],
                }),
                "Tidied \"Downloads\" as you said: 0 changes",
            ),
            (
                ActivityData::Tidied(TidiedLog {
                    plan: s("p"),
                    source: s("s"),
                    path: s("/d"),
                    title: s("Downloads"),
                    done: vec![],
                    skipped: vec![s("a")],
                }),
                "Tidied \"Downloads\" as you said: 0 changes, 1 left alone",
            ),
        ];
        for (data, said) in rows {
            assert_eq!(row(data), said);
        }
    }
}
