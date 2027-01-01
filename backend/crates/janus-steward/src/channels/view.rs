//! The chat channels as the app shows them: where each connection stands, in the person's language,
//! with what the app draws (the code to scan) and the words of each button.

use super::bind::{Bind, BindError, Stage, Step};
use super::{ChannelKind, Words};
use crate::Steward;
use crate::store::channels::Lapse;
use anyhow::Result;
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::problem::{Problem, Target};
use janus_base::text::Clock;
use janus_base::tr;
use serde_json::{Value, json};

impl Steward {
    /// Every channel's page, and the channel that gets what was not asked for.
    pub(crate) fn channels_view(&self, c: &Clock, l: Lang) -> Result<Value> {
        let rows: Vec<Value> = ChannelKind::ALL.iter().map(|k| self.channel_view(*k, c, l)).collect::<Result<_>>()?;
        Ok(json!({ "bar": bar(&rows, l), "rows": rows }))
    }

    /// Channel `kind`'s page.
    fn channel_view(&self, kind: ChannelKind, c: &Clock, l: Lang) -> Result<Value> {
        let (binding, error) = match &*self.state.channels.of(kind).bind.lock().unwrap() {
            Bind::Idle => (None, None),
            Bind::Under { binding, .. } => (Some(binding.clone()), None),
            Bind::Failed(e) => (None, Some(e.clone())),
        };
        let (name, traits, words) = (kind.name(l), kind.traits(), kind.words(l));
        let link = self.channel_creds(kind)?.map(|c| c.link);
        // Said before connecting, and while connected: these runs are not the steward's own.
        let other_runs = tr!(
            l,
            "不是它派出的任务，提问、等你审批或输入、失败、等得太久时，内容也会发到{name}，经过{name}的服务器。",
            "Runs it did not dispatch are sent to {name} too, through {name}'s servers, when they ask you something, wait for your approval or input, fail, or wait too long."
        );
        let mut view = json!({
            "id": kind,
            "name": name,
            "intro": intro(name, traits.window.is_some(), &words, &other_runs, l),
            "about": {
                "title": tr!(l, "在{name}里说的话", "What you say in {name}"),
                "text": tr!(
                    l,
                    "和这里的对话是同一段，标着「{name}」。它只回到你发消息的那一边：在{name}里问，回答发回{name}；在这里问，只在这里回答。",
                    "It is the same conversation as here, marked \"{name}\". Answers go back where you asked: asked in {name}, the answer goes to {name}; asked here, it stays here."
                ),
            },
            "otherRuns": other_runs,
            "problem": error.map(|e| bind_problem(e, name, l)),
            "binding": null,
            "rows": [],
            "note": null,
            "cancel": tr!(l, "取消", "Cancel"),
            "submit": tr!(l, "提交", "Submit"),
            "confirm": {
                "title": tr!(l, "断开{name}？", "Disconnect {name}?"),
                "text": tr!(
                    l,
                    "在{name}里发的消息它不再收，也不再回；对话里已经有的留着。",
                    "It no longer reads or answers what you write in {name}; what is already in the conversation stays."
                ),
                "ok": tr!(l, "断开", "Disconnect"),
            },
        });
        if let Some(b) = binding {
            let (title, line) = (traits.stage)(&b.stage, l);
            stands(&mut view, "binding", Tone::Blue, title, line);
            view["binding"] = json!({
                "step": b.stage.step(),
                "qr": (!b.qr.is_empty() && b.stage.step() != Step::Code).then_some(b.qr.clone()),
                "wrong": b.stage == Stage::Code { wrong: true },
                "steps": words.steps,
                "codeHint": words.code_hint,
                "codePlaceholder": words.code_placeholder,
                "qrLabel": words.qr_label,
            });
            return Ok(view);
        }
        let Some(link) = link else {
            stands(&mut view, "off", Tone::Gray, name.to_string(), words.connect);
            // The intro shows once they choose to connect; the button under it says they read it.
            view["open"] = json!(tr!(l, "连接", "Connect"));
            view["button"] = json!(words.connect_button);
            return Ok(view);
        };
        view["disconnect"] = json!(tr!(l, "断开", "Disconnect"));
        if let Some(lapse) = link.lapse {
            stands(
                &mut view,
                "lapsed",
                Tone::Amber,
                tr!(l, "{name} · 连接失效", "{name} · Connection lapsed"),
                words.lapsed,
            );
            view["note"] = json!(match lapse.how {
                Lapse::Paused => words.paused,
                Lapse::Stopped => words.stopped,
            });
            view["button"] = json!(tr!(l, "重新连接", "Connect again"));
            return Ok(view);
        }
        stands(&mut view, "connected", Tone::Green, tr!(l, "{name} · 已连接", "{name} · Connected"), String::new());
        let last = link.last_in.map_or_else(|| tr!(l, "还没有", "None yet"), |at| c.date_time(at, l));
        let mut rows = vec![
            json!({ "label": tr!(l, "连接时间", "Connected"), "value": c.date_time(link.connected_at, l) }),
            json!({ "label": tr!(l, "最近收到", "Last message"), "value": last }),
        ];
        if let Some(window) = traits.window {
            let until = match link.last_in {
                Some(at) if at + window > c.now => {
                    tr!(l, "{} 起 24 小时内能回你", "Can reply for 24 hours from {}", c.date_time_within(at, l))
                }
                Some(_) => tr!(l, "已过 24 小时，等你在{name}里再发一句", "Past 24 hours: write to it in {name} again"),
                None => tr!(l, "你在{name}里发一句之后的 24 小时内", "For 24 hours after you write to it in {name}"),
            };
            rows.push(json!({ "label": tr!(l, "回复期限", "Replies"), "value": until }));
        }
        view["rows"] = json!(rows);
        Ok(view)
    }
}

/// What the steward's page says of them in its top bar, and whether that needs the person: the one
/// connected, how many are, or the one that lapsed.
fn bar(rows: &[Value], l: Lang) -> Value {
    let of = |state: &str| rows.iter().filter(|r| r["state"] == state).map(|r| &r["title"]).collect::<Vec<_>>();
    let (lapsed, connected) = (of("lapsed"), of("connected"));
    let text = match (lapsed.first(), &connected[..]) {
        (Some(one), _) => (*one).clone(),
        (None, []) => json!(tr!(l, "连接聊天渠道", "Connect a chat app")),
        (None, [one]) => (*one).clone(),
        (None, many) => {
            let n = many.len();
            json!(tr!(l, "{n} 个聊天渠道已连接", "{n} chat apps connected"))
        }
    };
    json!({ "text": text, "lapsed": !lapsed.is_empty() })
}

/// Where a channel's connection stands, with the colour of its dot and what to do.
fn stands(view: &mut Value, state: &str, tone: Tone, title: String, line: String) {
    view["state"] = json!(state);
    view["tone"] = json!(tone);
    view["title"] = json!(title);
    view["line"] = json!(line);
}

/// What the person reads before they connect `name`: whose servers it goes through, what is sent
/// there unasked, who is listened to, what can be done there, and when it may not go.
fn intro(name: &str, window: bool, words: &Words, other_runs: &str, l: Lang) -> Vec<String> {
    let mut intro = vec![words.servers.clone(), other_runs.to_string()];
    intro.push(tr!(
        l,
        "Janus 自己出了要你处理的事（Agent 登录失效、信息源连不上、Wiki 同步停了），Agent 的额度快用完、用完了，或者升级改变了管家存下、发出的内容，也会发到{name}。",
        "Trouble with Janus itself that needs you (an Agent's sign-in expired, a source out of reach, wiki sync stopped), an Agent's quota almost or all used up, and an upgrade that changes what the steward keeps or sends, are sent to {name} too."
    ));
    intro.push(words.only.clone());
    intro.push(here!(
        l,
        "在{}里只有对话，没有撤销和设置的按钮；你让它做时，它在{}里也能用命令改 Janus 的设置。",
        "In {} there is only the conversation, with no buttons for undoing or settings; when you ask it to in {}, it can change Janus's settings with commands too.",
        name,
        name
    ));
    if window {
        intro.push(here!(
            l,
            "{}只在你最后一条消息后的 24 小时内能发，超过时等你下次在{}里说话再发；那时已经写好超过 24 小时的不再发，只留在这台 Mac 上。",
            "{} takes messages only within 24 hours of your last message there; after that they wait until you next write in {}. Any more than 24 hours old by then are not sent and stay on this Mac.",
            name,
            name
        ));
    }
    intro.push(here!(
        l,
        "这台 Mac 睡眠或关机时它不回答，醒来后补上。",
        "While this Mac sleeps or is off it does not answer; it catches up when it wakes."
    ));
    intro
}

/// Why the last binding ended without a connection, and what to do.
fn bind_problem(e: BindError, name: &str, l: Lang) -> Problem {
    let again = l.pick("重新连接", "Connect Again");
    match e {
        BindError::Told(words) => words(l),
        BindError::TimedOut => Problem::wait(
            l.pick("等了太久没有连上", "It took too long to connect"),
            l.pick("检查网络后点「重新连接」。", "Check the network, then choose Connect Again."),
        )
        .action(again, Target::Retry),
        BindError::Failed(why) => janus_base::problem::account::failed(&why, name, l)
            .unwrap_or_else(|| Problem::unknown(tr!(l, "{name}没连上", "{name} didn't connect"), &why, l))
            .action(again, Target::Retry),
    }
}
