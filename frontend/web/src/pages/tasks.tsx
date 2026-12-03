// The newest goals as the service lists them: what each is called, how it stands (or that something
// in it waits on the person), where it runs.

import type { Json } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { runs, waiting } from "../lib/live.ts";
import { link } from "../lib/router.ts";
import { Empty, Pill, ago } from "../ui.tsx";

export function Tasks() {
  const list = runs.value;
  // While something in a run waits on the person, its row says so instead of its own state.
  const label = (r: Json) => waiting.value[r.id]?.label ?? r.label;
  useDrawn("tasks", () => list.map((r) => ({ id: r.id, title: r.title, label: label(r)?.text ?? "", workspace: r.workspaceName ?? "" })));
  if (!list.length) return <Empty>{t`还没有任务。`}</Empty>;
  return (
    <ul class="list">
      {list.map((r) => (
        <li class="card" key={r.id} data-run={r.id}>
          <a class="card-body" {...link(`/runs/${encodeURIComponent(r.id)}`)}>
            <span class="row">
              <strong class="grow">{r.title}</strong>
              <Pill label={label(r)} />
            </span>
            <span class="meta">{[r.workspaceName ?? "", ago(r.createdAt)].filter(Boolean).join(" · ")}</span>
          </a>
        </li>
      ))}
    </ul>
  );
}
