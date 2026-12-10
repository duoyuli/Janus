// A new goal in one sentence: pick the team, say what you want, and the lead takes it.

import { useEffect, useState } from "preact/hooks";
import { post } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { loadRuns, loadTeams, teams } from "../lib/live.ts";
import { go } from "../lib/router.ts";
import { Act, Empty } from "../ui.tsx";

export function NewRun() {
  const list = teams.value;
  const [team, setTeam] = useState("");
  const [goal, setGoal] = useState("");
  useEffect(() => void loadTeams(), []);
  const chosen = team || list[0]?.id || "";
  useDrawn("newRun", () => ({ teams: list.map((team) => team.id), team: chosen }));
  if (!list.length) return <Empty>{t`还没有团队，先在 Mac 上建一个。`}</Empty>;
  const start = async () => {
    const { id } = await post("/api/runs", { goal: goal.trim(), team: chosen });
    void loadRuns();
    go(`/runs/${encodeURIComponent(id)}`, true);
  };
  return (
    <form class="card stack" onSubmit={(e) => e.preventDefault()}>
      <label class="field">
        <span>{t`团队`}</span>
        <select value={chosen} onChange={(e) => setTeam(e.currentTarget.value)}>
          {list.map((team) => (
            <option key={team.id} value={team.id}>
              {team.name}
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
