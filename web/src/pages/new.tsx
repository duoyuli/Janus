// A new goal in one sentence: pick the workspace, say what you want, and the lead takes it.

import { useEffect, useState } from "preact/hooks";
import { post } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { loadRuns, loadWorkspaces, workspaces } from "../lib/live.ts";
import { go } from "../lib/router.ts";
import { Act, Empty } from "../ui.tsx";

export function New() {
  const list = workspaces.value;
  const [workspace, setWorkspace] = useState("");
  const [goal, setGoal] = useState("");
  useEffect(() => void loadWorkspaces(), []);
  const chosen = workspace || list[0]?.id || "";
  useDrawn("new", () => ({ workspaces: list.map((w) => w.id), workspace: chosen }));
  if (!list.length) return <Empty>{t`还没有工作区，先在 Mac 上建一个。`}</Empty>;
  const start = async () => {
    const { id } = await post("/api/runs", { goal: goal.trim(), workspace: chosen });
    void loadRuns();
    go(`/runs/${encodeURIComponent(id)}`, true);
  };
  return (
    <form class="card stack" onSubmit={(e) => e.preventDefault()}>
      <label class="field">
        <span>{t`工作区`}</span>
        <select value={chosen} onChange={(e) => setWorkspace(e.currentTarget.value)}>
          {list.map((w) => (
            <option key={w.id} value={w.id}>
              {w.name}
            </option>
          ))}
        </select>
      </label>
      <label class="field">
        <span>{t`目标`}</span>
        <textarea rows={4} value={goal} placeholder={t`想要什么结果？`} onInput={(e) => setGoal(e.currentTarget.value)} />
      </label>
      <div class="buttons">
        <Act kind="primary" disabled={!goal.trim()} work={start}>
          {t`交给负责人`}
        </Act>
      </div>
    </form>
  );
}
