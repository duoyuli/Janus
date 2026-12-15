// The inbox: what waits on the person, newest first, as the service lists it (`pending`). A plain
// choice is answered right here with the request body the service gives; anything else opens the
// run, where its card is. Putting off and ignoring stay in the Mac app.

import { useState } from "preact/hooks";
import { type Json, act, record } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { inbox } from "../lib/live.ts";
import { link, recordPage } from "../lib/router.ts";
import { Act, Empty, NotYet, Stale, ago } from "../ui.tsx";

export function Inbox() {
  const entries = inbox.value?.pending;
  // What the service said of an answer that came second (answered on the Mac meanwhile).
  const [notice, setNotice] = useState("");
  useDrawn("inbox", () => entries?.map((e) => ({ key: e.key, title: e.title, buttons: e.actions.length ? e.actions.map((a: Json) => a.label) : [t`去处理`] })) ?? null);
  if (!entries) return <NotYet remote={inbox} />;
  const answer = (e: Json, body: Json) => act(record(e.owner, e.run), body).then((r) => (setNotice(r?.note ?? ""), inbox.load()));
  return (
    <>
      <Stale remote={inbox} />
      {notice && <p class="notice">{notice}</p>}
      {entries.length ? (
        <ul class="list">
          {entries.map((e) => (
            <li class="card" key={e.key} data-key={e.key} data-run={e.run}>
              <a class="card-body" {...link(recordPage(e.owner, e.run))}>
                <strong>{e.title}</strong>
                {e.text && <span class="text">{e.text}</span>}
                <span class="meta">{[e.teamName, e.runTitle, e.sub, e.ts ? ago(e.ts) : ""].filter(Boolean).join(" · ")}</span>
              </a>
              <div class="buttons">
                {e.actions.length ? (
                  e.actions.map((a: Json) => (
                    <Act key={a.label} kind={a.prominent ? "primary" : "plain"} title={a.help} disabled={a.disabled} work={() => answer(e, a.body)}>
                      {a.label}
                    </Act>
                  ))
                ) : (
                  <a class="btn primary" {...link(recordPage(e.owner, e.run))}>
                    {t`去处理`}
                  </a>
                )}
              </div>
            </li>
          ))}
        </ul>
      ) : (
        <Empty>{t`清空了，没有待处理的事。`}</Empty>
      )}
    </>
  );
}
