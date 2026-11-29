// The web client: follow runs from a phone and answer what holds them up
// (docs/decisions/20261129-minimal_web_client.md). Two tabs, the inbox and the goals, a run's page,
// a new goal, and pairing.

import { effect } from "@preact/signals";
import { render } from "preact";
import { unpaired } from "./lib/api.ts";
import { t } from "./lib/i18n.ts";
import { connected, follow, inbox } from "./lib/live.ts";
import { link, route } from "./lib/router.ts";
import "./lib/drawn.ts";
import { Inbox } from "./pages/inbox.tsx";
import { New } from "./pages/new.tsx";
import { Pair, Unpaired } from "./pages/pair.tsx";
import { Run } from "./pages/run.tsx";
import { Tasks } from "./pages/tasks.tsx";
import { Empty } from "./ui.tsx";
import "./styles.css";

function Page() {
  const r = route.value;
  switch (r.page) {
    case "inbox":
      return <Inbox />;
    case "tasks":
      return <Tasks />;
    case "run":
      return <Run id={r.id} />;
    case "new":
      return <New />;
    default:
      return <Empty>{t`找不到这个页面。`}</Empty>;
  }
}

function App() {
  const r = route.value;
  if (r.page === "pair") return <Pair code={r.code} />;
  if (unpaired.value) return <Unpaired />;
  const count = inbox.value.length;
  const tab = r.page === "inbox" || r.page === "tasks" ? r.page : "";
  return (
    <>
      <header class="top">
        <a class="brand" {...link("/")}>
          Janus
        </a>
        {!connected.value && <span class="meta">{t`连接中…`}</span>}
        <a class="btn primary" {...link("/new")}>
          {t`新任务`}
        </a>
      </header>
      <main>
        <Page />
      </main>
      <nav class="tabs">
        <a class={tab === "inbox" ? "on" : ""} {...link("/")}>
          {t`收件箱`}
          {count > 0 && <b>{count}</b>}
        </a>
        <a class={tab === "tasks" ? "on" : ""} {...link("/tasks")}>
          {t`任务`}
        </a>
      </nav>
    </>
  );
}

effect(() => {
  const n = inbox.value.length;
  document.title = n ? `(${n}) Janus` : "Janus";
});

if (route.value.page !== "pair") follow();
render(<App />, document.getElementById("app")!);
