// The newest goals as the service lists them: what each is called, how it stands (or that something
// in it waits on the person), where it runs.

import type { Json } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { inbox, runs } from "../lib/live.ts";
import { link } from "../lib/router.ts";
import { Empty, NotYet, Pill, Stale, ago } from "../ui.tsx";

export function Runs() {
  const list = runs.value;
  // While something in a run waits on the person, its row says so instead of its own state.
  const waiting = inbox.value?.byRun ?? {};
  const label = (r: Json) => waiting[r.id]?.label ?? r.label;
  useDrawn("runs", () => list?.map((r) => ({ id: r.id, title: r.title, label: label(r)?.text ?? "", team: r.teamName ?? "" })) ?? null);
  if (!list) return <NotYet remote={runs} />;
  if (!list.length) return <Empty>{t`还没有任务。`}</Empty>;
  return (
    <>
      <Stale remote={runs} />
      <ul class="list">
        {list.map((r) => (
          <li class="card" key={r.id} data-run={r.id}>
            <a class="card-body" {...link(`/runs/${encodeURIComponent(r.id)}`)}>
              <span class="row">
                <strong class="grow">{r.title}</strong>
                <Pill label={label(r)} />
              </span>
              <span class="meta">{[r.teamName ?? "", ago(r.createdAt)].filter(Boolean).join(" · ")}</span>
            </a>
          </li>
        ))}
      </ul>
    </>
  );
}
