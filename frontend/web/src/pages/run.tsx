// One goal (or a chat or Loop, a Solo) as far as the phone follows it: how it stands, what waits on
// the person, what the lead last said, each subtask, and a word to the lead or a stop. Everything
// drawn is the service's view (`GET /api/runs/{id}/view` or `/api/solos/{id}/view`, only the lead's
// session); it is read again when the run changes.
// Acceptance, the run's diffs, conversations and the board stay in the Mac app; an approval shows
// only the change it asks about.

import { useEffect, useState } from "preact/hooks";
import { type Json, type Owner, act, get, record } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { loadInbox, touched } from "../lib/live.ts";
import { Act, Empty, Pill, ago } from "../ui.tsx";
import { Card } from "./cards.tsx";

export function Run({ id, owner }: { id: string; owner: Owner }) {
  const at = record(owner, id);
  const [view, setView] = useState<Json>(null);
  const [error, setError] = useState("");
  // What the service said of an answer that came second (answered on the Mac meanwhile).
  const [notice, setNotice] = useState("");
  const load = () =>
    get(`${at}/view?session=member:lead`).then(
      (v) => (setView(v), setError("")),
      (e: Error) => setError(e.message),
    );
  useEffect(() => void load(), [at]);
  const change = touched.value;
  useEffect(() => {
    if (change.run === id) void load();
  }, [change]);
  useDrawn("run", () =>
    view && {
      title: view.title,
      capsule: view.capsule?.text ?? "",
      cards: view.cards.map((c: Json) => c.key),
      diffs: Object.fromEntries(view.cards.map((c: Json) => [c.key, (view.diffs?.[c.seq] ?? []).length])),
      notice,
      subtasks: view.subtasks.map((x: Json) => x.id),
      reply: view.leadReply?.text ?? null,
    },
  );
  if (error) return <Empty>{error}</Empty>;
  if (!view) return null;
  const names = new Map<string, string>(view.members.map((m: Json) => [m.id, m.name]));
  const lead = view.members.find((m: Json) => m.lead);
  const done = (note?: string) => {
    setNotice(note ?? "");
    void Promise.all([load(), loadInbox()]);
  };
  return (
    <div class="stack">
      <header class="card">
        <div class="row">
          <h1 class="grow">{view.title}</h1>
          <Pill label={view.capsule} />
        </div>
        {view.page.progress && <p class="meta">{view.page.progress}</p>}
      </header>
      {notice && <p class="notice">{notice}</p>}
      {view.cards.length > 0 && (
        <section class="stack">
          <h2>{t`待处理`}</h2>
          {view.cards.map((c: Json) => (
            <Card key={c.key} at={at} card={c} live={view.live} diffs={view.diffs?.[c.seq]} done={done} />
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
        <Composer at={at} mode={view.sessions["member:lead"]?.mode} done={() => done()} />
      </section>
      {view.subtasks.length > 0 && (
        <section class="card">
          <h2>{t`子任务`}</h2>
          <ul class="subtasks">
            {view.subtasks.map((x: Json) => (
              <li key={x.id} class="row">
                <span class="grow">
                  {x.id} {x.title}
                  <span class="meta"> · {names.get(x.member) ?? x.member}</span>
                </span>
                <Pill label={x.pill} />
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

/** A word to the lead, and a stop when it is working: what the lead's input box offers now. */
function Composer({ at, mode, done }: { at: string; mode: Json; done: () => void }) {
  const [text, setText] = useState("");
  if (!mode) return null;
  const interrupt = mode.buttons?.find((b: Json) => b.act === "interrupt");
  return (
    <div class="stack">
      <textarea rows={2} value={text} disabled={!mode.enabled} placeholder={mode.placeholder} onInput={(e) => setText(e.currentTarget.value)} />
      <div class="buttons">
        {interrupt && (
          <Act kind="danger" work={() => act(at, { type: "interrupt", member: "lead" }).then(done)}>
            {interrupt.label}
          </Act>
        )}
        <Act kind="primary" disabled={!mode.enabled || !text.trim()} work={() => act(at, { type: "message", member: "lead", text: text.trim() }).then(() => (setText(""), done()))}>
          {t`发给负责人`}
        </Act>
      </div>
    </div>
  );
}
