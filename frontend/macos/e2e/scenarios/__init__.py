# @project-doc docs/operations/20261031-testing.md#writing_scenarios
"""The product end-to-end scenarios and what they share.

A scenario is a function `(ctx, c)` registered with `@scenario`: `ctx` is the running server (and
app), `c` records checks. Each one builds its own team (agents, digital employees, team and
a scripted agent directory) so scenarios run side by side on one server, each driving an app of
its own; the ones that restart a server or need other settings bring a server of their own
(`ctx.private`) and run from the start beside the rest.
"""

import contextlib
import copy
import os

import janus_runtimes
import lib
import system
from app import App, drawn
from lib import Server, free_addr, stand_in_runtimes


class Scenario:
    def __init__(self, fn, name, first, real, own, needs, budget, takes, app, mac, runtimes):
        self.fn, self.name, self.first, self.real, self.own, self.needs = fn, name, first, real, own, needs
        self.takes, self.app, self.mac = takes, app, mac
        self.runtimes = set(runtimes or takes) & set(janus_runtimes.PROGRAMS)
        self.budget = budget and budget * system.SLOWER
        self.doc = (fn.__doc__ or "").strip().splitlines()[0]


SCENARIOS = []
# What a scenario may take unless it says otherwise, in seconds.
BUDGET = 30


def scenario(name, first=False, real=False, own=False, needs=None, budget=BUDGET, takes=(), app=False, mac=False, runtimes=()):
    """Register a scenario. `first` runs before all others (setup that others may rely on); `own`
    takes a slot beside the others without waiting for `first` (it brings its own server and app,
    `ctx.private`, and uses neither of the shared ones); `real` only with --real; `needs` names a
    scenario whose data it reads, chosen along with it; `app` is about the app alone and says nothing
    without one; `mac` is about what only macOS has. `takes` names the real models it
    uses, by their files (`credentials.FILES`): only those go into the virtual machine.
    `runtimes` names the real agents it runs (janus_runtimes.py), when they are not those of `takes`.

    `budget` is the seconds it may take on a Mac running the whole test (`system.SLOWER` elsewhere): at most `--jobs`
    scenarios run at once, the largest budget first, so the longest never begins last; one that takes
    longer is named in the summary, and fails at twice as long (`app.OVER_BUDGET`). A scenario
    that grows slower says so here, where a review sees it. None is no budget: for the ones whose
    time is a real agent's or npm's."""
    def add(fn):
        SCENARIOS.append(Scenario(fn, name, first, real, own, needs, budget, takes, app, mac, runtimes))
        return fn
    return add


class Ctx(lib.Ctx):
    """The shared server with the Mac app beside it: a scenario checks what the app shows."""

    def __init__(self, **kw):
        super().__init__(**kw)
        self.app = None

    def npm_env(self):
        """`server_env` for a server of real agents: what it installs comes from npm. npm gives up on a download
        after 5 minutes, long enough for several at once on a slow network: it leaves out the agent's own
        program without a word when it does. No runtime is updated under a scenario: that would download the newest."""
        env = {k: v for k, v in self.server_env.items() if k != "npm_config_registry"}
        return {**env, "npm_config_fetch_timeout": "300000", "JANUS_RUNTIME_CHECK_AFTER_MS": "86400000"}

    @contextlib.contextmanager
    def private(self, name, settings=None, app_env=None, **env):
        """A Janus home, server and app of this scenario's own, set up like the shared ones but
        for `env` (and the app's own `app_env` and local `settings`): for a scenario that restarts its server or needs
        other settings, so it runs beside the others instead of after them. Its pictures join the
        others in report/app."""
        home = self.path(name, "home")
        stand_in_runtimes(home, self.python)
        addr = free_addr()
        server = Server(self.server_bin, home, os.path.join(self.report, f"janus-{name}.log"), addr=addr, env=dict(self.server_env, **env),
                        host_home=self.host_home)
        app = None
        try:
            server.start()
            if not self.no_app:
                app = App(self.app_bin, home, addr, os.path.join(self.report, f"app-{name}"), os.path.join(self.report, f"app-{name}.log"),
                          env=app_env, settings=settings)
                app.ready()
            c = copy.copy(self)
            c.home, c.addr, c.server, c.app = home, addr, server, app
            yield c
        finally:
            if app:
                app.quit()
                app.collect_shots(os.path.join(self.report, "app"))
            server.stop()

    def with_app(self, app):
        """This context for one scenario, driving `app`: scenarios side by side each drive an app
        of their own, so what one leaves open (a sheet, a page) never meets another."""
        c = copy.copy(self)
        c.app = app
        return c

    def replied(self, run_id, text):
        """The stand-in agent's replies to `text` in run `run_id` (it answers 「回复：<text>」). An
        event's own text is a summary of a long message; the whole of it is in `data.text`."""
        evs = self.api("GET", self.at(run_id))["events"]
        return [e for e in evs if e["type"] == "member.message" and f"回复：{text}" in e["data"].get("text", e["text"])]

    def chat(self, employee, text):
        """A new conversation with `employee`, `text` said in it and answered; its run id."""
        chat = self.open_chat(employee, opened=False)
        chat.act("message", member="lead", text=text)
        lib.wait(lambda: self.replied(chat.id, text), f"对话回复「{text}」", 60)
        return chat.id

    def ui(self, c, run_id, pred, what, pages=(), timeout=60, on=()):
        """The app shows run `run_id` as `pred` expects, checked after the commands `on` (the
        page where the person sees it: the view is read for the session on screen); pictures each
        page in `pages` (`talk`, `audit`, `subtask:<id>`, `member:<id>`, or a full command)."""
        if not self.app:
            return None
        st = self.app.until(lambda s: (s.get("run") or {}).get("id") == run_id and s["run"]["loaded"] and pred(s["run"], s),
                            what, f"open {self.owner(run_id)}:{run_id}", *on, timeout=timeout)
        c(True, f"应用：{what}")
        for page in pages:
            name = run_id + "-" + "".join(ch if ch.isalnum() else "-" for ch in page).strip("-")
            cmd = page if " " in page else f"page {page}"
            self.app.do(f"open {self.owner(run_id)}:{run_id}", cmd, f"shot {name}")
            c(drawn(self.app.picture(name)), f"应用：{page} 页画出来了（{name}.png）")
        return st


def listed(s, project):
    """The records the app's sidebar lists under `project`, by id."""
    return {r["id"]: r for g in s["sidebar"]["projects"] if g["id"] == project for r in g["records"]}


def why_failed(s):
    """What the app says of the open chat's failed turn: the notice over the composer (none when it shows none), and
    the lines where such turns were."""
    r = s["run"]
    lead = (r.get("conversations") or {}).get("member:lead") or {"notes": []}
    return r.get("problem") or {}, [n["text"] for n in lead["notes"] if n["text"].startswith("✕ ")]


def openings(chat):
    """How many times the session of `chat` was opened and waited for the person to speak first."""
    return len(chat.has("member.status", data__note="session_open"))


def same_actions(ctx, c, st, run_id, what):
    """The run menu and card offer what the server's view allows (`actions`), and the note above
    the card is the server's, item by item."""
    view = ctx.api("GET", f"{ctx.at(run_id)}/view")
    served = {k: v["ok"] for k, v in view["actions"].items()}
    c(st["run"]["allowed"] == served and st["run"]["resumeNote"] == view.get("resumeNote"),
      f"应用：{what}能做的操作和任务标题下的提示与服务端一致（应用 {st['run']['allowed']}，服务端 {served}）")
    return served


# The scenario modules register themselves on import, in this order.
from scenarios import setup, general, project_default, project_order, cli, agent_login, journeys, review, decisions, settled_asks, as_it_comes, failures, unfinished, controls, plan_mode, sessions, lead_waits, lead_rests, chats, chat_turns, chat_crowded, project_chats, at_files, chat_copies, hub_chats, hub_asks, subagents, project_hub, new_projects, crew, add_people, retract, waiting, background, artifacts, employees, employees_fixed, skills, mcp_eras, runtimes, computer_use, in_folder, worktrees, subfolder, queue, activity, critique, seats, chat_pool, chat_failed, chat_reopened, doc_links, reply_code, pi, own_programs, loops, memory, memory_commits, about_you, host_env, access, restart, processes, app_server, language, time_zone, launch_at_login, menu_bar, navigation, feedback, updates, problems, guide, get_started, tour, steward, steward_teams, steward_reads, steward_hub, steward_health, steward_told, steward_follow_ups, undo_order, steward_chats, steward_tidy, steward_routines, steward_sessions, steward_wiki_sync, steward_library, steward_shell, steward_cut_off, steward_brief, steward_turn_git, wechat, telegram, feishu, steward_files, connectors, apple_apps, real, real_critique, real_pi, real_steward, real_steward_wiki, real_steward_long, real_steward_cut_off, real_recruiter, real_hub, real_steward_project_hub, real_chats, real_turns, real_at_files, real_reopened  # noqa: E402,F401
