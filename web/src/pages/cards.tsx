// A request waiting on the person, answered on the run page: the same cards (`view.cards`) the
// Mac app's run page shows under 待处理. What a card says and an approval's buttons come from the
// service; the page only collects the choice and sends it (`POST /api/runs/{id}/actions`).

import { useState } from "preact/hooks";
import { type Json, act } from "../lib/api.ts";
import { t } from "../lib/i18n.ts";
import { Act, Pill } from "../ui.tsx";

type Props = { run: string; card: Json; request: Json; live: boolean; done: () => void };

export function Card(p: Props) {
  const { card } = p;
  return (
    <section class="card request" data-key={card.key}>
      <div class="row">
        <Pill label={card.pill} />
        <strong class="grow">{card.title}</strong>
      </div>
      {card.text && <p class="text">{card.text}</p>}
      {card.reason && <p class="meta">{card.reason}</p>}
      {card.command && <pre class="code">{card.command}</pre>}
      {(card.facts ?? []).map(([k, v]: [string, string]) => (
        <p class="meta" key={k}>
          {k}：{v}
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
            <Act key={a.label} kind={a.prominent ? "primary" : "plain"} title={a.help} disabled={!p.live} work={() => act(p.run, a.body).then(p.done)}>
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

/** Pick an option, or write the answer: a decision with no option is answered with the text itself. */
function Question({ run, card, request, live, done }: Props) {
  const [picked, setPicked] = useState("");
  const [note, setNote] = useState("");
  const options: string[] = card.options ?? [];
  const free = card.kind === "decision" && !picked;
  const answer = free ? note.trim() : picked;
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
      <textarea rows={2} value={note} placeholder={options.length ? t`补充说明（可选）` : t`你的回答`} onInput={(e) => setNote(e.currentTarget.value)} />
      <div class="buttons">
        <Act kind="primary" disabled={!live || !answer} work={() => act(run, { type: "answer", key: card.key, task: request.task ?? "", answer, note: free ? "" : note.trim() }).then(done)}>
          {t`提交回答`}
        </Act>
      </div>
    </>
  );
}

/** A form's fields as the service read them from its schema, or a link to open and confirm. */
function Form({ run, card, request, live, done }: Props) {
  const [values, setValues] = useState<Record<string, Json>>({});
  const set = (k: string, v: Json) => setValues({ ...values, [k]: v });
  const content = Object.fromEntries(Object.entries(values).filter(([, v]) => !(v === null || v === "" || (Array.isArray(v) && !v.length))));
  const missing = (card.fields ?? []).some((f: Json) => f.required && content[f.key] === undefined);
  const send = (action: string) => act(run, { type: "input", key: card.key, task: request.task ?? "", agent: request.agent ?? "", action, content: action === "accept" ? content : {} }).then(done);
  if (card.kind === "link") {
    return (
      <>
        {card.url && (
          <a class="code" href={card.url} target="_blank" rel="noreferrer noopener">
            {card.url}
          </a>
        )}
        <div class="buttons">
          <Act disabled={!live} work={() => send("decline")}>
            {t`拒绝`}
          </Act>
          <Act kind="primary" disabled={!live} work={() => send("accept")}>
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
        <Act disabled={!live} work={() => send("decline")}>
          {t`跳过`}
        </Act>
        <Act kind="primary" disabled={!live || missing} work={() => send("accept")}>
          {t`提交`}
        </Act>
      </div>
    </>
  );
}

/** A session waiting for the person's reply: write it back to that session. */
function Reply({ run, request, done }: Props) {
  const [text, setText] = useState("");
  const to = request.task ? { task: request.task } : { agent: request.agent || "lead" };
  return (
    <>
      <textarea rows={2} value={text} placeholder={t`回复`} onInput={(e) => setText(e.currentTarget.value)} />
      <div class="buttons">
        <Act kind="primary" disabled={!text.trim()} work={() => act(run, { type: "message", ...to, text: text.trim() }).then(() => (setText(""), done()))}>
          {t`发送`}
        </Act>
      </div>
    </>
  );
}
