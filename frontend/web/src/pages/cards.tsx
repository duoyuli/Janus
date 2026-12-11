// A request waiting on the person, answered on the run page: the same cards (`view.cards`) the
// Mac app's run page shows under 待处理. What a card says, an approval's buttons and diff, and how
// an answer is sent (`card.reply`) come from the service; the page only collects the values and
// sends them (`POST {at}/actions`, `at` being the run's or Solo's path), while the card says it can be
// answered now (`card.answerable`). An answer to a request settled elsewhere meanwhile
// comes back with the service's words for it (`note`), handed to `done`.

import { useState } from "preact/hooks";
import { type Json, act } from "../lib/api.ts";
import { t } from "../lib/i18n.ts";
import { fill } from "../lib/reply.ts";
import { Act, Pill } from "../ui.tsx";

/** `diffs`: the edits an approval asks about (`view.diffs` at the card's seq). `done` takes what
 * the service said of an answer that came second. */
type Props = { at: string; card: Json; diffs?: Json[]; done: (note?: string) => void };

/** Send an answer; the service's word on one that came second goes to `done`. */
const send = (p: Props, body: Json) => act(p.at, body).then((r) => p.done(r?.note));

export function Card(p: Props) {
  const { card } = p;
  return (
    <section class="card request" data-key={card.key}>
      <div class="row">
        <Pill label={card.pill} />
        <strong class="grow">{card.title}</strong>
      </div>
      {card.text && <p class="text">{card.text}</p>}
      {card.warning && <p class="warning">{card.warning}</p>}
      {card.reason && <p class="meta">{card.reason}</p>}
      {card.command && <pre class="code">{card.command}</pre>}
      {(p.diffs ?? []).map((d: Json, i: number) => (
        <Diff key={i} diff={d} />
      ))}
      {(card.facts ?? []).map(([k, v]: [string, string]) => (
        <p class="meta" key={k}>
          {t`${k}：${v}`}
        </p>
      ))}
      <Answer {...p} />
      {card.footnote && <p class="meta">{card.footnote}</p>}
    </section>
  );
}

function Answer(p: Props) {
  const { card } = p;
  switch (card.kind) {
    case "approval":
      return (
        <div class="buttons">
          {(card.actions ?? []).map((a: Json) => (
            <Act key={a.label} kind={a.prominent ? "primary" : "plain"} title={a.help} disabled={!p.card.answerable || a.disabled} work={() => send(p, a.body)}>
              {a.label}
            </Act>
          ))}
        </div>
      );
    case "question":
    case "decision":
      return <Question {...p} />;
    case "link":
    case "form":
      return <Form {...p} />;
    default:
      return <Reply {...p} />;
  }
}

/** An edit an approval asks about, as the service lays it out: its path, then the lines removed
 * and added with a little context. */
function Diff({ diff }: { diff: Json }) {
  return (
    <div class="diff">
      <div class="path">{diff.path}</div>
      {(diff.lines ?? []).map((l: Json, i: number) => (
        <div key={i} class={l.mark === "+" ? "add" : l.mark === "-" ? "del" : ""}>
          {l.mark}
          {l.text}
        </div>
      ))}
    </div>
  );
}

/** Pick an option and add a note, or write the answer where the reply takes the text alone. */
function Question(p: Props) {
  const { card } = p;
  const [picked, setPicked] = useState("");
  const [note, setNote] = useState("");
  const options: string[] = card.options ?? [];
  const answer = fill(card.reply, { pick: picked, text: note });
  return (
    <>
      <div class="choices">
        {options.map((o) => (
          <button type="button" key={o} class={`choice${picked === o ? " on" : ""}`} aria-pressed={picked === o} onClick={() => setPicked(picked === o ? "" : o)}>
            {o}
            {o === card.recommend && <span class="meta"> · {t`负责人建议`}</span>}
          </button>
        ))}
      </div>
      <textarea rows={2} value={note} placeholder={options.length ? t`补充说明（可选）；不选选项时，写的就是回答` : t`你的回答`} onInput={(e) => setNote(e.currentTarget.value)} />
      <div class="buttons">
        <Act kind="primary" disabled={!card.answerable || !answer.ok} work={() => send(p, answer.body)}>
          {t`提交回答`}
        </Act>
      </div>
    </>
  );
}

/** A form's fields as the service read them from its schema, or a link to open and confirm. */
function Form(p: Props) {
  const { card } = p;
  const [values, setValues] = useState<Record<string, Json>>({});
  const set = (k: string, v: Json) => setValues({ ...values, [k]: v });
  const filled = fill(card.reply, { form: values });
  // Skipping or cancelling sends the reply's body as it is, with that action and nothing filled in.
  const reply = (action: string) => send(p, action === "accept" ? filled.body : { ...card.reply.body, action });
  if (card.kind === "link") {
    return (
      <>
        {card.url && (
          <a class="code" href={card.url} target="_blank" rel="noreferrer noopener">
            {card.url}
          </a>
        )}
        <div class="buttons">
          <Act disabled={!card.answerable} work={() => reply("decline")}>
            {t`拒绝`}
          </Act>
          <Act kind="primary" disabled={!card.answerable} work={() => reply("accept")}>
            {t`我已完成`}
          </Act>
        </div>
      </>
    );
  }
  const same = (a: Json, b: Json) => JSON.stringify(a) === JSON.stringify(b);
  return (
    <>
      {(card.fields ?? []).map((f: Json) => {
        const cur = values[f.key];
        return (
          <label class="field" key={f.key}>
            <span>
              {f.title}
              {f.required && " *"}
            </span>
            {f.description && <span class="meta">{f.description}</span>}
            {f.kind === "choice" || f.kind === "multi" ? (
              <span class="choices">
                {f.choices.map((o: Json) => {
                  const list: Json[] = Array.isArray(cur) ? cur : [];
                  const on = f.kind === "multi" ? list.some((x) => same(x, o.value)) : same(cur, o.value);
                  const next = f.kind === "multi" ? (on ? list.filter((x) => !same(x, o.value)) : [...list, o.value]) : on ? null : o.value;
                  return (
                    <button type="button" key={o.label} class={`choice${on ? " on" : ""}`} aria-pressed={on} onClick={() => set(f.key, next)}>
                      {o.label}
                    </button>
                  );
                })}
              </span>
            ) : f.kind === "bool" ? (
              <input type="checkbox" checked={!!cur} onChange={(e) => set(f.key, e.currentTarget.checked)} />
            ) : f.kind === "number" ? (
              <input inputMode="decimal" value={cur ?? ""} onInput={(e) => set(f.key, e.currentTarget.value === "" || isNaN(Number(e.currentTarget.value)) ? null : Number(e.currentTarget.value))} />
            ) : f.kind === "line" ? (
              <input value={cur ?? ""} onInput={(e) => set(f.key, e.currentTarget.value)} />
            ) : (
              <textarea rows={3} value={cur ?? ""} onInput={(e) => set(f.key, e.currentTarget.value)} />
            )}
            {f.custom && <input placeholder={f.custom.placeholder} value={values[f.custom.key] ?? ""} onInput={(e) => set(f.custom.key, e.currentTarget.value)} />}
          </label>
        );
      })}
      <div class="buttons">
        <Act kind="danger" disabled={!card.answerable} title={t`告诉 Agent 取消这次请求`} work={() => reply("cancel")}>
          {t`取消请求`}
        </Act>
        <Act disabled={!card.answerable} title={t`跳过，让 Agent 接着干`} work={() => reply("decline")}>
          {t`跳过`}
        </Act>
        <Act kind="primary" disabled={!card.answerable || !filled.ok} work={() => reply("accept")}>
          {t`提交`}
        </Act>
      </div>
    </>
  );
}

/** A session waiting for the person's reply: write it back to that session. */
function Reply({ at, card, done }: Props) {
  const [text, setText] = useState("");
  const reply = fill(card.reply, { text });
  return (
    <>
      <textarea rows={2} value={text} placeholder={t`回复`} onInput={(e) => setText(e.currentTarget.value)} />
      <div class="buttons">
        <Act kind="primary" disabled={!reply.ok} work={() => act(at, reply.body).then(() => (setText(""), done()))}>
          {t`发送`}
        </Act>
      </div>
    </>
  );
}
