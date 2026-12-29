//! What Janus's launcher says of a model request of Pi's that failed: `pi-acp` ends such a turn as one that said
//! nothing, so the launcher tells it in a notice, which `pi-acp` passes on (`janus-pi-report.mjs` in `janus-assets`).

use super::super::Retrying;
use serde_json::Value;

/// How the launcher's notices begin, before their JSON.
const MARK: &str = "janus:";

/// The launcher's notice in `update`. A notice is marked beside its text, so a reply that reads like one is none.
fn notice(update: &Value) -> Option<Value> {
    let ours = update["sessionUpdate"] == "agent_message_chunk" && update["_meta"]["piAcp"]["notify"].is_object();
    let text = update["content"]["text"].as_str().filter(|_| ours)?;
    serde_json::from_str(text.strip_prefix(MARK)?).ok()
}

/// Pi waits to ask its model again.
pub(super) fn retrying(update: &Value) -> Option<Retrying> {
    let said = &notice(update)?["retrying"];
    let step = said["step"].as_str()?.to_string();
    Some(Retrying { reason: said["reason"].as_str().unwrap_or(&step).to_string(), step })
}

/// The turn is over with no answer from the model, for this reason.
pub(super) fn turn_failed(update: &Value) -> Option<String> {
    notice(update)?["failed"].as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn update(text: &str, meta: Value) -> Value {
        json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text }, "_meta": meta })
    }

    #[test]
    fn only_the_launchers_notices_are_read() {
        let marked = json!({ "piAcp": { "notify": { "level": "error" } } });
        let failed = r#"janus:{"failed":"401: no"}"#;
        let again = r#"janus:{"retrying":{"step":"1/3","reason":"503: busy"}}"#;
        assert_eq!(turn_failed(&update(failed, marked.clone())).as_deref(), Some("401: no"));
        assert_eq!(retrying(&update(failed, marked.clone())), None);
        let read = retrying(&update(again, marked.clone())).unwrap();
        assert_eq!((read.step.as_str(), read.reason.as_str()), ("1/3", "503: busy"));
        assert_eq!(turn_failed(&update(again, marked.clone())), None);
        // The agent's own words, and a notice of an extension's.
        assert_eq!(turn_failed(&update(failed, Value::Null)), None);
        assert_eq!(turn_failed(&update("401: no", marked)), None);
    }
}
