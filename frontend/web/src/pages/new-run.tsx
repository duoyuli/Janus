// A new goal in one sentence: pick the team, say what you want, and the lead takes it.

import { useState } from "preact/hooks";
import { type Json, post } from "../lib/api.ts";
import { useDrawn } from "../lib/drawn.ts";
import { t } from "../lib/i18n.ts";
import { runs, useResource } from "../lib/live.ts";
import { go } from "../lib/router.ts";
import { Act, Empty, NotYet, Stale } from "../ui.tsx";

export function NewRun() {
  // The teams a goal can go to: the setup's (`GET /api/setup`) `teams`.
  const setup = useResource("/api/setup");
  const list: Json[] | undefined = setup.value?.teams;
  const [team, setTeam] = useState("");
  const [goal, setGoal] = useState("");
  const chosen = team || list?.[0]?.id || "";
  useDrawn("newRun", () => list && { teams: list.map((team) => team.id), team: chosen });
  if (!list) return <NotYet remote={setup} />;
  if (!list.length) return <Empty>{t`还没有团队，先在 Mac 上建一个。`}</Empty>;
  const start = async () => {
    const { id } = await post("/api/runs", { goal: goal.trim(), team: chosen });
    void runs.load();
    go(`/runs/${encodeURIComponent(id)}`, true);
  };
  return (
    <form class="card stack" onSubmit={(e) => e.preventDefault()}>
      <Stale remote={setup} />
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
