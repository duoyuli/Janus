// What Pi says of a model request that failed, put in words pi-acp passes on. pi-acp ends a turn whose
// request failed as one that said nothing, and words Pi's own retries as the agent's reply, "resuming"
// after the last one failed too. An extension's notice it does pass on, with its level beside the text
// (`_meta.piAcp.notify`): the launcher turns the two into notices, which Janus reads
// (`janus-agents/src/kinds/pi/report.rs`).

/** How a notice of the launcher's begins, before its JSON. */
const MARK = "janus:";

const OURS = /^\{"type":"(?:auto_retry_start|auto_retry_end|agent_end|agent_settled)"/;

const line = (v) => `${JSON.stringify(v)}\n`;

/** Rewrites what Pi writes, a line of JSON at a time: other lines pass as they are. */
export function reporter() {
  let failed = null;
  let sent = 0;
  const notice = (notifyType, said) =>
    line({ type: "extension_ui_request", id: `janus-${++sent}`, method: "notify", notifyType, message: MARK + JSON.stringify(said) });
  const one = (text) => {
    if (!OURS.test(text)) return text;
    const event = JSON.parse(text);
    switch (event.type) {
      case "auto_retry_start":
        return notice("warning", { retrying: { step: `${event.attempt}/${event.maxAttempts}`, reason: event.errorMessage } });
      case "auto_retry_end":
        return "";
      case "agent_end": {
        // Before each retry too: only the last one, once Pi settled, is how the turn ended.
        const last = event.messages?.findLast((m) => m.role === "assistant");
        failed = last?.stopReason === "error" ? last.errorMessage || "error" : null;
        return text;
      }
      default: {
        const why = event.aborted ? null : failed;
        failed = null;
        return why ? notice("error", { failed: why }) + text : text;
      }
    }
  };
  return (chunk) => chunk.split(/(?<=\n)/).map(one).join("");
}
