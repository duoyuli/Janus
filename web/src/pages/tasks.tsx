// The newest goals as the service lists them: what each is called, how it stands, where it runs.

import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { runs, workspaces } from "../lib/live.ts";
import { link } from "../lib/router.ts";
import { Empty, Pill, ago } from "../ui.tsx";

export function Tasks() {
  const list = runs.value;
  const named = new Map(workspaces.value.map((w) => [w.id, w.name]));
  useDrawn("tasks", () => list.map((r) => ({ id: r.id, title: r.title, label: r.label?.text ?? "" })));
  if (!list.length) return <Empty>{t`还没有任务。`}</Empty>;
  return (
    <ul class="list">
      {list.map((r) => (
        <li class="card" key={r.id} data-run={r.id}>
          <a class="card-body" {...link(`/runs/${encodeURIComponent(r.id)}`)}>
            <span class="row">
              <strong class="grow">{r.title}</strong>
              <Pill label={r.label} />
            </span>
            <span class="meta">{[named.get(r.workspace) ?? "", ago(r.createdAt)].filter(Boolean).join(" · ")}</span>
          </a>
        </li>
      ))}
    </ul>
  );
}
