//! Live frames: what an agent is writing, thinking or running right now, before it becomes an
//! event. The run's event stream carries them beside its events (`event: live`) so the app can
//! show text as it streams and a command's output while it runs. They are never stored: the
//! events stay the record, written as before (a message once the agent pauses or calls a tool,
//! a tool call once it is done), and replays, the ledger and the board read only those.

use crate::Sessions;
use crate::*;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::session::Live;
use serde_json::{Value, json};
use std::time::Duration;

/// How often a session's preview is sent while it streams.
pub(crate) const LIVE_EVERY: Duration = Duration::from_millis(100);

/// How much of a running command's output a preview carries, its end: what its record will keep, so the
/// person can open all there is before the command is over.
const OUTPUT_CHARS: usize = crate::calls::FULL;
/// How much of a thought.
const THOUGHT_CHARS: usize = 4000;
/// How much of a reply a preview carries; the reply itself is recorded whole.
const SAID_CHARS: usize = 8000;

impl Sessions {
    /// Send one frame of a session's preview. `seq` is the run's newest event when the frame is
    /// made: the app shows a frame only while no newer record of the same output has reached it.
    pub fn live<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, mut data: Value) {
        if self.k.live.receiver_count() == 0 {
            return;
        }
        data["actor"] = json!(ctx.member);
        data["subtask"] = json!(ctx.subtask);
        data["attempt"] = json!(ctx.attempt);
        data["seq"] = json!(h.hub().log.last_seq());
        let _ = self.k.live.send(Live { run: h.hub().id.clone(), data });
    }

    /// The preview of what changed since the last frame: the text and thought not yet recorded,
    /// and each tool call still running that moved.
    pub(crate) fn live_frame<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        unshown: &str,
        turn: &mut crate::acp::updates::Turn,
    ) {
        turn.live_at = now_ms();
        // Text or thought already on record leaves nothing to preview: the app drops it by the event.
        if std::mem::take(&mut turn.live_said) && !(unshown.trim().is_empty() && turn.thought.is_empty()) {
            self.live(
                h,
                ctx,
                json!({ "kind": "say", "text": said_tail(unshown), "thought": janus_base::text::tail(&turn.thought, THOUGHT_CHARS) }),
            );
        }
        for id in std::mem::take(&mut turn.live_tools) {
            let Some(entry) = turn.tools.get(&id) else { continue };
            let title = entry["title"].as_str().unwrap_or("工具调用");
            let (output, cut) = tool_tail(entry);
            self.live(
                h,
                ctx,
                json!({
                    "kind": "tool",
                    "callId": id,
                    "title": clip(title, 80),
                    "tool": entry["kind"].as_str().unwrap_or("tool"),
                    "input": super::turn::summarize_input(&entry["rawInput"], title),
                    "output": output,
                    "cut": cut,
                    "status": entry["status"].as_str().unwrap_or("pending"),
                }),
            );
        }
    }

    /// The session's turn is over: whatever it previewed is now on record or gone.
    pub(crate) fn live_end<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        self.live(h, ctx, json!({ "kind": "end" }));
    }
}

/// When the next frame is due, if anything waits for one.
pub(crate) fn live_due(turn: &crate::acp::updates::Turn) -> Option<tokio::time::Instant> {
    if !turn.live_said && turn.live_tools.is_empty() {
        return None;
    }
    let wait = (turn.live_at + LIVE_EVERY.as_millis() as i64 - now_ms()).max(0) as u64;
    Some(tokio::time::Instant::now() + Duration::from_millis(wait))
}

/// The text a preview shows of a reply not on record yet: all of it, or, past `SAID_CHARS`, its
/// end from the first line break there, so the preview keeps growing where the agent writes.
fn said_tail(unshown: &str) -> String {
    let tail = janus_base::text::tail(unshown, SAID_CHARS);
    if tail.len() == unshown.len() {
        return tail;
    }
    match tail.split_once('\n') {
        Some((_, rest)) if !rest.trim().is_empty() => rest.to_string(),
        _ => tail,
    }
}

/// A running tool's output so far (`calls::output_text`), its end, and whether there was more before it.
pub fn tool_tail(entry: &Value) -> (String, bool) {
    let text = crate::calls::output_text(entry);
    let text = text.trim_end();
    let tail = janus_base::text::tail(text, OUTPUT_CHARS);
    let cut = tail.len() < text.len();
    (tail, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_preview_keeps_the_end_of_its_output() {
        let entry =
            |out: &str| json!({ "content": [{ "type": "content", "content": { "type": "text", "text": out } }] });
        let out: String = (1..=40).map(|i| format!("line {i}\n")).collect();
        assert_eq!(tool_tail(&entry(&out)), (out.trim_end().to_string(), false));
        let long: String = (1..=9000).map(|i| format!("line {i}\n")).collect();
        let (tail, cut) = tool_tail(&entry(&long));
        assert!(cut && tail.ends_with("line 9000") && tail.chars().count() == OUTPUT_CHARS);
        assert_eq!(tool_tail(&json!({ "rawOutput": { "stdout": "ok\n" } })).0, "ok");
        assert_eq!(tool_tail(&json!({})), (String::new(), false));
    }

    #[test]
    fn a_long_reply_previews_its_end_from_a_line_break() {
        assert_eq!(said_tail("short"), "short");
        let long: String = (1..=2000).map(|i| format!("第 {i} 行\n")).collect();
        let t = said_tail(&long);
        assert!(t.ends_with("第 2000 行\n") && t.starts_with("第 "), "{}", &t[..20]);
        assert!(t.chars().count() <= SAID_CHARS);
    }

    #[test]
    fn a_frame_waits_for_the_interval() {
        let mut turn = crate::acp::updates::Turn::default();
        assert!(live_due(&turn).is_none(), "nothing to preview");
        turn.live_said = true;
        turn.live_at = now_ms();
        let due = live_due(&turn).unwrap();
        assert!(due > tokio::time::Instant::now() + Duration::from_millis(50));
        turn.live_at = 0;
        assert!(live_due(&turn).unwrap() <= tokio::time::Instant::now());
    }
}
