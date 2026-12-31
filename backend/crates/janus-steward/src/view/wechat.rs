//! What went to WeChat, in words: a brief's or an answer's delivery, why one was not sent, and
//! why a message from WeChat went unanswered.

use super::*;

/// How an answer went back to WeChat, as it is written under the answer: that it did, or why
/// not; none while it is on its way.
pub(super) fn delivery(d: WechatDelivery, l: Lang) -> Option<Value> {
    match (d, why_unsent(d, l)) {
        (WechatDelivery::Pending | WechatDelivery::Sending, _) => None,
        (WechatDelivery::Merged, _) => Some(json!({ "ok": true, "text": merged(l) })),
        (_, None) => Some(json!({ "ok": true, "text": tr!(l, "已发回微信", "Sent to WeChat") })),
        (_, Some(why)) => {
            Some(json!({ "ok": false, "text": tr!(l, "没发回微信：{why}", "Not sent to WeChat: {why}") }))
        }
    }
}

/// How a brief or a draft went to WeChat, as its line on the page goes on: sent, waiting, or why not.
pub(crate) fn brief_delivery(d: WechatDelivery, l: Lang) -> String {
    let words = note_delivery(d, l)["text"].as_str().unwrap_or_default().to_string();
    let mut rest = words.chars();
    rest.next().map(|first| first.to_lowercase().chain(rest).collect()).unwrap_or_default()
}

/// How a note Janus wrote in the conversation went to WeChat, as its card says it.
pub(crate) fn note_delivery(d: WechatDelivery, l: Lang) -> Value {
    match (d, why_unsent(d, l)) {
        (WechatDelivery::Pending | WechatDelivery::Sending, _) => json!({ "ok": false, "text": tr!(
            l,
            "还没发到微信：微信只在你说话后的 24 小时内能发，你下次在微信里说话时先发它",
            "Not in WeChat yet: WeChat takes it only within 24 hours of your last message; it goes first when you next write there"
        ) }),
        (WechatDelivery::Merged, _) => json!({ "ok": true, "text": merged(l) }),
        (_, None) => json!({ "ok": true, "text": tr!(l, "已发到微信", "Sent to WeChat") }),
        (_, Some(why)) => json!({ "ok": false, "text": tr!(l, "没发到微信：{why}", "Not sent to WeChat: {why}") }),
    }
}

/// A run's note that went to WeChat with the others that waited, in one message.
fn merged(l: Lang) -> String {
    tr!(l, "已和期间的其他消息合成一条发到微信", "Sent to WeChat in one message with the others that waited")
}

/// Why something did not go to WeChat; none when it went, or is still on its way.
pub(super) fn why_unsent(d: WechatDelivery, l: Lang) -> Option<String> {
    Some(match d {
        WechatDelivery::Pending | WechatDelivery::Sending | WechatDelivery::Sent | WechatDelivery::Merged => {
            return None;
        }
        WechatDelivery::Settled => tr!(l, "已经处理过了", "it was dealt with already"),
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
pub(super) fn unanswered_because(d: WechatDelivery, l: Lang) -> Option<Value> {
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
