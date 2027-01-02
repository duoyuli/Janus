//! What the app shows of the steward, written here in the person's language: where setting it up
//! stands, today (the brief, follow-ups with the project each can go to, what it did), what it writes for the person, the conversation, the sources, the wiki
//! and the activity. The app only lays it out.

mod activity;
mod briefs;
mod calls;
mod delivery;
mod files;
mod handed;

pub(crate) use delivery::{brief_delivery, note_delivery, why_unsent};

use crate::Steward;
use crate::agent::work::Job;
use crate::sidecar::Install;
use crate::store::MessageKind;
use crate::store::StewardDb;
use crate::store::Via;
use crate::store::activity::{Activity, ActivityData, ActivityKind};
use crate::store::channels::{ChannelKind, ChannelsDb, Delivery, Sent};
use crate::store::routines::RoutineDb;
use crate::wiki::store::Author;
use crate::{Reads, Source, SourceKind};
use activity::kept;
pub(crate) use activity::{activity_line, ran_whole};
use anyhow::Result;
use delivery::{delivery, unanswered_because};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::text::Clock;
use janus_base::tr;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How many activity rows and conversation messages the view carries.
const ACTIVITY_MAX: usize = 100;
const MESSAGES_DAYS: i64 = 7;

/// A source's line on its card.
fn source_line(s: &Source, count: i64, collected: Option<&crate::sources::Collected>, l: Lang, c: &Clock) -> String {
    if !s.enabled {
        return tr!(l, "已暂停", "Paused");
    }
    if let Some(e) = collected.and_then(|got| got.error()) {
        return Problem::of_error(e, l).title;
    }
    match &s.reads {
        Reads::Notifications { apps, .. } if apps.is_empty() => {
            return tr!(l, "还没选读哪些应用的通知", "No apps picked yet");
        }
        Reads::Sessions { janus, records } if janus.is_empty() && records.is_empty() => {
            return tr!(l, "还没有会话目录，加一个", "No session folders yet; add one");
        }
        _ => {}
    }
    match collected {
        Some(got) => tr!(l, "{count} 条 · {} 收集", "{count} items · collected {}", c.date_time_within(got.at, l)),
        None => tr!(l, "{count} 条", "{count} items"),
    }
}

/// Counts in words, the ones above zero joined: 「记了 2 条跟进、提了 1 个收拾方案」.
pub(super) fn joined(parts: Vec<(usize, String)>, l: Lang) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(_, s)| s).collect();
    (!parts.is_empty()).then(|| parts.join(&tr!(l, "、", ", ")))
}

impl Steward {
    /// Everything the app's steward page shows; `brief` picks the brief it shows (the latest
    /// when none or unknown).
    // @project-doc docs/interfaces/20261031-http_api.md#views
    pub fn steward_view(&self, l: Lang, brief: Option<&str>) -> Result<Value> {
        let c = self.k.clock();
        let now = c.now;
        let s = self.steward_settings()?;
        let key_set = self.steward_key_set();
        let thinking = self.thinking_row(&s, l);
        let sources = self.k.db.list::<Source>()?;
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
        let doing = *self.state.doing.lock().unwrap();
        let waits = self.state.talking.waits.borrow().fault.map(|f| f.waiting(l).to_string());
        let install = self.sidecar_install();
        // What the conversation's agent is at: what the person waits on. The background's work
        // shows where it lands (the wiki's line, an account's card, a folder's tidying).
        let working = match (&install, doing.front_job()) {
            (Install::Installing, _) => Some(tr!(
                l,
                "第一次用，正在准备管家的运行组件（约 100 MB）…",
                "First use: getting the steward ready (about 100 MB)…"
            )),
            (_, Some(_)) if waits.is_some() => waits,
            (_, Some(Job::Brief)) => Some(tr!(l, "正在写今天的简报…", "Writing today's brief…")),
            (_, Some(_)) => Some(tr!(l, "正在想…", "Thinking…")),
            _ => None,
        };
        // Since when the agent has been at it, for the page to count the wait; none while the
        // runtime installs.
        let working_since = match install {
            Install::Installing => None,
            _ => doing.front.map(|b| b.at),
        };
        let failure = match &install {
            Install::Failed { error: e, .. } => {
                let title = l.pick("管家的运行组件没装好", "The steward's runtime did not install");
                let log = janus_base::util::file_tail(&self.k.cfg.layout.steward_log(), 15);
                let p = janus_base::problem::install::read(e, &log, l.pick("管家", "the steward"), title, l);
                Some(
                    Problem { title: title.into(), ..p }
                        .action(l.pick("重试", "Try Again"), janus_base::problem::Target::Retry)
                        .logs(janus_base::problem::Logs::Steward),
                )
            }
            // The conversation's newest, saying which and when: a brief that failed in the morning
            // is not taken for the answer just given. The background's are on the wiki's line and
            // the accounts' cards.
            _ => self.failed_problem(&[Job::Reply, Job::Brief], &c, l),
        };

        let names: HashMap<&str, String> = sources.iter().map(|s| (s.id.as_str(), s.label(l))).collect();
        let (midnight, _) = c.today();
        let entries = self.k.db.activity(ACTIVITY_MAX)?;

        // The conversation: the person's messages and the replies, each reply with what its run
        // kept; a brief as a line that opens it on its own page.
        let since = now - MESSAGES_DAYS * DAY_MS;
        let week = self.k.db.activity_between(since, i64::MAX)?;
        let look = self.undo_look();
        // What became of the person's messages: how the answer went back to a channel, under the answer;
        // that there is none, under the message.
        let (mut sent, mut unanswered) = (HashMap::new(), HashMap::new());
        let (mut waits, mut answers) = (HashSet::new(), HashMap::new());
        for o in self.k.db.answer_outcomes(since)? {
            if o.reply.is_none() && matches!(o.outcome, Delivery::Pending | Delivery::Again) {
                waits.insert(o.message.clone());
            }
            if let Some(r) = &o.reply {
                answers.insert(o.message.clone(), r.clone());
            }
            match o.reply {
                Some(r) => sent.insert(r, o.via.channel().and_then(|kind| delivery(kind, o.outcome, l))),
                None => unanswered.insert(o.message, unanswered_because(o.via, o.outcome, l)),
            };
        }
        let gave = self.files_sent_with(&answers, l)?;
        // A brief from before the conversation was cleared stays on its own page only.
        let begun = self.k.db.conversation()?.since;
        let rows: Vec<crate::store::Message> =
            self.k.db.messages(since)?.into_iter().filter(|m| m.kind != MessageKind::Brief || m.at >= begun).collect();
        let parts = self.team_message_parts_of(&rows, l)?;
        let drafts: Vec<&str> = rows.iter().filter(|m| m.kind == MessageKind::Routine).map(|m| m.id.as_str()).collect();
        let drafters = self.k.db.drafted_by(&drafts)?;
        let mut handed = self.handed_view(&week, l)?;
        let asks = self.asks_view(&parts, l)?;
        let mut messages: Vec<Value> = rows
            .iter()
            .map(|m| {
                let by: Vec<&Activity> = week.iter().filter(|e| e.by.as_deref() == Some(m.id.as_str())).collect();
                let (calls, undone) = self.calls_view(m, l)?;
                if !undone.is_empty() {
                    handed.acts.entry(m.id.clone()).or_default().extend(undone);
                }
                Ok(json!({
                    "id": m.id,
                    // What a turn cut off had done shows as a reply does, with it under it.
                    "kind": if m.kind == MessageKind::CutOff { MessageKind::Reply } else { m.kind },
                    "text": match m.kind {
                        MessageKind::Brief => tr!(
                            l,
                            "写了{}",
                            "Wrote {}",
                            crate::briefs::title(m.at, &c, l).to_lowercase()
                        ),
                        _ => m.shown(),
                    },
                    "at": c.time(m.at),
                    "day": c.day(m.at, l),
                    "kept": kept(&by, |e| self.undo_blocked(e, &look).is_none(), l),
                    // The work it handed out, as it stands now, and the lines of what else it did to work and
                    // of what it did not get to do.
                    "dispatched": handed.dispatched.get(&m.id),
                    "acts": handed.acts.get(&m.id),
                    // What a run's note asks, as its card; what answers it is in `cards`.
                    "asked": asks.of.get(&m.id),
                    "via": m.via,
                    // The person's messages from a channel are marked with its name.
                    "viaLabel": m.via.channel().filter(|_| m.kind == MessageKind::User).map(|k| k.name(l)),
                    // How an answer to a channel went back; none while it is being answered or sent.
                    "delivery": sent.get(&m.id).or(unanswered.get(&m.id)).cloned().flatten(),
                    // The pictures the person sent with it, for the app to fetch and show.
                    "images": m.images.iter().enumerate().map(|(i, p)| json!({
                        "url": format!("/api/steward/images/{}/{}", m.id, i + 1),
                        "mimeType": p.mime_type,
                        "size": p.size,
                    })).collect::<Vec<_>>(),
                    // The files they sent with it from a chat channel, or an answer's sent to them there.
                    "files": gave.get(&m.id).cloned().unwrap_or_else(|| self.files_sent_in(m, waits.contains(&m.id), l)),
                    // A run's note's parts, the brief a brief's line opens, or the routine a draft is
                    // of; null for the others.
                    "parts": match m.kind {
                        MessageKind::Team => self.team_message_parts(m, &parts, asks.of.contains_key(&m.id), l),
                        MessageKind::Brief => json!({ "brief": m.id, "open": tr!(l, "查看", "Open") }),
                        // Named by the routine that wrote it, which it opens while that is there.
                        MessageKind::Routine => drafters.get(&m.id).map_or(Value::Null, |d| {
                            json!({
                                "routine": d.kept.then_some(d.n),
                                "title": d.name,
                                "when": format!("{} {}", c.weekday(m.at, l), c.time(m.at)),
                            })
                        }),
                        _ => Value::Null,
                    },
                    // Which connected accounts an answer looked into: 「查了 GitHub 2 次」.
                    "looked": self.looked_tags(&m.looked, &sources, l),
                    // How often it looked at how things stand and was turned back, and each time: 「看进展 2 次」.
                    "calls": calls,
                    // The wiki pages its run was given by the names the person said: 「参考了 张三」.
                    "pages": self.given_pages(&m.pages, l),
                }))
            })
            .collect::<Result<_>>()?;
        // Where the older conversation was folded into a summary: a row after the last message
        // it reaches, the summary under it for the person to open.
        if let Some(sum) = self.k.db.conversation()?.summary {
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
                    "Folded {}. The conversation grew long, so the steward folded its older part into this summary and answers from it and what follows; clearing the conversation clears it too.",
                    c.date_time_within(sum.at, l)
                ),
                "kept": [], "images": [], "files": [], "looked": [], "calls": null, "pages": null, "parts": null,
            });
            messages.insert(at.unwrap_or(messages.len()), row);
        }

        let plans = self.tidy_plans_view(&sources, &c, l)?;
        let projects = self.projects_view(&s, &c, l)?;
        let kept = self.k.db.routines()?;
        let routines = self.routines_view(&kept, &sources, &c, l)?;
        let count = |v: &Value| v.as_array().map_or(0, Vec::len);
        let waiting = count(&projects["drafts"]) + count(&routines["proposals"]) + plans.len();
        let counts = self.k.db.item_counts(0, i64::MAX)?;
        let today = self.k.db.item_counts(midnight, i64::MAX)?;
        let collected = self.collected()?;
        let source_rows: Vec<Value> = sources
            .iter()
            .map(|s| {
                let count = counts.get(&s.id).copied().unwrap_or(0);
                // A connected account's card, its line the card's status.
                let card = match s.connector() {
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
                let (path, janus, records) = match &s.reads {
                    Reads::Folder { path, .. } | Reads::Notifications { path, .. } => (path.as_str(), &[][..], &[][..]),
                    Reads::Sessions { janus, records } => ("", janus.as_slice(), records.as_slice()),
                    Reads::Connector(_) => ("", &[][..], &[][..]),
                };
                Ok(json!({
                    "id": s.id,
                    "kind": s.kind(),
                    "name": s.label(l),
                    "enabled": s.enabled,
                    "path": path,
                    "records": records.iter().map(|r| json!({ "of": r.of, "path": r.path, "agent": r.of.profile().name() })).collect::<Vec<_>>(),
                    // Janus's own conversations, each read (`on`) or not, for a sessions source: not
                    // folders, so marked as Janus's own database (`tag`, `path`), with what of them.
                    "janus": if s.kind() == SourceKind::Sessions {
                        crate::JanusRecords::ALL
                            .iter()
                            .map(|&r| json!({
                                "of": r,
                                "label": r.label(l),
                                "tag": tr!(l, "Janus 数据库", "Janus database"),
                                "reads": r.reads(l),
                                "path": self.k.cfg.layout.db(),
                                "on": janus.contains(&r),
                            }))
                            .collect::<Vec<_>>()
                    } else {
                        vec![]
                    },
                    // What is kept of whole sessions, for a sessions source.
                    "sessions": match s.reads {
                        Reads::Sessions { .. } => Some(self.sessions_card(l)?),
                        _ => None,
                    },
                    "apps": s.collected_apps().collect::<Vec<_>>(),
                    "count": count,
                    "line": line,
                    // Why a folder, sessions or notifications source was not read; a connected
                    // account says it on its card.
                    "problem": collected
                        .get(&s.id)
                        .and_then(|c| c.error())
                        .filter(|_| s.connector().is_none())
                        .map(|e| Problem::of_error(e, l)),
                    "connector": card,
                    // A folder's tidying: how often, the choices, how it stands; null for the rest.
                    "tidy": self.tidy_card(s, &plans, &c, l)?,
                }))
            })
            .collect::<Result<_>>()?;
        let briefs = self.k.db.briefs()?;
        let no_brief = match s.brief_on {
            false => tr!(l, "还没有简报", "No brief yet"),
            true => {
                tr!(l, "还没有简报，每天 {} 写一份", "No brief yet; one is written daily at {}", s.brief_at.text())
            }
        };
        // Briefs to a channel are turned on only while one is connected; off, always.
        let push = self.push_to()?;
        let wiki = self.wiki_view(&c, l)?;
        Ok(json!({
            "name": s.name(),
            "look": look_button(self.state.collecting_now.is_up(), doing.back, l),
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
                "apis": crate::ApiKind::ALL.iter().map(|&k| api_choice(k, l)).collect::<Vec<_>>(),
                "apisNote": tr!(
                    l,
                    "管家用你自己的模型接口，支持三种格式：OpenAI Chat Completions（OpenAI、OpenRouter、DeepSeek 和本机的模型服务大多用它）、OpenAI Responses 和 Anthropic Messages。",
                    "The steward uses your own model endpoint, in one of three formats: OpenAI Chat Completions (what OpenAI, OpenRouter, DeepSeek and most local model servers speak), OpenAI Responses, or Anthropic Messages."
                ),
                "baseUrl": s.base_url,
                "model": s.model,
                // How hard the model thinks before it answers, among the levels it takes.
                "thinking": thinking.at,
                "thinkings": thinking.levels.iter().map(|&t| json!({ "id": t, "label": t.label(l) })).collect::<Vec<_>>(),
                "thinkingNote": thinking.note,
                "keySet": key_set,
                "consented": s.consented_at.map(|t| c.date_time_within(t, l)),
                // Whether the daily brief is written, and its time, `HH:MM`, kept while it is off.
                "briefOn": s.brief_on,
                "briefAt": s.brief_at.text(),
                // Where else each brief goes: the channel that gets what was not asked for, with the
                // field that saves it.
                "briefTo": [{
                    "field": "briefPush",
                    "label": push.map_or_else(|| tr!(l, "聊天渠道", "Chat channel"), |k| k.name(l).into()),
                    "on": s.brief_push,
                    "enabled": s.brief_push || push.is_some(),
                    "note": push.map_or_else(
                        || tr!(
                            l,
                            "先在「设置 › 管家 › 聊天渠道」里连上一个。",
                            "Connect one first, in Settings › Steward › Chat channels."
                        ),
                        |k| brief_note(k, l),
                    ),
                }],
                "organizeMinutes": s.organize_minutes,
                "revisitAt": s.revisit_at.text(),
                // What it does without asking, which the person reads before they consent. Something
                // new that widens what it may do is said here, rather than put behind a switch.
                "actsNote": here!(
                    l,
                    "它能以你的账号在这台 Mac 上运行命令，也能调用资源库里的工具。这些直接执行，不先问你，也不能撤销；每次都记进操作记录。命令读得到你能读的所有文件，「不带给 Agent 的路径」对它不起作用。它看得到你的所有项目，能照你的话把事交给里面的项目主控，由它派出去；你点名 Agent 或团队时直接交给它，它做的改动没有主控核对；它也能停止、继续里面的任务；你让它做的事先给你看草稿，你点「派出」才开始；在项目页上打开「让管家直接开工」的项目，马上开始。你问起某个项目、任务或对话时，和每天写简报时，它能读里面的内容，包括 Agent 的回答和工具记录，不管是谁开的，里面的密钥也不遮，读到的发给你选的模型；你自己开的对话它只能看，不能在里面说话。你同意让它定期写的，它到时候自己读信息源和连接的账号来写草稿，读到的内容会发给模型；这时它不能运行命令、派活或发送。你加上「Agent 会话」后，它把选中的整个会话存在这台 Mac 上，包括 Agent 的回答和工具记录，里面的密钥也不遮；你问起以前的事时它从里面查，查到的内容发给你选的模型。它也看得到 Janus 自己的状况：各 Agent 的登录、检查和额度，运行组件，信息源，Wiki 同步和聊天渠道；你问到时会发给模型。出了要你处理的事，或额度快用完时，Janus 会写进对话。它没有专门改这些的工具，但你让它做时，它能用命令改 Janus 的设置。",
                    "It can run commands on this Mac as you, and call the tools in your library. These run at once, without asking you first, and cannot be undone; each goes in the activity. Its commands can read every file you can: Paths Not Shared with Agents does not apply to it. It sees all your projects, and as you say it passes work to the project hub there, who has it done, or straight to the Agent or the team you name, whose changes no hub checks, and stops or continues their runs; you see a draft first, and it starts when you click Dispatch; in a project whose page has \"Let the steward start work directly\" on, it starts right away. When you ask about a project, a run or a chat, and when it writes the daily brief, it can read what is in it, agents' answers and tool records included, whoever started it, keys in it not masked, and what it reads goes to your model; the chats you started it only looks at and cannot speak in. What you agreed to have written regularly it writes on its own when the time comes: it reads the sources and connected accounts to write a draft, and what it reads goes to the model; it cannot run commands, dispatch or send then. Once you add Agent sessions, it keeps the whole of each session you pick on this Mac, agents' answers and tool records included, keys in them not masked; when you ask about earlier work it looks there, and what it finds goes to your model. It also sees how Janus itself is: each Agent's sign-in, check and quota, the runtimes, sources, wiki sync and chat channels; this goes to the model when you ask. When something needs you, or a quota is almost used up, Janus writes it in the conversation. It has no tool made for changing these, but when you ask it to, it can change Janus's settings with commands."
                ),
                // Whether chats and runs get 「关于你」, and what they get now.
                "aboutYou": {
                    "on": s.about_you,
                    "label": tr!(l, "把「关于你」带给对话和任务", "Give chats and runs 「About you」"),
                    "note": tr!(
                        l,
                        "Wiki「我」页的「做事的方式」「偏好」两节，在每个对话、任务和值班的会话开始时带给 Agent，也就会发给这些 Agent 的服务商。管家只把你自己说过的话写进这两节；会话开始后的修改从下一个会话起生效。每个项目还能在自己的设置里单独关掉。",
                        "The Ways of working and Preferences sections of your wiki page go to the agent when each chat, run and Loop session starts, and so to those agents' providers. The steward writes only what you said yourself into these sections; a change made after a session starts applies from the next one. Each project can turn it off in its own settings too."
                    ),
                    "line": self.about_you_line(l),
                },
                "withdrawNote": tr!(l, "撤回从下一次请求开始生效，已经发出的那一次收不回。", "Withdrawing applies from the next request; one already sent cannot be taken back."),
                // The choices of how often it looks over what came in, worded.
                "organizeChoices": crate::Settings::ORGANIZE_CHOICES.iter().map(|&m| json!({ "minutes": m, "label": organize_label(m, l) })).collect::<Vec<_>>(),
                // The times the nightly revisit can be at, worded.
                "revisitChoices": crate::Settings::revisit_choices().map(|m| json!({ "at": m.text(), "label": tr!(l, "每天 {}", "Daily at {}", m.text()) })).collect::<Vec<_>>(),
                // What the add menu connects, and who the person is.
                "presets": presets,
                "parts": crate::sources::parts(&sources, &presets, self.k.cfg.features.apple_apps, l),
                "privacy": self.privacy_view(&s, l)?,
            },
            // The handoffs page (how passing work on goes, which projects may get it) and the goals
            // waiting for the person's go.
            "projects": projects,
            // How many of its proposals wait for the person: goals to send, routines to agree
            // to, plans to tidy a folder.
            "waiting": waiting,
            "working": working,
            "workingSince": working_since,
            "failure": failure,
            "today": {
                // The plans to tidy a folder waiting for the person.
                "tidyPlans": plans,
            },
            "followUps": self.follow_ups_view(&c, l)?,
            // The list of the briefs page; what opens its routines and the proposals that wait for the person.
            "briefRows": self.brief_rows(&s, &kept, !sources.is_empty(), &c, l)?,
            "routines": routines,
            "brief": self.brief_detail(&briefs, brief, &names, &c, l)?,
            "noBrief": no_brief,
            "briefs": crate::briefs::brief_list(&briefs, &c, l),
            "messages": messages,
            // What the person answers those of the messages' `asked` that wait for them with.
            "cards": asks.cards,
            "sources": source_rows,
            "sessions": crate::sources::sessions_words(&self.k.cfg.host_home, l),
            "wiki": wiki,
            "activity": self.activity_page(&entries, &briefs, &kept, &c, l)?,
            "talkable": step.is_none() || step == Some("sources"),
            "channels": self.channels_view(&c, l)?,
        }))
    }
}

/// What sending the briefs to channel `to` means: whose servers they go through, and when they wait.
fn brief_note(to: ChannelKind, l: Lang) -> String {
    let name = to.name(l);
    let through = tr!(l, "简报全文会经过{name}的服务器。", "The whole brief goes through {name}'s servers.");
    if to.traits().window.is_none() {
        return through;
    }
    tr!(
        l,
        "{through}{name}只在你最后一条消息后的 24 小时内能发，超过时等你下次在{name}里说话再发。",
        "{through} {name} takes it only within 24 hours of your last message there; after that it waits until you next write."
    )
}

/// 「现在收一遍」 on the sources page: greyed with what holds it while a collection the person
/// asked for, or the background's work, is under way; a look asked for then would only wait.
fn look_button(collecting: bool, back: Option<Job>, l: Lang) -> Value {
    let label = match back {
        _ if collecting => Some(tr!(l, "正在收…", "Collecting…")),
        Some(Job::Collect) => Some(tr!(l, "正在收…", "Collecting…")),
        Some(Job::Organize | Job::Revisit | Job::Merge) => Some(tr!(l, "归纳中", "Organizing")),
        Some(Job::Routine) => Some(tr!(l, "正在写草稿…", "Writing a draft…")),
        Some(Job::Reply | Job::Brief) | None => None,
    };
    json!({
        "busy": label.is_some(),
        "label": label.unwrap_or_else(|| tr!(l, "现在收一遍", "Collect Now")),
    })
}

impl Steward {
    /// The newest failure of `jobs`, as the page says it: which work and when as the title, what
    /// went wrong and what to do after it.
    pub(super) fn failed_problem(&self, jobs: &[Job], c: &Clock, l: Lang) -> Option<Problem> {
        self.failed_as(jobs, |p| p, c, l)
    }

    /// `p` for where its details are not shown (`Problem::without_details`), the model's key left
    /// out: a provider may quote it.
    pub(crate) fn told_whole(&self, p: Problem) -> Problem {
        let p = match self.steward_settings().and_then(|s| self.steward_key(&s)) {
            Ok(key) if !key.is_empty() => {
                Problem { title: p.title.replace(&key, "…"), detail: p.detail.replace(&key, "…"), ..p }
            }
            _ => p,
        };
        p.without_details()
    }

    /// `failed_problem`, what went wrong read by `read` first.
    pub(super) fn failed_as(
        &self,
        jobs: &[Job],
        read: impl Fn(Problem) -> Problem,
        c: &Clock,
        l: Lang,
    ) -> Option<Problem> {
        let failure = self.state.failure.lock().unwrap();
        let (job, f) = jobs.iter().filter_map(|&j| failure.get(&j).map(|f| (j, f))).max_by_key(|(_, f)| f.at)?;
        let what = match job {
            Job::Reply => tr!(l, "回你的消息", "Answering your message"),
            Job::Brief => tr!(l, "写简报", "Writing the brief"),
            Job::Organize => tr!(l, "归纳新内容", "Organizing what came in"),
            Job::Revisit => tr!(l, "回看 Wiki", "Revisiting the wiki"),
            Job::Collect => tr!(l, "收集连接的账号", "Collecting the connected accounts"),
            Job::Routine => tr!(l, "写草稿", "Writing a draft"),
            Job::Merge => tr!(l, "合并 Wiki 的冲突", "Merging the wiki's conflicts"),
        };
        let when = c.date_time_within(f.at, l);
        let p = read(Problem::of_error(&f.error, l));
        let why = &p.title;
        let title = tr!(l, "{when} {what}没做成：{why}", "{what} failed ({when}): {why}");
        let fix = match self.tried_again(job, c, l) {
            Some(again) if p.fix.is_empty() => again,
            Some(again) => tr!(l, "{}{again}", "{} {again}", p.fix),
            None => p.fix.clone(),
        };
        Some(Problem { title, fix, ..p }.logs(janus_base::problem::Logs::Steward))
    }
}

impl Steward {
    /// When background work `job` that failed is tried again, as the page says after what went
    /// wrong: once when Janus is opened, unless that was used up, then at its next time
    /// (`janus_kernel::when`). None for what the person asks for.
    fn tried_again(&self, job: Job, c: &Clock, l: Lang) -> Option<String> {
        use crate::store::activity::Timed;
        let (what, s) = (job.timed()?, self.steward_settings().ok()?);
        let once_more = janus_base::config::logged(self.once_more(what, &s), "reading what the steward tried")?;
        let next = |at: crate::DayMinute| {
            let (midnight, minute) = c.today();
            let day = if minute < at.get() { 0 } else { 24 * 3600 * 1000 };
            c.date_time_within(midnight + day + at.get() * 60 * 1000, l)
        };
        Some(match (what, once_more) {
            (Timed::Brief, true) => here!(
                l,
                "下次打开 Janus，或 Mac 从睡眠中醒来时，会补写一次；也可以点「现在写一份」。",
                "It is written once more the next time you open Janus or the Mac wakes; or click Write One Now."
            ),
            (Timed::Brief, false) if s.brief_on => {
                let at = next(s.brief_at);
                tr!(l, "{at} 照常写；也可以点「现在写一份」。", "The next is written {at}; or click Write One Now.")
            }
            (Timed::Brief, false) => tr!(l, "可以点「现在写一份」再写一次。", "Click Write One Now to write it again."),
            (Timed::Revisit, true) => here!(
                l,
                "下次打开 Janus，或 Mac 从睡眠中醒来时，会补看一次。",
                "It is done once more the next time you open Janus or the Mac wakes."
            ),
            (Timed::Revisit, false) => {
                let at = next(s.revisit_at);
                tr!(l, "{at} 照常回看。", "The next is {at}.")
            }
            (Timed::Organize, true) => here!(
                l,
                "没看完的留到下次一起看：下次打开 Janus、Mac 从睡眠中醒来，或到了下次的时间。",
                "What it did not get to waits for the next look: when you open Janus, when the Mac wakes, or at its next time."
            ),
            (Timed::Organize, false) => {
                tr!(l, "没看完的留到下次的时间一起看。", "What it did not get to waits for the next look, at its time.")
            }
        })
    }
}

/// One format the model settings offer: its name with the path it requests, what the address
/// field says, and the placeholders.
fn api_choice(k: crate::ApiKind, l: Lang) -> Value {
    let (label, path, url) = (k.label(), k.path(), k.default_url());
    let detail = match k {
        crate::ApiKind::Anthropic => {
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
        "modelHint": match k { crate::ApiKind::Anthropic => "claude-sonnet-5-5", _ => "gpt-5" },
    })
}

pub(super) fn organize_label(minutes: u32, l: Lang) -> String {
    match minutes {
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
    use super::activity::{activity_line, kept};
    use super::delivery::why_unsent;
    use super::*;
    use crate::store::channels::Delivery as D;

    /// Something not sent and a message not answered give the same reasons, except a message
    /// part of whose answer went (answered), and one Janus stopped on (never answered now).
    #[test]
    fn what_did_not_go_to_wechat_says_why() {
        let why_unsent = |d, l| why_unsent(ChannelKind::Wechat, d, l);
        let unanswered = |d| {
            unanswered_because(ChannelKind::Wechat.into(), d, Lang::En).map(|v| v["text"].as_str().unwrap().to_string())
        };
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
        let v = unanswered_because(ChannelKind::Wechat.into(), D::Failed, Lang::Zh).unwrap();
        assert_eq!((v["ok"].as_bool(), v["text"].as_str()), (Some(false), Some("没回答：管家出错了")));
    }

    /// Each activity row says what the steward did, with the names and counts it did it with.
    #[test]
    fn each_log_row_says_what_was_done() {
        use crate::store::activity::AnsweredLog;
        use crate::store::activity::BriefLog;
        use crate::store::activity::CollectedLog;
        use crate::store::activity::DispatchedFrom;
        use crate::store::activity::DispatchedLog;
        use crate::store::activity::DraftedLog;
        use crate::store::activity::FollowUpChangedLog;
        use crate::store::activity::FollowUpClosedLog;
        use crate::store::activity::FollowUpLog;
        use crate::store::activity::FollowUpWas;
        use crate::store::activity::OrganizedLog;
        use crate::store::activity::PassedTo;
        use crate::store::activity::RelayedLog;
        use crate::store::activity::RevisitedLog;
        use crate::store::activity::StoppedLog;
        use crate::store::activity::SuggestedLog;
        use crate::store::activity::TidiedLog;
        use crate::store::activity::TidyLookedLog;
        use crate::store::activity::WikiLog;
        use crate::store::activity::{BriefNothingLog, CheckedLog, NothingNewLog, Timed, TriedLog};
        use crate::store::activity::{RoutineChangedLog, RoutineDraftedLog};
        use crate::store::routines::RoutineState;
        let row = |data: ActivityData| {
            activity_line(&Activity { id: "l".into(), by: None, data, at: 0, undone_at: None }, Lang::En)
        };
        let s = |x: &str| x.to_string();
        let team = || PassedTo::Team { project: s("Site"), team: s("Crew") };
        let chat = || PassedTo::Chat { with: s("Codex"), project: None };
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
            (ActivityData::NothingNew(NothingNewLog {}), "Looked: nothing new"),
            (ActivityData::BriefNothing(BriefNothingLog {}), "Looked: nothing new for a brief"),
            (ActivityData::Tried(TriedLog { what: Timed::Brief, slot: 0, made_up: false }), "Began on time"),
            (
                ActivityData::Checked(CheckedLog { source: s("s"), slot: 0, made_up: false, went: None }),
                "Collected on time",
            ),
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
            (
                ActivityData::RoutineChanged(RoutineChangedLog {
                    routine: 3,
                    name: s("Weekly"),
                    from: RoutineState::Active,
                    to: RoutineState::Paused,
                }),
                "Paused Weekly",
            ),
            (ActivityData::RoutineDrafted(RoutineDraftedLog { routine: 3, name: s("Weekly") }), "Wrote Weekly"),
            (ActivityData::Brief(BriefLog { brief: s("b"), collected: vec![] }), ""),
            (
                ActivityData::Dispatched(DispatchedLog {
                    from: DispatchedFrom::FollowUp(s("f")),
                    run: s("r"),
                    to: team(),
                    goal: s("ship"),
                }),
                "To the team “Crew”, in Site: ship",
            ),
            (
                ActivityData::Dispatched(DispatchedLog {
                    from: DispatchedFrom::Dispatch(s("d")),
                    run: s("r"),
                    to: chat(),
                    goal: s("ship"),
                }),
                "A temporary chat with Codex: ship",
            ),
            (
                ActivityData::Drafted(DraftedLog { dispatch: s("d"), to: team(), goal: s("ship"), code: 3 }),
                "Wrote draft 3 (To the team “Crew”, in Site): ship",
            ),
            (
                ActivityData::Relayed(RelayedLog { run: s("r"), to: team(), text: s("hurry") }),
                "Passed on to the team Crew in the Site project: hurry",
            ),
            (
                ActivityData::Answered(AnsweredLog { run: s("r"), to: team(), n: 2, answer: s("yes") }),
                "Replied to the team Crew in the Site project #2 for you: yes",
            ),
            (
                ActivityData::Stopped(StoppedLog { run: s("r"), to: team(), reason: None, rework: false }),
                "Stopped the run of the team Crew in the Site project",
            ),
            (
                ActivityData::Stopped(StoppedLog { run: s("r"), to: team(), reason: None, rework: true }),
                "Stopped the rework of the team Crew in the Site project",
            ),
            (
                ActivityData::Stopped(StoppedLog {
                    run: s("r"),
                    to: chat(),
                    reason: Some(s("not now")),
                    rework: false,
                }),
                "Stopped the turn of the temporary chat with Codex: not now",
            ),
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

    /// A command shows as one line however long it is, the whole of it on hover (`detail`); the
    /// commands of one reply are one chip under it, saying how many ran and how many went wrong,
    /// and the other rows of the reply stay as they are.
    #[test]
    fn commands_show_as_one_line_and_a_replys_as_one_chip() {
        use crate::store::activity::{FollowUpLog, RanEnd, RanLog};
        let ran = |id: &str, command: &str, end, ms| Activity {
            id: id.into(),
            by: Some("m".into()),
            data: ActivityData::Ran(RanLog { command: command.into(), end: Some(end), ms }),
            at: 0,
            undone_at: None,
        };
        let script = "ego-browser nodejs <<'EOF'\nconst task = await taskSpace(3);\nEOF";
        let long = format!("echo {}", "x".repeat(100));
        let ok = RanEnd::Exited { code: 0 };
        let rows = [
            ran("a", script, ok.clone(), 1200),
            Activity {
                id: "f".into(),
                by: Some("m".into()),
                data: ActivityData::FollowUp(FollowUpLog { follow_up: "f".into(), text: "call Bob".into() }),
                at: 0,
                undone_at: None,
            },
            ran("b", &long, RanEnd::Exited { code: 1 }, 300),
            ran("c", "ls", ok.clone(), 0),
        ];
        assert_eq!(activity_line(&rows[0], Lang::Zh), "运行了 ego-browser nodejs <<'EOF' …（1 秒）");
        let clipped = activity_line(&rows[2], Lang::En);
        assert_eq!(clipped, format!("Ran echo {} …: exit code 1 (0s)", "x".repeat(55)));
        assert_eq!(activity_line(&rows[3], Lang::En), "Ran ls (0s)");

        let chips = kept(&rows.iter().collect::<Vec<_>>(), |_| false, Lang::Zh);
        let said: Vec<(&str, &str)> =
            chips.iter().map(|c| (c["label"].as_str().unwrap(), c["text"].as_str().unwrap())).collect();
        assert_eq!(said, [("Shell", "运行了 3 条命令，1 条没正常结束（共 2 秒）"), ("跟进", "call Bob")]);
        let detail = chips[0]["detail"].as_str().unwrap();
        assert_eq!(detail.lines().count(), 3, "{detail}");
        assert!(detail.lines().nth(1).unwrap().contains("退出码 1"), "{detail}");

        // One command is its own line, the whole of it in detail when the line shows part of it.
        let one = |r: &Activity| kept(&[r], |_| false, Lang::Zh).remove(0);
        assert_eq!(one(&rows[0])["text"], "运行了 ego-browser nodejs <<'EOF' …（1 秒）");
        assert_eq!(one(&rows[0])["detail"], script);
        assert_eq!(one(&rows[3])["detail"], serde_json::Value::Null);
    }
}
