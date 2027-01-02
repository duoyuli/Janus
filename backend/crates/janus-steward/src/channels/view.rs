//! The chat channels as the app shows them: where each connection stands, in the person's language,
//! with what the app draws (the code to scan) and the words of each button.

use super::bind::{Bind, BindError, Stage, Step};
use super::{ChannelKind, Trouble, Way, Words};
use crate::Steward;
use crate::store::channels::{ChannelLink, ChannelsDb, Lapse};
use anyhow::Result;
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::problem::{Problem, Target};
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::wire_enum;
use serde_json::{Value, json};

wire_enum! {
    /// Where a channel's connection stands, as its page shows it.
    pub enum State {
        Off = "off",
        Binding = "binding",
        Connected = "connected",
        /// It takes nothing until the person connects again.
        Lapsed = "lapsed",
    }
}

/// A channel's part of the page, with what the page as a whole goes by.
struct Shown {
    kind: ChannelKind,
    state: State,
    /// Connected once, but something about it waits for the person, or stops what they write from coming.
    amiss: bool,
    /// Where it stands, in a word or two.
    says: String,
    view: Value,
}

impl Shown {
    fn linked(&self) -> bool {
        matches!(self.state, State::Connected | State::Lapsed)
    }
}

impl Steward {
    /// Every channel's page, one of them in sight at a time, and the channel that gets what was not asked for.
    pub(crate) fn channels_view(&self, c: &Clock, l: Lang) -> Result<Value> {
        let shown: Vec<Shown> = ChannelKind::ALL.iter().map(|k| self.channel_view(*k, c, l)).collect::<Result<_>>()?;
        Ok(json!({
            "line": tr!(
                l,
                "和这里是同一段对话：在哪边问，就在哪边回答。",
                "It is the same conversation as here: wherever you ask is where it answers."
            ),
            "bar": bar(&shown, l),
            "first": first(&shown),
            "push": self.push_view(l)?,
            "rows": shown.into_iter().map(|s| s.view).collect::<Vec<_>>(),
        }))
    }

    /// Where what nobody asked for goes, with the channels to pick from when there are several; none with no
    /// channel connected.
    fn push_view(&self, l: Lang) -> Result<Option<Value>> {
        let links = self.k.db.channel_links()?;
        let Some(to) = self.push_to()? else { return Ok(None) };
        let choices: Vec<Value> =
            in_order(&links).map(|k| json!({ "value": k.channel, "label": k.channel.name(l) })).collect();
        // What `Steward::push_to` is asked for. Of a run that is not the steward's, its end is not among it
        // (`other_writes`); one dispatched in the app is told there alone.
        let mut line = tr!(
            l,
            "没人问也会发的只发到这一个，经过它的服务器：简报（开着时）、到期的跟进、Janus 自己出的事和升级说明，以及任务的提问、等审批、失败和等得太久，不是管家派出的也算。你在聊天应用里让它做的，结果和草稿也发到这里；在应用里让它派出的，只写在应用里。",
            "What goes without your asking goes to this one alone, through its servers: briefs (when on), follow-ups due, trouble with Janus and what an upgrade changes, and runs that ask, wait for approval, fail or wait too long, also those the steward did not dispatch. What you had it do from a chat app reports here too; what you had it dispatch in the app is told in the app only."
        );
        let stopped = |k: &&ChannelLink| k.channel == to && k.lapse.is_some_and(|x| x.how == Lapse::Stopped);
        if links.iter().any(|k| stopped(&k)) {
            line.push_str(&tr!(
                l,
                "{}的连接失效了，现在都发不出去，重新连接后才会再发。",
                " The {} connection lapsed: none of this goes until you connect again.",
                to.name(l)
            ));
        }
        Ok(Some(json!({
            "label": tr!(l, "主动提醒发到", "Send reminders to"),
            "line": line,
            "value": to,
            "name": to.name(l),
            "choices": if choices.len() > 1 { choices } else { vec![] },
        })))
    }

    /// Channel `kind`'s page.
    fn channel_view(&self, kind: ChannelKind, c: &Clock, l: Lang) -> Result<Shown> {
        let (binding, error) = match &*self.state.channels.of(kind).bind.lock().unwrap() {
            Bind::Idle => (None, None),
            Bind::Under { binding, .. } => (Some(binding.clone()), None),
            Bind::Failed(e) => (None, Some(e.clone())),
        };
        let (name, traits, words) = (kind.name(l), kind.traits(), kind.words(l));
        let link = self.channel_creds(kind)?.map(|c| c.link);
        let error = error.map(|e| bind_problem(e, name, l));
        let shared = json!({
            "id": kind,
            "name": name,
            "intro": intro(name, traits.window.is_some(), &words, l),
            "problem": null,
            "binding": null,
            "mark": null,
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
        let shown = |state: State, amiss: bool, says: String, more: Value| {
            let mut view = shared;
            view["state"] = json!(state);
            view.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            Shown { kind, state, amiss, says, view }
        };
        if let Some(b) = binding {
            let (title, line) = (traits.stage)(&b.stage, &b.code, l);
            let scans = matches!(b.stage.step(), Step::Scan | Step::Scanned);
            let more = json!({
                "title": title,
                "line": line,
                "binding": {
                    "step": b.stage.step(),
                    "qr": b.code.qr.filter(|_| scans),
                    "link": b.code.link.filter(|_| scans).map(|url| json!({ "label": words.open_link, "url": url })),
                    "say": b.code.say.filter(|_| scans).map(|text| json!({ "label": words.say_label, "text": text })),
                    "who": match &b.stage {
                        Stage::Confirm { who } => Some(json!({ "name": who, "confirm": words.confirm })),
                        _ => None,
                    },
                    "wrong": b.stage == Stage::Code { wrong: true },
                    "steps": words.steps,
                    "codeHint": words.code_hint,
                    "codePlaceholder": words.code_placeholder,
                    "qrLabel": words.qr_label,
                },
            });
            return Ok(shown(State::Binding, false, String::new(), more));
        }
        let Some(link) = link else {
            let says = tr!(l, "还没连接", "Not connected");
            let more = json!({
                "title": says,
                "line": words.connect,
                "problem": error,
                // The intro shows once they choose to connect; the button under it says they read it.
                // Named, as there is one for each channel.
                "open": tr!(l, "连接{name}", "Connect {name}"),
                "ways": ways(words.ways),
            });
            return Ok(shown(State::Off, false, says, more));
        };
        let linked = |says: &str, problem: Option<Problem>| {
            let title =
                if link.bot_name.is_empty() { says.to_string() } else { format!("{says} · {}", link.bot_name) };
            let (tone, label) = match problem {
                Some(_) => (Tone::Amber, tr!(l, "要处理", "Needs attention")),
                None => (Tone::Gray, tr!(l, "已连接", "Connected")),
            };
            json!({
                "title": title,
                // Lapsed, it gets nothing they write: how long it could reply is beside the point.
                "line": standing(&link, traits.window.filter(|_| link.lapse.is_none()), name, c, l),
                "mark": { "tone": tone, "label": label },
                "problem": problem,
                "disconnect": tr!(l, "断开", "Disconnect"),
            })
        };
        if let Some(lapse) = link.lapse {
            let says = tr!(l, "连接失效", "Connection lapsed");
            let next = match lapse.how {
                Lapse::Paused => words.paused,
                Lapse::Stopped => words.stopped,
            };
            let why = || {
                let title = tr!(l, "{name}的连接失效了", "The {name} connection lapsed");
                Problem::user(title, format!("{}{}{next}", words.lapsed, l.pick("", " ")))
            };
            // Connecting again did not come about either: that is what is said now.
            let mut problem = error.unwrap_or_else(why);
            if problem.actions.is_empty() {
                problem = problem.action(tr!(l, "重新连接", "Connect Again"), Target::Retry);
            }
            let mut more = linked(&says, Some(problem));
            more["ways"] = ways(words.ways);
            return Ok(shown(State::Lapsed, true, says, more));
        }
        let fine = tr!(l, "已连接", "Connected");
        Ok(match (self.channel_problem(kind, l), self.files_permit(&link, l)?) {
            (Some(problem), _) => {
                let says = tr!(l, "暂时收不到消息", "Not receiving for now");
                let more = linked(&says, Some(problem));
                shown(State::Connected, true, says, more)
            }
            (None, Some(permit)) => {
                let title = tr!(l, "机器人缺少发文件的权限", "The bot lacks permission to send files");
                let page = tr!(l, "打开权限页", "Open Permissions");
                let problem = Problem::user(title, permit.how).action(page, Target::Link { url: permit.url });
                let more = linked(&fine, Some(problem));
                shown(State::Connected, true, tr!(l, "还不能发文件", "Cannot send files yet"), more)
            }
            (None, None) => {
                let more = linked(&fine, None);
                shown(State::Connected, false, fine, more)
            }
        })
    }

    /// Why `kind`, connected, receives nothing for now; none while it does.
    pub(crate) fn channel_problem(&self, kind: ChannelKind, l: Lang) -> Option<Problem> {
        let trouble = self.state.channels.of(kind).trouble.lock().unwrap().clone();
        trouble.map(|t| receive_problem(t, kind.name(l), l))
    }
}

/// `links` in the order every list of the channels has (`ChannelKind`), not the one they were connected in, which
/// decides where what nobody asked for goes (`Steward::push_to`).
pub(super) fn in_order(links: &[ChannelLink]) -> impl Iterator<Item = &ChannelLink> {
    ChannelKind::ALL.iter().filter_map(|k| links.iter().find(|l| l.channel == *k))
}

/// The line under a channel connected: when the person wrote there last, how long it can write to them by that
/// (`window`), and whose account is listened to, where the channel names it.
fn standing(link: &ChannelLink, window: Option<i64>, name: &str, c: &Clock, l: Lang) -> String {
    let last = link.last_in.map(|at| format!("{} {}", l.pick("最近收到", "Last message"), c.date_time_within(at, l)));
    let heard = match (last, window, link.last_in) {
        (None, None, _) => tr!(l, "还没收到过消息", "No message yet"),
        (None, Some(_), _) => tr!(
            l,
            "还没收到过消息；你在{name}里发一句后，24 小时内能回你",
            "No message yet; write in {name} and it can reply for 24 hours"
        ),
        (Some(last), Some(window), Some(at)) if at + window > c.now => {
            tr!(l, "{last}，之后 24 小时内能回你", "{last}; it can reply for 24 hours from then")
        }
        (Some(last), Some(_), _) => {
            tr!(l, "{last}，已过 24 小时，等你在{name}里再发一句", "{last}; past 24 hours, write in {name} again")
        }
        (Some(last), None, _) => last,
    };
    match link.user_name.as_str() {
        "" => heard,
        who => tr!(l, "{heard} · 只认你的账号 {who}", "{heard} · Only listens to you, {who}"),
    }
}

/// The channel in sight when the person comes to the settings: the one they are connecting, else one that needs
/// them, else one connected, else the first. Only what is there as they come counts: the app stays where it is after.
fn first(shown: &[Shown]) -> ChannelKind {
    let find = |f: fn(&Shown) -> bool| shown.iter().find(|s| f(s));
    let at = find(|s| s.state == State::Binding).or_else(|| find(|s| s.amiss)).or_else(|| find(Shown::linked));
    at.map_or(ChannelKind::ALL[0], |s| s.kind)
}

/// The ways to connect, as the page shows them.
fn ways(ways: Vec<Way>) -> Value {
    let input = |i: super::Input| {
        let choices: Vec<Value> = i.choices.iter().map(|(v, name)| json!({ "value": v, "label": name })).collect();
        json!({ "key": i.key, "label": i.label, "placeholder": i.placeholder, "secret": i.secret, "choices": choices })
    };
    let way = |w: Way| {
        let inputs: Vec<Value> = w.inputs.into_iter().map(input).collect();
        json!({ "id": w.id, "name": w.name, "guide": w.guide, "inputs": inputs, "button": w.button })
    };
    ways.into_iter().map(way).collect()
}

/// What the steward's page says of them in its top bar, and whether that needs the person: the one
/// connected, how many are, or the one that lapsed or receives nothing for now.
fn bar(shown: &[Shown], l: Lang) -> Value {
    let amiss = shown.iter().find(|s| s.amiss);
    let linked: Vec<&Shown> = shown.iter().filter(|s| s.linked()).collect();
    let text = match (amiss, &linked[..]) {
        (Some(one), _) | (None, &[one]) => format!("{} · {}", one.kind.name(l), one.says),
        (None, []) => tr!(l, "连接聊天渠道", "Connect a chat app"),
        (None, many) => {
            let n = many.len();
            tr!(l, "{n} 个聊天渠道已连接", "{n} chat apps connected")
        }
    };
    json!({ "text": text, "lapsed": amiss.is_some() })
}

/// What the person reads before they connect `name`: whose servers it goes through, what is sent
/// there unasked, who is listened to, what can be done there, and when it may not go.
fn intro(name: &str, window: bool, words: &Words, l: Lang) -> Vec<String> {
    let mut intro = vec![words.servers.clone()];
    intro.push(tr!(
        l,
        "不是它派出的任务，提问、等你审批或输入、失败、等得太久时，内容也会发到{name}，经过{name}的服务器。",
        "Runs it did not dispatch are sent to {name} too, through {name}'s servers, when they ask you something, wait for your approval or input, fail, or wait too long."
    ));
    intro.push(tr!(
        l,
        "Janus 自己出了要你处理的事（Agent 登录失效、信息源连不上、Wiki 同步停了），Agent 的额度快用完、用完了，或者升级改变了管家存下、发出的内容，也会发到{name}。",
        "Trouble with Janus itself that needs you (an Agent's sign-in expired, a source out of reach, wiki sync stopped), an Agent's quota almost or all used up, and an upgrade that changes what the steward keeps or sends, are sent to {name} too."
    ));
    intro.push(files_line(name, l));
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

/// Whose servers files go through in `name`, and where they are kept: before connecting, and to who connected before
/// files went there.
pub(crate) fn files_line(name: &str, l: Lang) -> String {
    here!(
        l,
        "你在{}里发给它的文件，和你让它发给你的文件，都经过{}的服务器，也可能存在那里。收下的存在这台 Mac 上，清空对话时一起删。",
        "Files you send it in {}, and files you ask it to send you, go through {}'s servers and may be stored there. Those it takes are kept on this Mac and deleted when you clear the conversation.",
        name,
        name
    )
}

/// Why a connected channel receives nothing for now, and what to do. It goes on trying by itself.
fn receive_problem(trouble: Trouble, name: &str, l: Lang) -> Problem {
    match trouble {
        Trouble::Told(words) => words(l),
        Trouble::Unreached(why) => janus_base::problem::net::reach(&why, Some(name), l)
            .unwrap_or_else(|| Problem::unknown(tr!(l, "{name}连不上", "{name} can't be reached"), &why, l)),
    }
}

/// Why the last binding ended without a connection, and what to do.
fn bind_problem(e: BindError, name: &str, l: Lang) -> Problem {
    let again = l.pick("重新连接", "Connect Again");
    match e {
        BindError::Told(words) => words(l),
        BindError::TimedOut => Problem::wait(
            l.pick("等了太久没有连上", "It took too long to connect"),
            l.pick(
                "点「重新连接」再来一次。每次都等不到的，检查一下网络。",
                "Choose Connect Again. If it takes too long every time, check the network.",
            ),
        )
        .action(again, Target::Retry),
        BindError::Failed(why) => janus_base::problem::account::failed(&why, name, l)
            .unwrap_or_else(|| Problem::unknown(tr!(l, "{name}没连上", "{name} didn't connect"), &why, l))
            .action(again, Target::Retry),
    }
}
