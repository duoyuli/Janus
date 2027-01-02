//! What went to a chat channel, in words: a brief's or an answer's delivery, why one was not sent, and
//! why a message from one went unanswered.

use super::*;

/// How an answer went back to the channel it was asked in, as it is written under the answer: that it
/// did, or why not; none while it is on its way.
pub(super) fn delivery(to: ChannelKind, d: Delivery, l: Lang) -> Option<Value> {
    let name = to.name(l);
    match (d, why_unsent(to, d, l)) {
        (Delivery::Pending | Delivery::Again | Delivery::Sending, _) => None,
        (Delivery::Merged, _) => Some(json!({ "ok": true, "text": merged(name, l) })),
        (_, None) => Some(json!({ "ok": true, "text": tr!(l, "已发回{name}", "Sent to {name}") })),
        (_, Some(why)) => {
            Some(json!({ "ok": false, "text": tr!(l, "没发回{name}：{why}", "Not sent to {name}: {why}") }))
        }
    }
}

/// How a brief or a draft went to its channel, as its line on the page goes on: sent, waiting, or why not.
pub(crate) fn brief_delivery(sent: Sent, l: Lang) -> String {
    let words = note_delivery(sent, l)["text"].as_str().unwrap_or_default().to_string();
    let mut rest = words.chars();
    rest.next().map(|first| first.to_lowercase().chain(rest).collect()).unwrap_or_default()
}

/// How a note Janus wrote in the conversation went to its channel, as its card says it.
pub(crate) fn note_delivery(sent: Sent, l: Lang) -> Value {
    let (name, d) = (sent.channel.name(l), sent.outcome);
    match (d, why_unsent(sent.channel, d, l)) {
        (Delivery::Pending | Delivery::Again | Delivery::Sending, _) if sent.channel.traits().window.is_some() => {
            json!({ "ok": false, "text": tr!(
                l,
                "还没发到{name}：{name}只在你说话后的 24 小时内能发，你下次在{name}里说话时先发它",
                "Not in {name} yet: {name} takes it only within 24 hours of your last message; it goes first when you next write there"
            ) })
        }
        (Delivery::Pending | Delivery::Again | Delivery::Sending, _) => {
            json!({ "ok": false, "text": tr!(l, "还没发到{name}，连上后就发", "Not in {name} yet; it goes once {name} can be reached") })
        }
        (Delivery::Merged, _) => json!({ "ok": true, "text": merged(name, l) }),
        (_, None) => json!({ "ok": true, "text": tr!(l, "已发到{name}", "Sent to {name}") }),
        (_, Some(why)) => json!({ "ok": false, "text": tr!(l, "没发到{name}：{why}", "Not sent to {name}: {why}") }),
    }
}

/// A run's note that went to channel `name` with the others that waited, in one message.
fn merged(name: &str, l: Lang) -> String {
    tr!(l, "已和期间的其他消息合成一条发到{name}", "Sent to {name} in one message with the others that waited")
}

/// Why something did not go to channel `to`; none when it went, or is still on its way.
pub(super) fn why_unsent(to: ChannelKind, d: Delivery, l: Lang) -> Option<String> {
    let name = to.name(l);
    Some(match d {
        Delivery::Pending | Delivery::Again | Delivery::Sending | Delivery::Sent | Delivery::Merged => return None,
        Delivery::Settled => tr!(l, "已经处理过了", "it was dealt with already"),
        Delivery::Partial => tr!(l, "只发出了前面一部分", "only its first part went"),
        Delivery::Expired => tr!(l, "已超过 24 小时", "more than 24 hours later"),
        Delivery::Lapsed => tr!(l, "{name}连接失效了", "the {name} connection lapsed"),
        Delivery::Network => tr!(l, "连不上{name}", "{name} could not be reached"),
        Delivery::Refused => tr!(l, "{name}没有收下", "{name} did not take it"),
        Delivery::Disconnected => tr!(l, "{name}已断开", "{name} was disconnected"),
        Delivery::Interrupted => tr!(l, "Janus 中途停了", "Janus stopped meanwhile"),
        Delivery::Failed => tr!(l, "管家出错了", "the steward failed"),
        Delivery::TooBig => match to.traits().give_max {
            Some(max) => {
                let max = max / crate::channels::MB;
                tr!(l, "{name}里最多发 {max} MB", "files there can be up to {max} MB")
            }
            None => tr!(l, "文件太大，{name}不收", "{name} does not take a file this large"),
        },
        Delivery::NotAllowed => {
            tr!(l, "你在{name}里的机器人还不能发文件", "your bot in {name} may not send files yet")
        }
    })
}

/// Why a message the person wrote got no answer; none while it waits for one.
pub(super) fn unanswered_because(from: Via, d: Delivery, l: Lang) -> Option<Value> {
    let why = match d {
        Delivery::Partial => return None,
        Delivery::Failed => tr!(l, "管家出错了", "the steward failed"),
        Delivery::Interrupted => {
            tr!(l, "Janus 中途停了，这条不再回答", "Janus stopped meanwhile; it is not answered")
        }
        // The rest failed as a reply would have.
        _ => why_unsent(from.channel()?, d, l)?,
    };
    Some(json!({ "ok": false, "text": tr!(l, "没回答：{why}", "Not answered: {why}") }))
}
