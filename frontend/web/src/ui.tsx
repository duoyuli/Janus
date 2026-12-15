// The few pieces every page uses.

import type { ComponentChildren } from "preact";
import { useState } from "preact/hooks";
import { t } from "./lib/i18n.ts";
import { zone } from "./lib/live.ts";
import type { Remote } from "./lib/remote.ts";
import { ago as agoAt } from "./lib/time.ts";

/** A status capsule as the service words it: `{text, tone}`. */
export function Pill({ label }: { label?: { text: string; tone: string } | null }) {
  if (!label?.text) return null;
  return <span class={`pill tone-${label.tone || "gray"}`}>{label.text}</span>;
}

/** How long ago `ts` (ms) was, as the Mac app writes it, in Janus's time zone (`lib/time.ts`). */
export function ago(ts: number, now = Date.now()): string {
  return agoAt(ts, now, zone.value, t);
}

/** A button that runs `work` once at a time and shows what went wrong under it. */
export function Act({ work, kind = "plain", disabled, children, title }: { work: () => Promise<unknown>; kind?: "primary" | "plain" | "danger"; disabled?: boolean; children: ComponentChildren; title?: string }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const run = async () => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <button type="button" class={`btn ${kind}`} disabled={disabled || busy} title={title} onClick={() => void run()}>
        {children}
      </button>
      {error && <span class="error">{error}</span>}
    </>
  );
}

export function Empty({ children }: { children: ComponentChildren }) {
  return <p class="empty">{children}</p>;
}

/** What a page shows of `remote` before it has read anything: a word while the read is on its way;
 * once it failed, what went wrong and a retry. */
export function NotYet({ remote }: { remote: Remote<unknown> }) {
  const now = remote.current.value;
  if (now.state !== "failed") return <Empty>{t`正在读取…`}</Empty>;
  return (
    <div class="empty stack">
      <p class="error">{now.error}</p>
      <div class="buttons">
        <Act kind="primary" work={() => remote.load()}>
          {t`重试`}
        </Act>
      </div>
    </div>
  );
}

/** What went wrong reading `remote` again, above what was read before, with a retry. */
export function Stale({ remote }: { remote: Remote<unknown> }) {
  const now = remote.current.value;
  if (now.state !== "ready" || !now.error) return null;
  return (
    <div class="notice row">
      <span class="grow">{now.error}</span>
      <Act work={() => remote.load()}>{t`重试`}</Act>
    </div>
  );
}
