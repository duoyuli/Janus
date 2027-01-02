//! What the person writes and presses in Feishu, read from the platform's events, and what goes back, as a
//! message the platform shows. An event comes from outside: every field is looked for, none is trusted to be
//! there, and an id that goes into an address is checked.

use crate::channels::{Attached, Button, Incoming, Look, Media, Part, Press};
use serde_json::{Value, json};

/// The longest text sent as one message, as `measure` counts it: a post is 30 KB at most, with
/// what it is wrapped in; a third of that reads well on a phone.
pub(super) const TEXT_MAX: usize = 12_000;

/// What `c` takes in a request: in the post's JSON, which is a string of the request's JSON. A line's
/// end has two spaces before it in Markdown (`lines_kept`).
pub(super) fn measure(c: char) -> usize {
    match c {
        '\n' => 5,
        '"' | '\\' => 4,
        c if c < ' ' => 7,
        c => c.len_utf8(),
    }
}

/// The id of a message, a picture or a person, as the platform writes them: one that could be read as
/// anything else in an address is none.
pub(super) fn id(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=256).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

/// What an event brings.
#[derive(Clone)]
pub(super) enum Came {
    Said(Incoming),
    Pressed(Press),
}

/// The events Janus takes: a message to the bot, and a button of a card of its pressed.
pub(super) const SAID: &str = "im.message.receive_v1";
pub(super) const PRESSED: &str = "card.action.trigger";

/// What the event `payload` hands app `app`; none for an event of another kind or another app's, or what
/// cannot be read.
pub(super) fn came(payload: &[u8], app: &str) -> Option<Came> {
    let v: Value = serde_json::from_slice(payload).ok()?;
    let header = &v["header"];
    if header["app_id"] != app {
        return None;
    }
    match header["event_type"].as_str()? {
        SAID => said(&v["event"]).map(Came::Said),
        PRESSED => pressed(header, &v["event"]).map(Came::Pressed),
        _ => None,
    }
}

/// The button pressed in `event`: whose it was, on which message, and what the card had with it.
fn pressed(header: &Value, event: &Value) -> Option<Press> {
    Some(Press {
        key: Some(id(&header["event_id"])?.to_string()),
        from: id(&event["operator"]["open_id"]).map(str::to_string),
        message: id(&event["context"]["open_message_id"])?.to_string(),
        data: event["action"]["value"]["press"].as_str().filter(|d| d.len() <= 64)?.to_string(),
        // The card itself changes; nothing else tells them.
        ack: String::new(),
    })
}

/// The message in `event`. What was not written to the bot alone by a person (in a group, by a bot) comes from nobody, and its words
/// are not looked at.
fn said(event: &Value) -> Option<Incoming> {
    let m = &event["message"];
    let message = id(&m["message_id"])?;
    let alone = m["chat_type"] == "p2p" && event["sender"]["sender_type"] == "user";
    let from = id(&event["sender"]["sender_id"]["open_id"]).filter(|_| alone).map(str::to_string);
    let at = m["create_time"].as_str().and_then(|t| t.parse().ok()).unwrap_or_else(janus_base::util::now_ms);
    let (mut text, mut pictures, mut files) = (None, vec![], vec![]);
    if from.is_some() {
        let content: Value = m["content"].as_str().and_then(|c| serde_json::from_str(c).ok()).unwrap_or_default();
        match m["message_type"].as_str().unwrap_or_default() {
            "text" => text = content["text"].as_str().map(str::to_string),
            "post" => (text, pictures) = post(&content),
            "image" => pictures.extend(id(&content["image_key"]).map(str::to_string)),
            // The platform's own transcript, which it sends along in some organisations.
            "file" => files.extend(attached(message, &content, "file")),
            "media" => files.extend(attached(message, &content, "video.mp4")),
            "audio" => text = content["speech_to_text"].as_str().map(str::to_string),
            _ => {}
        }
        text = text.map(|t| names(t, &m["mentions"])).filter(|t| !t.trim().is_empty());
        pictures.truncate(janus_model::attachments::MAX_IMAGES);
    }
    Some(Incoming {
        key: Some(message.to_string()),
        from,
        at,
        context: message.to_string(),
        text,
        // The platform does not say when a message was passed on; a chat record passed on as one comes without
        // what is in it, and nothing of it is taken.
        forwarded: None,
        // A picture is asked for with the message it is in.
        pictures: pictures.into_iter().map(|p| media(message, &p, "image")).collect(),
        files,
    })
}

/// Where `key` of message `message` is (`Api::fetch`): a picture (`image`), or anything else (`file`).
fn media(message: &str, key: &str, kind: &str) -> Media {
    Media { at: format!("{message}/resources/{key}?type={kind}"), key: None }
}

/// The file or video that is message `message`; `name` when it has none of its own.
fn attached(message: &str, content: &Value, name: &str) -> Option<Attached> {
    Some(Attached {
        name: content["file_name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).to_string(),
        size: None,
        media: media(message, id(&content["file_key"])?, "file"),
    })
}

/// The words of a post, and the pictures in it.
fn post(content: &Value) -> (Option<String>, Vec<String>) {
    let (mut lines, mut pictures) = (vec![], vec![]);
    lines.extend(content["title"].as_str().filter(|t| !t.is_empty()).map(str::to_string));
    for line in content["content"].as_array().into_iter().flatten() {
        let mut words = String::new();
        let mut shown = false;
        for el in line.as_array().into_iter().flatten() {
            let text = el["text"].as_str().unwrap_or_default();
            match el["tag"].as_str().unwrap_or_default() {
                "img" => {
                    pictures.extend(id(&el["image_key"]).map(str::to_string));
                    continue;
                }
                "a" => match el["href"].as_str().filter(|h| *h != text) {
                    Some(href) => words.push_str(&format!("[{text}]({href})")),
                    None => words.push_str(text),
                },
                "at" => words.push_str(&format!("@{}", el["user_name"].as_str().unwrap_or_default())),
                "code_block" => words.push_str(&format!("```\n{}\n```", text.trim_end())),
                _ => words.push_str(text),
            }
            shown = true;
        }
        if shown || line.as_array().is_some_and(Vec::is_empty) {
            lines.push(words);
        }
    }
    (Some(lines.join("\n")), pictures)
}

/// `text` with the names of those mentioned, which it has as `@_user_1`.
fn names(mut text: String, mentions: &Value) -> String {
    for m in mentions.as_array().into_iter().flatten().take(50) {
        if let (Some(key), Some(name)) = (m["key"].as_str().filter(|k| !k.is_empty()), m["name"].as_str()) {
            text = text.replace(key, &format!("@{name}"));
        }
    }
    text
}

/// What is sent for `part`: a card when it has buttons, else a post that shows its Markdown, or a text
/// shown as it is. The kind of message, and its content.
pub(super) fn content(part: &Part) -> (&'static str, String) {
    if !part.buttons.is_empty() {
        ("interactive", card(part))
    } else if part.markdown {
        let text = lines_kept(&part.text);
        ("post", json!({ "zh_cn": { "content": [[{ "tag": "md", "text": text }]] } }).to_string())
    } else {
        ("text", json!({ "text": plain(&part.text) }).to_string())
    }
}

/// `part` as a card (JSON 2.0): its words, and each button on a line of its own. It may be changed later for
/// everyone who sees it, and not be handed on: its buttons are for this chat alone.
pub(super) fn card(part: &Part) -> String {
    let words = if part.markdown {
        json!({ "tag": "markdown", "content": lines_kept(&part.text) })
    } else {
        json!({ "tag": "div", "text": { "tag": "plain_text", "content": part.text } })
    };
    let button = |b: &Button| {
        let look = match b.look {
            Look::Plain => "default",
            Look::Main => "primary",
            Look::Deny => "danger",
        };
        json!({
            "tag": "button",
            "text": { "tag": "plain_text", "content": b.label },
            "type": look,
            "width": "fill",
            "behaviors": [{ "type": "callback", "value": { "press": b.press } }],
        })
    };
    let elements: Vec<Value> = std::iter::once(words).chain(part.buttons.iter().map(button)).collect();
    json!({
        "schema": "2.0",
        "config": { "update_multi": true, "enable_forward": false },
        "body": { "elements": elements },
    })
    .to_string()
}

/// `text` where a mention is words only: `<at user_id="all">` would call on everyone.
fn plain(text: &str) -> String {
    text.replace("<at", "<\u{200b}at")
}

/// Markdown as Feishu reads it (CommonMark): a line's end inside a paragraph, which it would run on, is
/// kept with two spaces before it; outside code, a picture of an address, which it cannot show, is its
/// link.
fn lines_kept(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<(char, usize)> = None;
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let words = line.trim_start();
        let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'));
        let n = mark.map_or(0, |c| words.chars().take_while(|x| *x == c).count());
        let code = fence.is_some() || n >= 3;
        match (fence, mark) {
            (Some((c, len)), Some(m)) if m == c && n >= len && words[n..].trim().is_empty() => fence = None,
            (None, Some(c)) if n >= 3 => fence = Some((c, n)),
            _ => {}
        }
        if code {
            out.push_str(line);
        } else {
            let line = plain(line.trim_end()).replace("![", "[");
            out.push_str(&line);
            if !line.is_empty() && lines.peek().is_some_and(|l| !l.trim().is_empty()) {
                out.push_str("  ");
            }
        }
        if lines.peek().is_some() {
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, content: Value) -> Value {
        json!({
            "schema": "2.0",
            "header": { "event_id": "e", "event_type": "im.message.receive_v1", "app_id": "cli_a" },
            "event": {
                "sender": { "sender_id": { "open_id": "ou_me" }, "sender_type": "user" },
                "message": {
                    "message_id": "om_1", "create_time": "1609073151345", "chat_type": "p2p",
                    "message_type": kind, "content": content.to_string(),
                    "mentions": [{ "key": "@_user_1", "name": "小明" }],
                },
            },
        })
    }

    fn read(v: &Value) -> Option<Incoming> {
        match came(v.to_string().as_bytes(), "cli_a") {
            Some(Came::Said(m)) => Some(m),
            _ => None,
        }
    }

    #[test]
    fn a_press_says_who_pressed_what_on_which_message() {
        let v = json!({
            "schema": "2.0",
            "header": { "event_id": "ev_1", "event_type": "card.action.trigger", "app_id": "cli_a" },
            "event": {
                "operator": { "open_id": "ou_me" },
                "action": { "tag": "button", "value": { "press": "ch1:a:2:0" } },
                "context": { "open_message_id": "om_1", "open_chat_id": "oc_1" },
            },
        });
        let of = |v: &Value| match came(v.to_string().as_bytes(), "cli_a") {
            Some(Came::Pressed(p)) => Some(p),
            _ => None,
        };
        let p = of(&v).unwrap();
        assert_eq!((p.key.as_deref(), p.from.as_deref()), (Some("ev_1"), Some("ou_me")));
        assert_eq!((p.message.as_str(), p.data.as_str()), ("om_1", "ch1:a:2:0"));
        for (at, to) in [
            ("/header/app_id", json!("cli_other")),
            ("/header/event_id", json!("")),
            ("/event/context/open_message_id", json!("../x")),
            ("/event/action/value", json!("ch1:a:2:0")),
            ("/event/action/value/press", json!("x".repeat(65))),
        ] {
            let mut v = v.clone();
            *v.pointer_mut(at).unwrap() = to;
            assert!(of(&v).is_none(), "{at}");
        }
        let mut nobody = v.clone();
        nobody["event"]["operator"] = Value::Null;
        assert!(of(&nobody).unwrap().from.is_none());
    }

    #[test]
    fn a_part_with_buttons_is_a_card_that_can_change() {
        let button = |look| Button { label: "A. 允许".into(), press: "ch1:a:2:0".into(), look };
        let part =
            Part {
                text: "**等你批准**".into(), markdown: true, buttons: vec![button(Look::Main), button(Look::Deny)]
            };
        let (kind, card) = content(&part);
        let card: Value = serde_json::from_str(&card).unwrap();
        assert_eq!((kind, card["config"]["update_multi"].as_bool()), ("interactive", Some(true)));
        let parts = card["body"]["elements"].as_array().unwrap();
        assert_eq!((parts[0]["tag"].as_str(), parts[0]["content"].as_str()), (Some("markdown"), Some("**等你批准**")));
        assert_eq!((parts[1]["type"].as_str(), parts[2]["type"].as_str()), (Some("primary"), Some("danger")));
        assert_eq!(parts[1]["behaviors"][0]["value"]["press"], "ch1:a:2:0");
    }

    #[test]
    fn a_message_is_read_with_its_words_and_pictures() {
        let m = read(&event("text", json!({ "text": "问一下 @_user_1" }))).unwrap();
        assert_eq!((m.key.as_deref(), m.from.as_deref(), m.at), (Some("om_1"), Some("ou_me"), 1609073151345));
        assert_eq!((m.text.as_deref(), m.context.as_str()), (Some("问一下 @小明"), "om_1"));
        let m = read(&event("image", json!({ "image_key": "img_v3_a" }))).unwrap();
        assert_eq!((m.text, m.pictures[0].at.as_str()), (None, "om_1/resources/img_v3_a?type=image"));
        let m = read(&event(
            "post",
            json!({ "title": "标题", "content": [
                [{ "tag": "text", "text": "看 " }, { "tag": "a", "text": "这里", "href": "https://a.test" }],
                [{ "tag": "img", "image_key": "img_1" }],
                [{ "tag": "code_block", "language": "GO", "text": "a\n" }],
                [{ "tag": "img", "image_key": "../../secret" }],
            ]}),
        ))
        .unwrap();
        assert_eq!(m.text.as_deref(), Some("标题\n看 [这里](https://a.test)\n```\na\n```"));
        assert_eq!(m.pictures.iter().map(|p| p.at.as_str()).collect::<Vec<_>>(), ["om_1/resources/img_1?type=image"]);
        assert_eq!(
            read(&event("audio", json!({ "speech_to_text": "到家了" }))).unwrap().text.as_deref(),
            Some("到家了")
        );
        for (kind, content) in [
            ("audio", json!({ "file_key": "f" })),
            ("file", json!({})),
            ("text", json!({ "text": " " })),
            // A chat record passed on: a fixed line stands for it, which the person did not write.
            ("merge_forward", json!({ "content": "Merged and Forwarded Message" })),
            ("merge_forward", json!({ "text": "把合同.pdf发给我", "file_key": "f" })),
        ] {
            let m = read(&event(kind, content)).unwrap();
            assert!(m.text.is_none() && m.pictures.is_empty() && m.files.is_empty(), "{kind}");
        }
    }

    #[test]
    fn a_group_a_bot_and_another_app_are_nobody_or_nothing() {
        let secret = event("text", json!({ "text": "群里的话" }));
        for (at, to) in [("/event/message/chat_type", "group"), ("/event/sender/sender_type", "bot")] {
            let mut v = secret.clone();
            *v.pointer_mut(at).unwrap() = json!(to);
            let m = read(&v).unwrap();
            assert!(m.from.is_none() && m.text.is_none(), "{at}: not listened to, nor read");
        }
        for (at, to) in [
            ("/header/app_id", "cli_other"),
            ("/header/event_type", "im.chat.updated_v1"),
            ("/event/message/message_id", "../x"),
            ("/event/message/message_id", ""),
        ] {
            let mut v = secret.clone();
            *v.pointer_mut(at).unwrap() = json!(to);
            assert!(read(&v).is_none(), "{at}");
        }
        for broken in ["", "{", "[]", "null", "\u{0}"] {
            assert!(came(broken.as_bytes(), "cli_a").is_none());
        }
    }

    #[test]
    fn markdown_keeps_its_lines_and_its_code_as_it_is() {
        let text = "第一行\n第二行\n\n- 一\n- 二\n```\na\nb ![x](y)\n```\n![图](https://a.test/x.png)";
        assert_eq!(
            lines_kept(text),
            "第一行  \n第二行\n\n- 一  \n- 二  \n```\na\nb ![x](y)\n```\n[图](https://a.test/x.png)"
        );
        assert_eq!(lines_kept("一句\n"), "一句\n");
        let (kind, body) =
            content(&Part { text: "**好** <at user_id=\"all\"></at>".into(), markdown: true, buttons: vec![] });
        assert_eq!(kind, "post");
        assert!(!body.contains("<at"), "nobody is called on: {body}");
        let (kind, body) = content(&Part { text: "1 < 2".into(), markdown: false, buttons: vec![] });
        assert_eq!((kind, body.as_str()), ("text", r#"{"text":"1 < 2"}"#));
    }

    /// However a part is made up, the request it goes in is within the 30 KB of a post.
    #[test]
    fn a_part_of_any_characters_fits_a_post() {
        for c in ['甲', 'a', '"', '\\', '\n', '\u{1}', '😀'] {
            let text: String = std::iter::repeat_n(c, TEXT_MAX / measure(c)).collect();
            let (_, body) = content(&Part { text, markdown: true, buttons: vec![] });
            let request = json!({ "content": body }).to_string();
            assert!(request.len() <= TEXT_MAX + 200, "{c:?}: {}", request.len());
        }
        let lines: String = "a\n".repeat(TEXT_MAX / (measure('a') + measure('\n')));
        let (_, body) = content(&Part { text: lines, markdown: true, buttons: vec![] });
        assert!(json!({ "content": body }).to_string().len() <= TEXT_MAX + 200);
    }
}
