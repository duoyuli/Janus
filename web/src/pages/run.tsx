// One goal as far as the phone follows it: how it stands, what waits on the person, what the lead
// last said, each subtask, and a word to the lead or a stop. Everything drawn is the service's
// view (`GET /api/runs/{id}/view`, only the lead's session); it is read again when the run changes.
// Acceptance, diffs, conversations and the board stay in the Mac app.

import { useEffect, useState } from "preact/hooks";
import { type Json, act, get, worded } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { loadInbox, touched } from "../lib/live.ts";
import { Act, Empty, Pill, ago } from "../ui.tsx";
import { Card } from "./cards.tsx";

/** A subtask's status in the Mac app's words (`TaskStatus.label`). */
function status(s: string): { text: string; tone: string } {
  const named: Record<string, [string, string]> = {
    pending: [t`等上游`, "gray"],
    ready: [t`待开工`, "gray"],
    assigned: [t`已派活`, "blue"],
    running: [t`干活中`, "blue"],
    waiting_input: [t`等你回答`, "amber"],
    waiting_approval: [t`等你审批`, "amber"],
    blocked: [t`上游出错`, "amber"],
    skipped_by_decision: [t`负责人取消`, "gray"],
    verifying: [t`核对中`, "violet"],
    verification_failed: [t`验收没通过`, "red"],
    succeeded: [t`已完成`, "green"],
    failed: [t`失败`, "red"],
    cancelled: [t`已取消`, "gray"],
  };
  const [text, tone] = named[s] ?? named.pending!;
  return { text, tone };
}

export function Run({ id }: { id: string }) {
  const [view, setView] = useState<Json>(null);
  const [error, setError] = useState("");
  const load = () =>
    get(worded(`/api/runs/${encodeURIComponent(id)}/view?session=agent:lead`)).then(
      (v) => (setView(v), setError("")),
      (e: Error) => setError(e.message),
    );
  useEffect(() => void load(), [id]);
  const change = touched.value;
  useEffect(() => {
    if (change.run === id) void load();
  }, [change]);
  useDrawn("run", () =>
    view && {
      title: view.title,
      capsule: view.capsule?.text ?? "",
      cards: view.cards.map((c: Json) => c.key),
      tasks: view.tasks.map((x: Json) => x.id),
      reply: view.leadReply?.text ?? null,
    },
  );
  if (error) return <Empty>{error}</Empty>;
  if (!view) return null;
  const names = new Map<string, string>(view.members.map((m: Json) => [m.id, m.name]));
  const lead = view.members.find((m: Json) => m.lead);
  const done = () => void Promise.all([load(), loadInbox()]);
  return (
    <div class="stack">
      <header class="card">
        <div class="row">
          <h1 class="grow">{view.title}</h1>
          <Pill label={view.capsule} />
        </div>
        {view.page.progress && <p class="meta">{view.page.progress}</p>}
      </header>
      {view.cards.length > 0 && (
        <section class="stack">
          <h2>{t`等你处理`}</h2>
          {view.cards.map((c: Json) => (
            <Card key={c.key} run={id} card={c} request={view.inbox.find((r: Json) => r.seq === c.seq) ?? {}} live={view.live} done={done} />
          ))}
        </section>
      )}
      <section class="card">
        <h2>{t`负责人`}</h2>
        {lead && <p class="meta">{lead.line}</p>}
        {view.leadReply && (
          <>
            <p class="reply">{view.leadReply.text}</p>
            <p class="meta">{ago(view.leadReply.ts)}</p>
          </>
        )}
        <Composer run={id} mode={view.sessions["agent:lead"]?.mode} done={done} />
      </section>
      {view.tasks.length > 0 && (
        <section class="card">
          <h2>{t`子任务`}</h2>
          <ul class="tasks">
            {view.tasks.map((x: Json) => (
              <li key={x.id} class="row">
                <span class="grow">
                  {x.id} {x.title}
                  <span class="meta"> · {names.get(x.agent) ?? x.agent}</span>
                </span>
                <Pill label={status(x.status)} />
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

/** A word to the lead, and a stop when it is working: what the lead's input box offers now. */
function Composer({ run, mode, done }: { run: string; mode: Json; done: () => void }) {
  const [text, setText] = useState("");
  if (!mode) return null;
  const interrupt = mode.buttons?.find((b: Json) => b.act === "interrupt");
  return (
    <div class="stack">
      <textarea rows={2} value={text} disabled={!mode.enabled} placeholder={mode.placeholder} onInput={(e) => setText(e.currentTarget.value)} />
      <div class="buttons">
        {interrupt && (
          <Act kind="danger" work={() => act(run, { type: "interrupt", agent: "lead" }).then(done)}>
            {interrupt.label}
          </Act>
        )}
        <Act kind="primary" disabled={!mode.enabled || !text.trim()} work={() => act(run, { type: "message", agent: "lead", text: text.trim() }).then(() => (setText(""), done()))}>
          {t`发给负责人`}
        </Act>
      </div>
    </div>
  );
}
