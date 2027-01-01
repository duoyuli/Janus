#!/usr/bin/env python3
"""End-to-end data upgrade test: old releases write data, the current build upgrades it.

For each release tag (default: the three newest `v*` tags, the newest stable release always one of them) this builds that release's server from
the tag's source, starts it on a scratch Janus home, writes data through its API the way the app
does (agents, default and custom digital employees, an edited default, two teams of one folder) plus a
finished run with that release's member snapshot, and starts it again to write what its API
supports of the settings and records later migrations rewrote (the steward's settings, code mode,
the library's automatic update, inbox marks, follow-ups, chats, a Loop), and the teams' memories. It stops it and starts
the current build on the same home. Then it checks what the upgrade promises:

- the data version is the latest, a backup was taken, and `janus migrate --dry-run` finds every
  stored object in the latest shape;
- untouched default digital employees carry the current default text; an edited one keeps the
  person's text and offers the new one; custom data is unchanged apart from the migrated fields;
- each team became a project and a preset, the two of one folder one project with both teams'
  memories, and the folder a chat worked in a project of its own;
- the settings and records written in the second start keep their values;
- from a release that already has projects, the person's employees, presets, projects, chats and
  Loops are as they were (`write_projects`);
- from such a release, a team's task that was under way is done where it was begun
  (`check_work_under_way`);
- from a release Grok could lead in, nobody on Grok is marked to lead, a preset it leads keeps its
  people and says who can lead instead, its task under way stops and says why, and the one it delivered
  stands (`check_led_by_grok`);
- a second start upgrades nothing and takes no new backup;
- a database from a newer Janus is refused.

The home an older release left, packed into one file (`PACKED`, written by `--pack FILE` on a Mac), is
upgraded too; `--packed FILE` upgrades such a file alone: on Windows no older release runs to write one.

Nothing in the checkout is touched: sources, builds and homes live in a temporary directory (each
release's build is kept in the system's temporary directory by commit, for the next runs), and the
servers listen on a free port of 127.0.0.1 (never the person's own 7878).

Usage: backend/e2e/upgrade.py [--from TAG ...] [--keep] [--dump-fixture PATH]
`--dump-fixture` writes the oldest tag's data (configs and runs, before the upgrade) as SQL for
`backend/testdata/upgrade/`.
"""

import argparse
import contextlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

# Imports from e2e/ must not leave __pycache__ in the checkout (AGENTS.md rule 9).
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import system  # noqa: E402
from lib import (HOMES, ROOT, ApiError, Checks, Ctx, Failure, Fake, Server, build_server, foreign, free_addr, git_repo, home_db, http, lower_priority, machine_lock, read_file, run,  # noqa: E402
                 say, stand_in_runtimes, subtask, wait)

check = Checks("升级")

# Both servers run offline: the steward's minute and the runtimes' update check wait a day (so the
# steward, set up below, never starts its sidecar), and npm, should anything ask it, reaches a
# closed port.
QUIET = {"JANUS_STEWARD_TICK_MS": "86400000", "JANUS_RUNTIME_CHECK_AFTER_MS": "86400000",
         "npm_config_registry": "http://127.0.0.1:9/"}
# The steward's model key: a stand-in, never a real credential.
STEWARD_KEY = "sk-e2e-not-a-key"
# The data version from which a release keeps whole sessions itself, and says so.
WHOLE_SESSIONS = 159
# The data version from which a project's work goes to an Agent by default, never to a team or an employee.
AGENT_WORK = 165
# From this data version on every Loop is the project hub's (接口人 until 173); one that only told the person has that in its prompt.
HUB_WATCHES = 168
ONLY_TELLS = "只告诉我的早报"
# A release from this data version on tells whose request came back to the person, by name alone before 171.
RETURNS_REQUESTS = 164
# The data version from which a release works in the folder itself when it is clean; before, always in a copy.
IN_FOLDER = 160
# From this data version on nobody leads on Grok.
NOT_GROK = 176
# From this data version on the daily brief is turned off with a switch of its own; before, by a time left empty.
BRIEF_SWITCH = 174
# A snooze still on whenever the test runs (2100-01-01).
SNOOZED_UNTIL = 4102444800000


# Default digital employees whose id changed in data version 17 (`RENAMED`, in
# backend/crates/janus-migrations/src/steps/employees.rs),
# the ids the product group took in data version 32 (`NAMED_AFTER_PEOPLE`) and those that took
# another person's name in data versions 33 (`RENAMED_PEOPLE`) and 143 (`XIAOLONG`), and 接口人, 项目主控 since
# data version 173 (`LIAISON`).
RENAMED = {"coordinator": "pmo", "researcher": "marketing", "implementer": "developer", "reviewer": "qa", "inner-grill": "friend"}
PEOPLE = {"pmo": "zhang-yiming", "marketing": "li-yanhong", "product-manager": "zhang-xiaolong", "developer": "qiu-bojun", "qa": "zhang-ruimin", "zhang-ruimin": "lei-jun", "zhang-xiaolong": "ma-huateng", "liaison": "project-hub"}


def current_id(employee_id):
    """The id a default digital employee has after upgrading."""
    while True:
        nxt = RENAMED.get(employee_id) or PEOPLE.get(employee_id)
        if not nxt:
            return employee_id
        employee_id = nxt


def release_id(employee_id, employees):
    """The id a default digital employee has in a release whose digital employees are `employees`."""
    while employee_id not in employees:
        employee_id = RENAMED.get(employee_id) or PEOPLE.get(employee_id)
    return employee_id


def seeds_in(backend):
    """The default digital employees' id → (name, duty, prompt) in a version's `backend/`: one
    Markdown file each in `crates/janus-assets/employees/` (`src/assets/employees/` before the
    packages were split, `employees/` before the backend's folders were
    grouped, `roles/` in releases before data version 86; metadata between
    `---` lines, then the instructions; the duty was `desc` before data version 96), or, in releases
    before that, the `SEEDS` of `src/agents/roles.rs`."""
    files = next((d for d in (os.path.join(backend, n) for n in ("crates/janus-assets/employees", "src/assets/employees", "employees", "roles")) if os.path.isdir(d)), None)
    if files:
        out = {}
        for name in sorted(os.listdir(files)):
            if not name.endswith(".md"):
                continue
            with open(os.path.join(files, name)) as f:
                head, body = f.read()[len("---\n"):].split("\n---\n", 1)
            meta = dict(line.split(":", 1) for line in head.splitlines())
            duty = meta["duty"] if "duty" in meta else meta["desc"]
            out[name.removesuffix(".md")] = (meta["name"].strip().strip('"'), duty.strip().strip('"'), body.strip())
        return out
    with open(os.path.join(backend, "src", "agents", "roles.rs")) as f:
        source = f.read()
    src = source[source.index("pub(super) const SEEDS") :]
    out = {}
    for blk in src.split("RoleSeed {")[1:]:
        f = {}
        for line in blk.split("\n"):
            t = line.strip()
            for k in ("id", "name", "desc", "prompt"):
                if t.startswith(k + ': "'):
                    f[k] = json.loads(t[len(k) + 2 :].rstrip(","))
        out[f["id"]] = (f["name"], f["desc"], f["prompt"])
    return out


class Fresh(Server):
    """A server that listens on a port nothing holds each time it starts. The old and new servers
    start one after another on the same home for minutes; a port chosen once was free when chosen,
    but between two starts another test's server (the product test runs beside this one) could
    take it, and the next start would exit at once."""

    def start(self):
        self.addr = free_addr()
        HOMES[self.addr] = self.home
        SERVING[0] = self.addr
        return super().start()


class Release(Fresh):
    """A release's server. Releases up to 2026.12.20 lock Janus home with `flock`, which belongs to
    the open file: a process the server had just started (the chat's agent) keeps a copy of it
    until its `exec`, so a release stopped in that moment leaves the home locked a moment after it
    exits. Its stop waits for the lock to
    go, as the app waits for it before starting its own (`Backend.start`). The current build's lock
    goes with its process: its stop does not wait, so a start refused after it still fails."""

    def stop(self):
        super().stop()
        pid_file = os.path.join(self.home, "janus.pid")
        if not os.path.exists(pid_file):
            return
        for _ in range(500):
            # Closing the file lets go of the lock.
            with open(pid_file) as f:
                if system.lock(f, wait=False):
                    return
            time.sleep(0.01)
        raise Failure(f"{self.binary} 退出 5 秒后 Janus home 还被锁着")


# The address of the server started last: the one `api` talks to.
SERVING = [None]


def api(method, path, body=None):
    return http(SERVING[0], method, path, body)


# Released servers never change, so each is built once, by commit, and kept in the system's
# temporary directory (not the checkout, not the person's home) for the next runs.
BUILDS = os.path.join(tempfile.gettempdir(), "janus-e2e-builds")


def build_old(tag, tmp):
    """The tag's server binary, built from the tag's own source in `tmp` unless a build of the
    same commit is kept from an earlier run."""
    src = os.path.join(tmp, "src-" + tag)
    os.makedirs(src)
    archive = subprocess.run(["git", "-C", ROOT, "archive", tag, "backend"], capture_output=True, check=True).stdout
    run(["tar", "-x", "-C", src], input=archive)
    commit = subprocess.run(["git", "-C", ROOT, "rev-parse", tag + "^{commit}"], capture_output=True, text=True, check=True).stdout.strip()
    kept = os.path.join(BUILDS, commit, "janus")
    binary = os.path.join(tmp, "janus-" + tag)
    if os.path.exists(kept):
        say(f"{tag} 的服务用已经构建过的（{commit[:8]}）")
    else:
        # One target directory per tag: a shared one can leave the previous tag's binary in place.
        target = os.path.join(tmp, "target-" + tag)
        say(f"构建 {tag} 的服务…")
        run(["cargo", "build", "--locked", "-q", "--manifest-path", os.path.join(src, "backend", "Cargo.toml")],
            env=dict(os.environ, CARGO_TARGET_DIR=target))
        os.makedirs(os.path.dirname(kept), exist_ok=True)
        # Written aside and renamed: a run beside this one never reads half a binary.
        part = f"{kept}.{os.getpid()}"
        shutil.copy(os.path.join(target, "debug", "janus"), part)
        os.replace(part, kept)
    shutil.copy(kept, binary)
    return binary, seeds_in(os.path.join(src, "backend"))


def old_member(id_, name, runtime, lead, employee_id, version):
    """A run member as a release at data `version` wrote it. Before data version 23 the agent
    connection was `runtime` and the runtime was `kind`; from 23 on they are `connection`,
    `connection_name` and `runtime` (migration `rename_member_connection`), from 90 on `agent` and
    `agent_name`, and from 92 on `agent`, `agentName` and `kind`. From 27 on a member
    says whether it proposes digital employees (`hires`). Before 86 its digital employee is its
    `role_id` and their instructions its `role_prompt`; from 92 on they are `employee` and
    `employeePrompt`. From 96 on `desc`, `init` and `hires` are `duty`, `initials` and
    `proposeEmployees`. From 120 on it records the version of its digital employee it was made
    from (`employeeVersion`), from 145 on it has no color or initials, and from 161 to 163 it says
    whether it may dispatch work (`canDispatch`). From 164 on it says neither what it may propose nor
    dispatch, only which of the fixed ones it is, which none here is. Data version 0 still
    had the role label and the model label."""
    was = "employee" if version >= 86 else "role"
    m = {
        "id": id_, "name": name, "desc": "旧职责", "lead": lead, "color": "#5452e8",
        "init": "LD", "model": "", "effort": "", "session": {}, "permission": "Auto",
        "prompt": "", f"{was}_prompt": "", "resources": [], f"{was}_id": employee_id,
    }
    if version >= 92:
        m.update({"agent": runtime, "agentName": "Claude", "kind": "claude",
                  "employeePrompt": m.pop("employee_prompt"), "employee": m.pop("employee_id")})
    elif version >= 90:
        m.update({"agent": runtime, "agent_name": "Claude", "runtime": "claude"})
    elif version >= 23:
        m.update({"connection": runtime, "connection_name": "Claude", "runtime": "claude"})
    else:
        m.update({"runtime": runtime, "kind": "claude", "runtime_name": "Claude"})
    if version >= 27:
        m["hires"] = False
    if version >= 96:
        for was_key, key in (("desc", "duty"), ("init", "initials"), ("hires", "proposeEmployees")):
            m[key] = m.pop(was_key)
    if version >= 120:
        m["employeeVersion"] = 1
    if version >= 145:
        del m["color"], m["initials"]
    if version >= 164:
        del m["proposeEmployees"]
    elif version >= 161:
        m["canDispatch"] = False
    if version == 0:
        m.update({"role": "旧定位", "model_label": "Opus（Agent 默认）"})
    return m


# What a release's setup API calls an agent, an employee and a team, and their fields: from
# 2026.12.09.13 (data versions 82–91) the names the screens use, before it the old ones.
OLD_NAMES = {"agents": "connections", "employees": "roles", "teams": "workspaces", "agent": "connection",
             "employee": "role", "clones": "slots", "sharedContext": "brief"}


def setup_names(setup):
    """The names the release that served `setup` (its `GET /api/setup`) uses."""
    return {k: k for k in OLD_NAMES} if "agents" in setup else OLD_NAMES


def write_old_data(ws, fake):
    """Data written through the old release's API, the way the app writes it. The Claude Code
    agent runs the scripted agent in `fake` (its runtime is a stand-in, put in place later)."""
    n = setup_names(api("GET", "/api/setup"))
    # Before 2026.11.21 the key had a field of its own; from then on it is a line of the environment.
    conn = api("POST", f"/api/setup/{n['agents']}", {"kind": "claude", "name": "Claude", "auth": "apikey", "apiKey": "sk-ant-e2e",
                                                  "envText": f"ANTHROPIC_API_KEY=sk-ant-e2e\nFAKE_DIR={fake.dir}"})
    try:
        custom = api("POST", f"/api/setup/{n['agents']}", {"kind": "custom", "name": "Fake", "command": "python3 fake_acp.py"})
    except ApiError:
        custom = None  # releases from 2026.11.20 on run only Codex and Claude Code
    setup = api("GET", "/api/setup")
    roles = {r["id"]: r for r in setup[n["employees"]]}
    # The default roles under the ids this release gives them: the old ones until 2026.11.21.3.
    ids = {then: release_id(then, roles) for then in ("coordinator", "implementer", "reviewer")}
    for then, rid in ids.items():
        body = dict(roles[rid], **{n["agent"]: conn["id"]})
        if then == "coordinator":
            body["lead"] = True
        if then == "reviewer":
            body["prompt"] = "我自己写的质量要求：先跑全部测试。"
        api("POST", f"/api/setup/{n['employees']}", body)
    tester = api("POST", f"/api/setup/{n['employees']}", {"name": "测试员", "role": "旧定位", "desc": "写测试", n["agent"]: (custom or conn)["id"],
                                                         "prompt": "只写测试"})
    e = n["employee"]
    api("POST", f"/api/setup/{n['teams']}", {
        "name": "e2e", "path": ws, "lead": ids["coordinator"], n["sharedContext"]: "共享资料",
        "members": [{e: ids["coordinator"]}, {e: ids["implementer"]}, {e: ids["reviewer"]}, {e: tester["id"], n["clones"]: 2}],
    })
    # A second team of the same folder, which nothing was given to yet.
    api("POST", f"/api/setup/{n['teams']}", {
        "name": "e2e two", "path": ws, "lead": ids["coordinator"], n["sharedContext"]: "二队的共享资料",
        "members": [{e: ids["coordinator"]}, {e: ids["implementer"]}],
    })
    return conn, custom, tester, ids


def insert_old_run(home, version, ws, ids, of):
    """A delivered run of team `of` working in place, and one in a worktree of `ws`. Written in the shape of
    data version `version`: before version 10 a worktree has no record of the branch it started on,
    before version 81 the snapshot keeps its members under `team`, before 88 its team under `workspace`,
    and before 95 the columns `workdir` and `snapshot` are `cwd` and `config`."""
    key = "members" if version >= 81 else "team"
    team_key = "team" if version >= 88 else "workspace"
    workdir, snapshot = ("workdir", "snapshot") if version >= 95 else ("cwd", "config")
    team = [old_member("lead", "PMO", "claude", True, ids["coordinator"], version),
            old_member("implementer", "研发工程师", "claude", False, ids["implementer"], version)]
    head = subprocess.run(["git", "-C", ws, "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    worktree = {"repo": ws}
    if version >= 10:
        worktree["branch"] = subprocess.run(["git", "-C", ws, "branch", "--show-current"], capture_output=True, text=True,
                                            check=True).stdout.strip()
    db = sqlite3.connect(home_db(home))
    db.execute(
        f"INSERT INTO runs (id, goal, {workdir}, {snapshot}, status, created_at) VALUES ('run-old', '旧目标', '/tmp', ?, 'delivered', 1)",
        (json.dumps({key: team, "git": False, "baseRef": None, team_key: {"id": of, "name": "e2e"}, "goalImages": []}),),
    )
    db.execute(
        f"INSERT INTO runs (id, goal, {workdir}, {snapshot}, status, created_at) VALUES ('run-wt', '旧目标', '/tmp/wt', ?, 'delivered', 2)",
        (json.dumps({key: team, "git": True, "baseRef": head, team_key: {"id": of, "name": "e2e"}, "goalImages": [], "worktree": worktree}),),
    )
    db.commit()
    db.close()


def insert_unwritable_rows(home, version, teams):
    """What the inbox, the steward's follow-ups and the memories of `teams` list, which no route writes: an interrupted and
    a failed goal run (each an inbox entry, `<id>/interrupted` and `<id>/failed`, in the shape of
    data version `version` as `insert_old_run` writes them), and, in a release with a steward, two
    open follow-ups the steward would have noted (`fu-open`, `fu-done`). The follow-ups' columns are
    the ones every version has; `state`, from data version 104, takes its default. In a release
    whose memories are in the shape of data version 88 on, each team has one (`m-<team>`), noted by
    the lead in `run-old`. From data version 95 on, a run the person accepted (`run-acc`). The names of
    what was written."""
    workdir, snapshot = ("workdir", "snapshot") if version >= 95 else ("cwd", "config")
    db = sqlite3.connect(home_db(home))
    snap = db.execute(f"SELECT {snapshot} FROM runs WHERE id = 'run-old'").fetchone()[0]
    for id_, status in (("run-int", "interrupted"), ("run-fail", "failed")):
        db.execute(f"INSERT INTO runs (id, goal, {workdir}, {snapshot}, status, created_at) VALUES (?, '旧目标', '/tmp', ?, ?, 3)",
                   (id_, snap, status))
    written = {"runs"}
    # A run the person accepted, whose acceptance brought back what its delivery had held.
    if version >= 95 and {"record_id", "owner"} <= {row[1] for row in db.execute("PRAGMA table_info(events)")}:
        db.execute("INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('run-acc', '旧目标', '/tmp', ?, 'accepted', 4)", (snap,))
        # On its way it asked for an approval its lead had first and left to the person.
        returned = [] if version < RETURNS_REQUESTS else [
            ("approval.requested", "m1", "rm -rf build", {"key": "a1", "title": "rm -rf build", "firstAsked": {"name": "PMO"}}),
            ("question.returned", "janus", "审批转给你：PMO看过了，留给你决定", {"key": "a1", "why": "unanswered", "name": "PMO", "approval": True}),
            ("approval.granted", "user", "允许", {"key": "a1"})]
        for seq, (kind, actor, text, data) in enumerate(returned + [
                ("run.delivered", "janus", "交付", {"headline": "做完了", "summary": "做完了", "merge": {"state": "held", "note": "没有放进 main"}}),
                ("run.accepted", "user", "核对证据后验收通过", {"repo": "/tmp", "branch": "main", "commit": "0123456789", "result": "0123456789"})], 1):
            db.execute("INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('run-acc', ?, 4, ?, ?, ?, ?, 'run')",
                       (seq, kind, actor, text, json.dumps(data, ensure_ascii=False)))
        written.update({"accepted"} | ({"returned"} if returned else set()))
    if db.execute("SELECT 1 FROM sqlite_master WHERE name = 'steward_follow_ups'").fetchone():
        for id_, text in (("fu-open", "周五前回复王总的报价"), ("fu-done", "下周一交季度总结")):
            db.execute("INSERT INTO steward_follow_ups (id, text, created_at) VALUES (?, ?, ?)", (id_, text, int(time.time() * 1000)))
        written.add("follow-ups")
    if {"team", "record_id"} <= {row[1] for row in db.execute("PRAGMA table_info(memories)")}:
        for team in teams:
            db.execute("INSERT INTO memories (id, team, kind, title, hook, body, record_id, who, author, created_at, updated_at)"
                       " VALUES (?, ?, 'fact', ?, '部署时', '先停掉旧的服务。', 'run-old', 'lead', 'PMO', 5, 5)", ("m-" + team, team, f"{team} 的部署"))
        written.add("memories")
    db.commit()
    db.close()
    return written


def tried(what, method, path, body=None):
    """The old release's answer, or None when it has no such route or turns the request down
    (a release from before the feature): then `what` is not seeded from it, and not checked."""
    try:
        return api(method, path, body)
    except ApiError as e:
        say(f"  这个版本不写{what}（{method} {path} → {e.code}：{e.text.strip()[:120]}）")
        return None


def write_old_settings(team, lead, rows, folder):
    """Through the old release's API, what it supports of: the steward's settings (its library,
    its shell and the other runs' news turned off, `team` closed to it) and consent, code mode turned off, the library's automatic update off, an ignored and a snoozed inbox entry, the
    follow-up `fu-done` marked done (when `rows` has follow-ups), a chat with `lead`, another in
    `folder` and a Loop of `team` that waits for its schedule. What was written, by name."""
    seeded = {}
    steward = {"name": "小管", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "briefAt": "", "key": STEWARD_KEY,
               "library": False, "shell": False, "otherRuns": False}
    if tried("管家的设置", "PUT", "/api/steward/settings", steward) is not None and tried("管家的同意", "POST", "/api/steward/consent", {"agree": True}):
        seeded["steward"] = steward
    if tried("关掉管家在这个团队里派活", "PUT", "/api/steward/settings", {"teams": {team: "off"}}) is not None:
        seeded["stewardOff"] = team
    if tried("代码模式", "PUT", "/api/library/code-mode", {"enabled": False}) is not None:
        seeded["codeMode"] = False
    if tried("资源库的自动更新", "PUT", "/api/library/settings", {"autoUpdate": False}) is not None:
        seeded["autoUpdate"] = False
    marks = {"run-int/interrupted": {"ignored": True}, "run-fail/failed": {"snoozedUntil": SNOOZED_UNTIL}}
    if all(tried("收件箱的标记", "POST", "/api/inbox/marks", dict(m, key=k)) is not None for k, m in marks.items()):
        seeded["marks"] = marks
    # Ticked off as done: `state` from data version 104, `done` before it (each ignores the other).
    done = {"state": "done", "done": True}
    if "follow-ups" in rows and tried("跟进的状态", "PUT", "/api/steward/follow-ups/fu-done", done) is not None:
        seeded["followUps"] = {"fu-open": "open", "fu-done": "done"}
    chat = tried("对话", "POST", "/api/chats", {"employee": lead})
    if chat:
        seeded["chat"] = chat["id"]
    # A release whose chats cannot work in a folder of the person's has no such route.
    if tried("文件夹里的对话", "GET", "/api/chats/project?path=" + quote(folder)) and (there := tried("文件夹里的对话", "POST", "/api/chats", {"employee": lead, "project": folder})):
        seeded["folderChat"] = there["id"]
    loop = tried("值班", "POST", f"/api/teams/{team}/loops",
                 {"name": "早报", "prompt": "写早报", "schedule": {"cron": "0 9 * * *"}, "wakeNow": False})
    if loop:
        seeded["loop"] = {k: loop[k] for k in ("id", "name", "prompt", "schedule", "state")}
    return seeded


def check_teams(before, was, setup, ws):
    """Each old team is a preset with the same people, and the two teams' one folder is one
    project, which keeps the id of the team last used."""
    # A server before 2026.12.09.13 serves a member's employee as `role` (data version 86), their
    # clones as `slots` (82) and the shared context as `brief` (85).
    teams = {t["name"]: t for t in before[was["teams"]]}
    one, two = teams["e2e"], teams["e2e two"]
    seat = lambda m: dict({"employee": current_id(m[was["employee"]])}, **({"clones": m[was["clones"]]} if m.get(was["clones"], 1) > 1 else {}))  # noqa: E731
    stored = lambda kind, keys: {x["id"]: {k: x[k] for k in keys if k in x} for x in setup[kind]}  # noqa: E731
    presets = {f"p-{t['id']}": {"id": f"p-{t['id']}", "name": t["name"], "lead": {"employee": current_id(t["lead"])}, "seats": [seat(m) for m in t["members"]]}
               for t in (one, two)}
    got = stored("presets", ("id", "name", "lead", "seats"))
    check(got == presets, f"每个团队成为一个团队预设，名字、负责人、成员和分身数不变：{sorted(got)}" + ("" if got == presets else f"\n{got}\n{presets}"))
    # About you (data version 102) and reading the commits (117) were on unless turned off.
    want = {"id": one["id"], "name": "e2e", "path": one["path"], "who": {"agent": "claude"}, "sharedContext": "共享资料\n\n二队的共享资料",
            "aboutYou": True, "readCommits": True}
    project = stored("projects", want).get(one["id"])
    check(project == want and two["id"] not in {p["id"] for p in setup["projects"]},
          f"同一个文件夹的两个团队合成一个项目，用上次用的那个团队的 id，默认交给 Agent，共享资料接在一起：{project}")
    check([p["id"] for p in setup["projects"] if os.path.realpath(p["path"]) == os.path.realpath(ws)] == [one["id"]], "这个文件夹只有一个项目")


def check_records(project, rows, teams):
    """The old runs are the project's, and so are both teams' memories."""
    listed = {r["id"]: r for r in api("GET", f"/api/records?project={project}")["records"]}
    want = {"run-old", "run-wt", "run-int", "run-fail"}
    check(want <= set(listed) and {listed[r]["kind"] for r in want} == {"goal"}, f"旧任务都在这个项目下：{sorted(listed)}")
    snap = api("GET", "/api/runs/run-old")["run"]["snapshot"]
    check((snap["project"]["id"], snap["who"], snap["team"]["name"]) == (project, {"preset": f"p-{project}"}, "e2e"),
          f"旧任务记着项目、交给了哪个预设和队伍的名字（{snap['project']}，{snap['who']}）")
    if "accepted" in rows:
        run = api("GET", "/api/runs/run-acc")
        merged = [e for e in run["events"] if e["type"] == "run.merged"]
        check(run["run"]["status"] == "delivered" and len(merged) == 1 and merged[0]["data"]["branch"] == "main",
              f"验收过的任务升级后是已交付，验收时合并到哪里还在（{run['run']['status']}，{[e['type'] for e in run['events']]}）")
        check("run-acc" not in {e["run"] for e in api("GET", "/api/inbox")["pending"]}, "验收过的任务升级后不会又出现在收件箱里")
        if "returned" in rows:
            back = [e["data"].get("lead") for e in run["events"] if e["type"] == "question.returned"]
            check(back == [True], f"负责人没有答、转给用户的审批，升级后写明是负责人（{back}）")
    if "memories" in rows:
        kept = {m["id"]: m for m in api("GET", f"/api/projects/{project}/memories")["memories"]}
        check(set(kept) == {"m-" + t for t in teams} and all((m["body"], m["recordId"]) == ("先停掉旧的服务。", "run-old") for m in kept.values()),
              f"两个团队的记忆都成了这个项目的记忆，内容和来自哪个任务不变：{sorted(kept)}")


def check_steward_projects(home, closed, auto=None):
    """The steward works in every project, `closed` (one the old release had closed to it) too, and
    what it dispatches waits for the person in each but `auto`, the one the person had let it."""
    db = sqlite3.connect(home_db(home))
    row = json.loads(db.execute("SELECT data FROM configs WHERE kind = 'steward'").fetchone()[0])
    db.close()
    rows = {p["id"]: p for p in api("GET", "/api/steward")["projects"]["rows"]}
    check("projects" not in row and row["autoDispatch"] == ([auto] if auto else []) and rows and all(p["autoDispatch"] == (id_ == auto) for id_, p in rows.items()),
          f"「管家能不能动这个项目」的开关升级后没有了，「让管家直接开工」" + (f"只有打开过的 {auto} 开着" if auto else "每个项目都是关") + f"（{sorted(rows)}）")
    if closed:
        check(closed in rows and "on" not in rows[closed], f"关掉过的 {closed} 和别的项目一样，管家能在里面起草和推进")


def check_old_settings(home, seeded, lead, project, folder):
    """What `write_old_settings` wrote is there after the upgrade, with the same values."""
    say(f"  旧版本写了：{', '.join(seeded) or '（这些都没有）'}")
    if "steward" in seeded:
        want = seeded["steward"]
        view = api("GET", "/api/steward")
        s = view["setup"]
        check((s["name"], s["api"], s["baseUrl"], s["model"]) == (want["name"], want["api"], want["baseUrl"], want["model"])
              and s["consented"] and s["briefOn"] is False,
              f"管家的名字、模型、接口、同意和关着的每日简报升级后不变（{s['name']}，{s['model']}，同意于 {s['consented']}）")
        db = sqlite3.connect(home_db(home))
        row = json.loads(db.execute("SELECT data FROM configs WHERE kind = 'steward'").fetchone()[0])
        db.close()
        check(not {"library", "shell", "otherRuns"} & set(row) and "运行命令" in s["actsNote"],
              "关掉过的「使用资源库」「运行命令」「其他任务的动静」开关升级后没有了，设置里写明管家能做这些")
        check_steward_projects(home, seeded.get("stewardOff"))
        check(s["revisitAt"] == "03:00", f"夜里回看的时刻升级后是原来写死的 03:00（{s['revisitAt']}）")
        with open(os.path.join(home, "data", "secrets", "steward", "key.json")) as f:
            kept = json.load(f)["key"]
        check(s["keySet"] is True and kept == STEWARD_KEY and STEWARD_KEY not in json.dumps(view),
              "管家的密钥还在 data/secrets/steward/，接口只说填过、不返回它")
    if "codeMode" in seeded or "autoUpdate" in seeded:
        lib = api("GET", "/api/library")
        if "autoUpdate" in seeded:
            check(lib["autoUpdate"] is False, f"关掉的资源库自动更新升级后还是关的：{lib['autoUpdate']}")
        db = sqlite3.connect(home_db(home))
        left = db.execute("SELECT count(*) FROM configs WHERE kind = 'code_mode'").fetchone()[0]
        db.close()
        check("codeMode" not in lib and left == 0, "关掉过的代码模式升级后没有开关了，始终开着")
    if "marks" in seeded:
        db = sqlite3.connect(home_db(home))
        rows = sorted(db.execute("SELECT key, run, state, snoozed_until FROM inbox_marks WHERE run != 'run-acc'").fetchall())
        db.close()
        check(rows == [("run-fail/failed", "run-fail", "snoozed", SNOOZED_UNTIL), ("run-int/interrupted", "run-int", "ignored", None)],
              f"收件箱的标记二选一、写明所属的 Run：{rows}")
        inbox = api("GET", "/api/inbox")
        pending = {e["key"] for e in inbox["pending"]}
        later = {e["key"]: e.get("snoozedUntil") for e in inbox["later"]}
        check(later == {"run-fail/failed": SNOOZED_UNTIL} and not pending & set(seeded["marks"]),
              f"推迟的条目在「稍后」到原来的时间，忽略的不再列出（待处理 {sorted(pending)}，稍后 {later}）")
    if "followUps" in seeded:
        f = api("GET", "/api/steward")["followUps"]
        got = {x["id"]: x["state"] for x in f["open"] + f["settled"] if x["id"] in seeded["followUps"]}
        check(got == seeded["followUps"], f"管家的跟进升级后状态不变：{got}")
    if "chat" in seeded:
        loose = {r["id"]: r for r in api("GET", "/api/records?loose=1")["records"]}
        chat = loose.get(seeded["chat"]) or {}
        check(chat.get("kind") == "chat" and [p["id"] for p in chat["people"]] == [lead] and set(loose) == {seeded["chat"]},
              f"旧版本开的对话升级后是临时对话，和 {lead} 对话")
    if "folderChat" in seeded:
        there = [p for p in api("GET", "/api/setup")["projects"] if os.path.realpath(p["path"]) == os.path.realpath(folder)]
        check([(p["name"], p["who"]) for p in there] == [(os.path.basename(folder), {"agent": "claude"})],
              f"开过对话的文件夹成为项目，用文件夹的名字，默认交给 Agent（{[(p['name'], p['who']) for p in there]}）")
        listed = {p["id"]: [r["id"] for r in p["records"]] for p in api("GET", "/api/sidebar")["projects"]}
        check(bool(there) and listed.get(there[0]["id"]) == [seeded["folderChat"]], "文件夹里的对话在侧栏列在这个项目下")
    if "loop" in seeded:
        loops = {x["id"]: x for x in api("GET", "/api/loops")["loops"]}
        loop = loops.get(seeded["loop"]["id"]) or {}
        check({k: loop.get(k) for k in seeded["loop"]} == seeded["loop"], f"值班升级后名字、提示、时间表和状态不变：{loop.get('scheduleText')}")
        check(loop.get("project") == project and not {"by", "to"} & set(loop), f"值班归这个项目，由项目主控来做，不再记谁来做、交给谁（{sorted(loop)}）")


def write_session(fake):
    """A conversation in an agent's own folder, as Claude Code keeps it: made here, never the person's own."""
    folder = os.path.join(fake.dir, "sessions")
    os.makedirs(os.path.join(folder, "-work-shop"))
    lines = [{"type": "user", "cwd": "/work/shop", "timestamp": "2026-12-01T08:00:00.000Z", "message": {"role": "user", "content": "登录一直返回 401"}},
             {"type": "assistant", "cwd": "/work/shop", "timestamp": "2026-12-01T08:01:00.000Z",
              "message": {"role": "assistant", "content": [{"type": "text", "text": "服务器时钟快了五分钟"}]}}]
    with open(os.path.join(folder, "-work-shop", "s1.jsonl"), "w", encoding="utf-8") as f:
        f.writelines(json.dumps(x, ensure_ascii=False) + "\n" for x in lines)
    return folder


def check_told_of_sessions(home):
    """The steward read of the agents' sessions what the person said alone. Who agreed to that is told
    in its conversation, once, before a whole session is kept."""
    kept = os.path.join(home, "data", "steward", "sessions.db")
    told = lambda: [m["text"] for m in api("GET", "/api/steward?lang=zh")["messages"] if m["kind"] == "upgrade"]  # noqa: E731
    titles = lambda: [r["title"] for r in api("GET", "/api/steward/sessions?lang=zh&words=")["rows"]]  # noqa: E731
    check(not os.path.exists(kept) and told() == [], "升级后还没有存下整个会话，也还没到说的时候")
    api("POST", "/api/steward/collect")
    wait(titles, "存下信息源里的会话", 30)
    said = told()
    check(len(said) == 1 and "Agent 的回答和工具记录" in said[0] and titles() == ["登录一直返回 401"], f"开始存整个会话时，在管家的对话里说了一次：{said}")
    api("POST", "/api/steward/collect")
    check(told() == said, "再收一遍不重复说")


def write_projects(ws, fake, old_version):
    """Data of a release that has projects, written through its API the way the app writes it: an
    agent, an edited default digital employee and one of the person's own, two presets, a project
    (closed to the steward where the release has that switch, else dispatched to without asking), a
    chat in it and a loose one, a Loop, and the steward agreed to and reading an agent's sessions. How that release serves it (`projects_kept`), and what
    `check_steward_projects` is told of the project."""
    api("POST", "/api/setup/agents", {"id": "claude", "kind": "claude", "name": "Claude", "auth": "apikey",
                                      "envText": f"ANTHROPIC_API_KEY=sk-ant-e2e\nFAKE_DIR={fake.dir}"})
    employees = {e["id"]: e for e in api("GET", "/api/setup")["employees"]}
    api("POST", "/api/setup/employees", dict(employees["zhang-yiming"], agent="claude"))
    api("POST", "/api/setup/employees", dict(employees["lei-jun"], agent="claude", prompt="我自己写的质量要求：先跑全部测试。"))
    api("POST", "/api/setup/employees", {"id": "tester", "name": "测试员", "duty": "写测试", "agent": "claude", "prompt": "只写测试", "group": "我的"})
    lead = {"employee": "zhang-yiming"}
    api("POST", "/api/setup/presets", {"id": "p-e2e", "name": "e2e", "lead": lead, "seats": [lead, {"employee": "lei-jun"}, {"employee": release_id("product-manager", employees)}, {"employee": "tester", "clones": 2}]})
    api("POST", "/api/setup/presets", {"id": "p-agents", "name": "直接用 Agent", "lead": {"agent": "claude"}, "seats": [{"agent": "claude"}, {"employee": "tester"}]})
    api("POST", "/api/setup/projects", {"id": "e2e", "name": "e2e", "path": ws, "who": {"preset": "p-e2e"} if old_version < AGENT_WORK else {"agent": "claude"}, "sharedContext": "共享资料", "readCommits": False})
    for place in ({"project": "e2e"}, {}):
        api("POST", "/api/start", dict({"who": {"employee": "tester"}}, **place))
    closed = tried("关掉管家在这个项目里做事", "PUT", "/api/steward/settings", {"projects": {"e2e": False}}) is not None
    if not closed:
        api("PUT", "/api/steward/settings", {"autoDispatch": {"e2e": True}})
    if old_version >= HUB_WATCHES:
        hub = release_id("liaison", employees)
        api("POST", "/api/setup/employees", dict(employees[hub], agent="claude"))
        api("POST", "/api/start", {"who": {"employee": hub}, "project": "e2e"})
    for name, to in (("早报", {"preset": "p-e2e"}), (ONLY_TELLS, None)):
        who = {"by": lead, "to": to} if old_version < HUB_WATCHES else {}
        api("POST", "/api/projects/e2e/loops", {"name": name, "prompt": "写早报", "schedule": {"cron": "0 9 * * *"}, "wakeNow": False, **who})
    no_brief = {"briefAt": ""} if old_version < BRIEF_SWITCH else {"briefOn": False}
    api("PUT", "/api/steward/settings", dict({"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in"}, **no_brief))
    api("POST", "/api/steward/consent", {"agree": True})
    api("POST", "/api/steward/sources", {"kind": "sessions", "records": [{"of": "claude", "path": write_session(fake)}]})
    reads = api("GET", "/api/steward")["sources"]
    if len(reads) != 1:
        raise Failure(f"管家只读这里写的会话，不读用户自己的：{reads}")
    return projects_kept(), {"closed": "e2e" if closed else None, "auto": None if closed else "e2e"}


def projects_kept():
    """What of the person's own an upgrade leaves as it was, as the running service serves it."""
    setup = api("GET", "/api/setup")
    some = lambda rows, keys, ids=None: {x["id"]: {k: x.get(k) for k in keys} for x in rows if ids is None or x["id"] in ids}  # noqa: E731
    return {
        "数字员工": some(setup["employees"], ("name", "group", "prompt", "agent"), ("lei-jun", "tester")),
        "团队预设": some(setup["presets"], ("name", "lead", "seats")),
        "项目": some(setup["projects"], ("name", "path", "who", "sharedContext", "aboutYou", "readCommits")),
        "项目里的对话": some(api("GET", "/api/records?project=e2e")["records"], ("kind", "title")),
        "临时对话": some(api("GET", "/api/records?loose=1")["records"], ("kind", "title")),
        "值班": some(api("GET", "/api/loops")["loops"], ("project", "name", "prompt", "schedule")),
    }


def renamed_since(wrote, old_version):
    """What a release wrote, its default digital employees by the ids they have after upgrading, and
    its projects' work with the Agent there is."""
    text = json.dumps(wrote, ensure_ascii=False)
    for then in {**RENAMED, **PEOPLE}:
        text = text.replace(f'"employee": "{then}"', f'"employee": "{current_id(then)}"')
    # The title of a chat nobody named is worked out as it is shown, and once had spaces around a Chinese name.
    for name in ("测试员", "接口人"):
        text = text.replace(f'"title": "和 {name} 的新对话"', f'"title": "和{name}的新对话"')
    # Nobody named 接口人, 项目主控 since data version 173, whose chat goes by its name.
    text = text.replace("接口人的新对话", "项目主控的新对话")
    now = json.loads(text)
    if old_version < AGENT_WORK:
        for project in now["项目"].values():
            project["who"] = {"agent": "claude"}
    if old_version < HUB_WATCHES:
        for loop in now["值班"].values():
            # The packed home was written down with who watched and whom it handed to.
            loop.pop("by", None), loop.pop("to", None)
            if loop["name"] == ONLY_TELLS:
                loop["prompt"] += "\n\n只告诉我，不派活。"
    return now


def check_defaults(current_seeds):
    """The default digital employees the person never touched are this version's: name, duty,
    instructions and picture, and none is left under an id it had before."""
    employees = {e["id"]: e for e in api("GET", "/api/setup")["employees"]}
    check(set(current_seeds) <= set(employees) and not set(employees) & {**RENAMED, **PEOPLE}.keys(),
          f"默认数字员工都在现在的 id 上（{sorted(employees)}）")
    stale = [i for i, seed in current_seeds.items() if i not in ("zhang-yiming", "lei-jun")
             and (employees[i]["name"], employees[i]["duty"], employees[i]["prompt"]) != seed]
    check(not stale, f"没改过的默认数字员工换成当前的名字和文本{stale or ''}")
    old_picture = [i for i in current_seeds if employees[i]["avatar"] != employees[i]["seed"].get("avatar")]
    check(not old_picture, f"没换过头像的默认数字员工用当前版本的头像{old_picture or ''}")


def check_projects_upgrade(tag, home, new_bin, old_version, latest, wrote, steward, current_seeds, log):
    """The upgrade of a release that has projects keeps what `write_projects` wrote."""
    say(f"  {tag} 的数据版本是 {old_version}，已经有项目")
    check(all(wrote.values()), f"旧版本写了：{'、'.join(wrote)}")
    check_preview(home, new_bin, old_version, latest)
    new = Fresh(new_bin, home, log, env=QUIET)
    meta = new.start()
    try:
        check_upgraded(meta, home, old_version, latest)
        kept = projects_kept()
        check_defaults(current_seeds)
        for what, was in renamed_since(wrote, old_version).items():
            check(kept[what] == was, f"{what}升级后不变" + ("" if kept[what] == was else f"：\n{was}\n{kept[what]}"))
        check_steward_projects(home, **steward)
        if old_version < WHOLE_SESSIONS:
            check_told_of_sessions(home)
    finally:
        new.stop()
    check_settled(tag, os.path.dirname(home), home, new, new_bin, old_version, latest)


def check_work_under_way(tag, tmp, old_bin, new_bin):
    """A team's task a release began in a copy, stopped with the release in the middle of it, is done in
    that copy and merged as it was begun, though the folder has nothing uncommitted; the next one works in the folder."""
    home, log = os.path.join(tmp, "home-work-" + tag), os.path.join(tmp, f"janus-work-{tag}.log")
    stand_in_runtimes(home, sys.executable)
    old, new = Release(old_bin, home, log, env=QUIET), Fresh(new_bin, home, log, env=QUIET)
    old.start()
    ctx = Ctx(addr=old.addr, home=home, tmp=os.path.join(tmp, "work-" + tag))
    try:
        t = ctx.team("under-way", script={"T1": ["write:notes.md"], "T2": ["sh:more.md"]}, clean=True)
        under_way = t.run("升级时做到一半的事")
        under_way.orchestrate(subtask("T1", t.member("m1")))
        under_way.wait_event("subtask.succeeded", subtask="T1")
        copy = under_way.workdir()
    finally:
        old.stop()
    new.start()
    ctx.addr = new.addr
    try:
        same = under_way.workdir()
        t.fake.wait_call("lead resumed ")
        under_way.finish("做完了")
        merged = under_way.wait_event("run.merged")["data"]
        note = ctx.api("GET", f"{ctx.at(under_way.id)}/view?lang=zh")["page"]["git"]["from"]
        head = subprocess.run(["git", "-C", t.repo, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
        check(same == copy != t.repo and merged["commit"] == head and read_file(os.path.join(t.repo, "notes.md")) == "T1\n",
              "升级时做到一半的任务照旧在它的副本里做完，交付时合并回来")
        check(note.startswith("从分支 "), f"它的来源还按原来的写，不编一个原因（{note}）")
        t.fake.remove("lead-go")
        after = t.run("升级以后的事")
        after.orchestrate(subtask("T2", t.member("m1")))
        after.wait_event("subtask.succeeded", subtask="T2")
        check(after.wait_event("run.created")["data"]["place"] == {"why": "clean"} and os.path.realpath(after.workdir()) == os.path.realpath(t.repo),
              "升级以后开始的任务按新规则直接改文件夹")
    finally:
        new.stop()


def check_led_by_grok(tag, tmp, old_bin, new_bin):
    """What a release has of a team Grok leads: an employee marked to lead, a preset, a task it delivered and one under way."""
    home, log = os.path.join(tmp, "home-grok-" + tag), os.path.join(tmp, f"janus-grok-{tag}.log")
    stand_in_runtimes(home, sys.executable)
    old, new = Release(old_bin, home, log, env=QUIET), Fresh(new_bin, home, log, env=QUIET)
    old.start()
    ctx = Ctx(addr=old.addr, home=home, tmp=os.path.join(tmp, "grok-" + tag))
    try:
        t = ctx.team("led", lead="grok", script={"T1": ["write:notes.md"], "T2": ["sh:half.md,never"]})
        done = t.run("升级前由 Grok 带队交付的事")
        done.orchestrate(subtask("T1", t.member("m1")))
        done.wait_event("subtask.succeeded", subtask="T1")
        done.finish("做完了")
        t.fake.remove("lead-go")
        going = t.run("升级时由 Grok 带队做到一半的事")
        going.orchestrate(subtask("T2", t.member("m1")))
        half = wait(lambda: next((p for p in [os.path.join(going.workdir(), "half.md")] if os.path.exists(p)), None), "做到一半的文件", 60)
        before = ctx.api("GET", "/api/setup")
    finally:
        old.stop()
    boss = t.preset["lead"]["employee"]
    one = lambda rows, i: next(x for x in rows if x["id"] == i)  # noqa: E731
    was = one(before["employees"], boss)
    check(was["lead"] is True and {"employee": boss} in before["leads"], f"{tag} 里绑着 Grok 的数字员工能当负责人")
    new.start()
    ctx.addr = new.addr
    try:
        setup = ctx.api("GET", "/api/setup?lang=zh")
        now, preset = one(setup["employees"], boss), one(setup["presets"], t.preset["id"])
        kept = ("name", "duty", "prompt", "agent", "group", "model", "session")
        check(now["lead"] is False and {k: now.get(k) for k in kept} == {k: was.get(k) for k in kept}, "升级后只关掉它的「可以担任负责人」，别的不变")
        check(all(x not in setup["leads"] for x in ({"employee": boss}, {"agent": was["agent"]})), "能当负责人的名单里没有它，也没有 Grok")
        why = " ".join(x["text"] for x in preset["problems"])
        check((preset["lead"], preset["seats"]) == (t.preset["lead"], t.preset["seats"]) and "不能担任负责人，可以换成 Codex 或 Claude Code" in why,
              f"由它带队的预设人都还在，写明要换成谁（{why}）")
        stopped = wait(lambda: next((e for e in going.events() if e["type"] == "run.interrupted"), None), "做到一半的任务停下", 60)
        time.sleep(3)  # Long enough for one that goes on by itself to be at it.
        check(not going.has("run.recovered") and going.status() == "interrupted" and os.path.exists(half),
              f"由它带队、做到一半的任务停下，没有自己接着跑，改过的文件还在（{stopped['text']}）")
        code, text = ctx.api_error("POST", f"{ctx.at(going.id)}/actions", {"type": "message", "member": "lead", "text": "接着做"})
        check(code == 400 and "Grok 不能再担任负责人" in text and text.strip("。").endswith("用 Codex 或 Claude Code 当负责人重新发起"), f"让它接着做被拒绝，写明为什么和怎么办（{code} {text}）")
        asks = json.dumps(ctx.api("GET", "/api/inbox?lang=zh"), ensure_ascii=False)
        check("负责人要换人，不能接着做" in asks, "收件箱里写着这个任务不能接着做")
        review = ctx.api("GET", f"{ctx.at(done.id)}/view?lang=zh")["review"]
        check(done.status() == "delivered" and review["stage"] == "delivered" and not done.has("lead.failed"), "由它交付的任务照常能看")
    finally:
        new.stop()


# ---- a release's home in one file, for a system that release does not run on

# What a packed home leaves out: what every start or install makes again, the token of the machine, the pictures of the digital
# employees, which are large and which no migration reads, and the search index, which was empty.
NOT_PACKED = ("cache", "tmp", "data/secrets/local-token", "logs/janus.log", "janus.pid", "data/janus.db", "data/janus.db-wal", "data/janus.db-shm")


PACKED = os.path.join(ROOT, "backend", "testdata", "upgrade", "v152.json")


def with_paths(value, change):
    """`value` with `change` done to every text in it, also in JSON kept as text."""
    if isinstance(value, dict):
        return {change(k): with_paths(v, change) for k, v in value.items()}
    if isinstance(value, list):
        return [with_paths(v, change) for v in value]
    if not isinstance(value, str):
        return value
    if value[:1] in "[{" and value:
        try:
            inner = json.loads(value)
        except ValueError:
            return change(value)
        return json.dumps(with_paths(inner, change), ensure_ascii=False, separators=(",", ":"))
    return change(value)


def pack(tag, tmp, path):
    """Write at `path` the home that release `tag` leaves after `write_projects`, as text: its database's
    tables and rows and its files, the folders it names as `{home}`, `{ws}` and `{fake}`."""
    old_bin, _ = build_old(tag, tmp)
    home, ws = os.path.join(tmp, "home"), git_repo(os.path.join(tmp, "ws"))
    fake = Fake(os.path.join(tmp, "fake"))
    old = Release(old_bin, home, os.path.join(tmp, "janus.log"), env=QUIET)
    old.start()
    try:
        stand_in_runtimes(home, sys.executable)
        wrote, steward = write_projects(ws, fake, db_version(home))
    finally:
        old.stop()
    # The real path first: on macOS the other is a part of it.
    names = [(f(p), name) for p, name in ((home, "{home}"), (ws, "{ws}"), (fake.dir, "{fake}")) for f in (os.path.realpath, str)]

    def named(text):
        for real, name in names:
            text = text.replace(real, name)
        return text
    files, folders = {}, []
    for folder, under, inside in os.walk(home):
        rel = os.path.relpath(folder, home)
        if not under and not inside and not rel.startswith(("cache", "tmp")):
            folders.append(rel)
        for name in inside:
            whole = os.path.join(folder, name)
            rel = os.path.relpath(whole, home)
            if not os.path.islink(whole) and not name.endswith(".png") and not any(rel == x or rel.startswith(x + "/") for x in NOT_PACKED):
                files[rel] = with_paths(read_file(whole), named)
    db = sqlite3.connect(home_db(home))
    made = db.execute("SELECT name, type, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid").fetchall()
    index = [name for name, _, sql in made if sql.upper().startswith("CREATE VIRTUAL TABLE")]
    made = [row for row in made if not any(row[0].startswith(i + "_") for i in index)]
    rows = {name: [[named_cell(x, named) for x in row] for row in db.execute(f'SELECT * FROM "{name}"')]
            for name, type_, _ in made if type_ == "table" and name not in index}
    packed = {"release": tag, "dataVersion": db_version(home), "wrote": with_paths(wrote, named), "steward": steward,
              "files": files, "folders": sorted(folders), "schema": [sql for _, _, sql in made], "rows": {name: r for name, r in rows.items() if r}}
    db.close()
    with open(path, "w", encoding="utf-8") as f:
        json.dump(packed, f, ensure_ascii=False, indent=1)
        f.write("\n")
    say(f"已写出 {tag} 的 Janus home：{path}")


def named_cell(cell, named):
    if isinstance(cell, bytes):
        raise Failure("数据库里有二进制的值，打包的格式放不下")
    return with_paths(cell, named)


def unpack(packed, home, ws, fake):
    """The home `pack` wrote, at `home`, naming the folders `ws` and `fake`; what the release wrote."""
    places = {"{home}": home, "{ws}": ws, "{fake}": fake}

    def placed(text):
        for name, place in places.items():
            # A text that is a path is written as this system writes it.
            text = os.path.normpath(text.replace(name, place)) if text.startswith(name) and "\n" not in text else text.replace(name, place)
        return text
    for rel, text in packed["files"].items():
        at = os.path.join(home, *rel.split("/"))
        os.makedirs(os.path.dirname(at), exist_ok=True)
        with open(at, "w", encoding="utf-8") as f:
            f.write(with_paths(text, placed))
    for rel in packed["folders"]:
        os.makedirs(os.path.join(home, *rel.split("/")), exist_ok=True)
    db = sqlite3.connect(os.path.join(home, "data", "janus.db"))
    for sql in packed["schema"]:
        db.execute(sql)
    for table, rows in packed["rows"].items():
        for row in rows:
            db.execute(f'INSERT INTO "{table}" VALUES ({",".join("?" * len(row))})', [with_paths(x, placed) for x in row])
    db.execute(f"PRAGMA user_version = {packed['dataVersion']}")
    db.commit()
    db.close()
    return with_paths(packed["wrote"], placed)


def upgrade_packed(path, tmp, new_bin, latest, current_seeds):
    """Upgrade the home packed at `path`, whose repository and agent are made anew, and go on working in it."""
    with open(path, encoding="utf-8") as f:
        packed = json.load(f)
    tag, home = packed["release"], os.path.join(tmp, "home")
    say(f"\n== 从 {tag} 升级（打包好的 Janus home）")
    os.makedirs(tmp)
    ws, fake = git_repo(os.path.join(tmp, "ws")), Fake(os.path.join(tmp, "fake"))
    wrote = unpack(packed, home, ws, fake.dir)
    write_session(fake)
    check(packed["dataVersion"] < latest, f"打包的数据版本 {packed['dataVersion']} 比现在的 {latest} 旧，真的要升级")
    stand_in_runtimes(home, sys.executable)
    log = os.path.join(tmp, "janus.log")
    check_projects_upgrade(tag, home, new_bin, packed["dataVersion"], latest, wrote, packed["steward"], current_seeds, log)
    new = Fresh(new_bin, home, log, env=QUIET)
    new.start()
    try:
        chat = next(iter(wrote["临时对话"]))
        api("POST", f"/api/solos/{chat}/actions", {"type": "message", "member": "lead", "text": "升级后还在吗"})
        said = lambda: any("回复：升级后还在吗" in e["text"] for e in api("GET", f"/api/solos/{chat}")["events"] if e["type"] == "member.message")  # noqa: E731
        check(wait(said, "升级前开的对话回复"), "升级前开的对话，升级后接着聊，Agent 有回复")
    finally:
        new.stop()


def dump_fixture(home, ws, path):
    db = sqlite3.connect(home_db(home))
    lines = ["-- Data written by an old release (data version 0), for the upgrade tests. Made by",
             "-- backend/e2e/upgrade.py --dump-fixture; paths point nowhere on purpose."]
    for kind, id_, data in db.execute("SELECT kind, id, data FROM configs ORDER BY kind, id"):
        for real, fake in ((home, "/tmp/janus-fixture/home"), (os.path.realpath(ws), "/tmp/janus-fixture/ws"), (ws, "/tmp/janus-fixture/ws")):
            data = data.replace(real, fake)
        lines.append("INSERT INTO configs (kind, id, data, updated_at) VALUES ({}, {}, {}, 1);".format(*(sql_text(x) for x in (kind, id_, data))))
    for id_, goal, cwd, config, status in db.execute("SELECT id, goal, cwd, config, status FROM runs ORDER BY id"):
        lines.append("INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES ({}, {}, {}, {}, {}, 1);".format(*(sql_text(x) for x in (id_, goal, cwd, config, status))))
    db.close()
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    say(f"已写出样本数据：{path}")


def sql_text(s):
    return "'" + str(s).replace("'", "''") + "'"


def db_version(home):
    db = sqlite3.connect(home_db(home))
    v = db.execute("PRAGMA user_version").fetchone()[0]
    db.close()
    return v


def backups(home):
    d = os.path.join(home, "backups")
    return sorted(os.listdir(d)) if os.path.isdir(d) else []


def upgrade_from(tag, tmp, new_bin, latest, current_seeds, dump):
    say(f"\n== 从 {tag} 升级")
    old_bin, old_seeds = build_old(tag, tmp)
    # Compared by the ids the digital employees have after upgrading.
    old_seeds = {current_id(k): v for k, v in old_seeds.items()}
    home, ws = os.path.join(tmp, "home-" + tag), os.path.join(tmp, "ws-" + tag)
    folder = os.path.join(tmp, "notes-" + tag)  # A folder a chat works in, no team's.
    os.makedirs(ws)
    os.makedirs(folder)
    run(["git", "init", "-q", ws])
    run(["git", "-C", ws, "-c", "user.name=e2e", "-c", "user.email=e2e@e2e", "commit", "-q", "--allow-empty", "-m", "init"])
    log = os.path.join(tmp, f"janus-{tag}.log")
    fake = Fake(os.path.join(tmp, "fake-" + tag))
    old = Release(old_bin, home, log, env=QUIET)
    old.start()
    try:
        projects = "projects" in api("GET", "/api/setup")
        if projects:
            stand_in_runtimes(home, sys.executable)
            wrote, steward = write_projects(ws, fake, db_version(home))
        else:
            conn, custom, tester, ids = write_old_data(ws, fake)
        before = api("GET", "/api/setup")
    finally:
        old.stop()
    old_version = db_version(home)
    if projects:
        check_projects_upgrade(tag, home, new_bin, old_version, latest, wrote, steward, current_seeds, log)
        if old_version < IN_FOLDER:
            check_work_under_way(tag, tmp, old_bin, new_bin)
        if old_version < NOT_GROK:
            check_led_by_grok(tag, tmp, old_bin, new_bin)
        return
    was = setup_names(before)
    teams = {t["name"]: t["id"] for t in before[was["teams"]]}
    insert_old_run(home, old_version, ws, ids, teams["e2e"])
    upgrades = old_version < latest
    say(f"  {tag} 的数据版本是 {old_version}" + ("" if upgrades else "，已是最新，没有要升级的"))
    if dump:
        dump_fixture(home, ws, dump)
    # The rest needs what the routes cannot write in place first (the runs the inbox lists, the
    # steward's follow-ups) and, for a chat, a runtime: the stand-in, where this release's layout
    # keeps runtimes (an older layout has none there, and its chat is not seeded).
    rows = insert_unwritable_rows(home, old_version, list(teams.values()))
    stand_in_runtimes(home, sys.executable)
    old.start()
    try:
        seeded = write_old_settings(teams["e2e"], ids["coordinator"], rows, folder)
    finally:
        old.stop()

    check_preview(home, new_bin, old_version, latest)
    new = Fresh(new_bin, home, log, env=QUIET)
    meta = new.start()
    try:
        check_upgraded(meta, home, old_version, latest)
        setup = api("GET", "/api/setup")
        claude = next(c for c in setup["agents"] if c["id"] == "claude")
        check(claude["auth"] == "apikey" and "ANTHROPIC_API_KEY" in claude["env"] and claude["env"]["ANTHROPIC_API_KEY"] is None,
              "旧 Claude API Key 升级为已保存的私有环境变量")
        with open(os.path.join(home, "data", "secrets", "agents", "claude.json")) as f:
            check(json.load(f)["apiKey"] == "sk-ant-e2e", "升级保留原来的 Claude 密钥，移到 data/secrets/")
        check(not foreign(home) and os.path.exists(os.path.join(home, "data", "janus.db")),
              f"Janus home 按类别整理：顶层只有布局声明过的名字（{sorted(os.listdir(home))}）")
        check(os.path.isdir(os.path.join(home, "data", "agents", "claude", "config")), "Agent 的配置目录移到 data/agents/<id>/config/")
        employees = {r["id"]: r for r in setup["employees"]}
        check(all("role" not in r for r in setup["employees"]), "数字员工不再带「定位」字段")
        for then in ("coordinator", "researcher", "implementer"):
            check(then not in employees, f"默认数字员工 {then} 现在是 {current_id(then)}")
        for rid in ("zhang-yiming", "li-yanhong", "ma-huateng", "qiu-bojun"):
            r = employees[rid]
            check((r["name"], r["duty"], r["prompt"]) == current_seeds[rid] and "seedUpdates" not in r,
                  f"没改过的默认数字员工 {rid} 换成当前的名字和文本" + ("" if old_seeds[rid] != current_seeds[rid] else "（这个版本的默认文本没变）"))
            check(r.get("seed", {}).get("id") == rid, f"{rid} 记录了来源")
        friend = employees.get("friend") or {}
        check(friend.get("name") == "老友" and friend.get("seed", {}).get("id") == "friend"
              and (friend.get("duty"), friend.get("prompt")) == current_seeds["friend"][1:], "升级后有默认的数字员工「老友」，文本是当前版本的")
        check(all(employees[r].get("avatar") for r in current_seeds), "升级后每位默认数字员工都有默认头像")
        recruiter = employees.get("recruiter") or {}
        check(recruiter.get("seed", {}).get("id") == "recruiter" and (recruiter.get("duty"), recruiter.get("prompt")) == current_seeds["recruiter"][1:],
              "升级后有默认的数字员工「招聘顾问」，文本是当前版本的")
        groups = {rid: employees[rid].get("group") for rid in ("zhang-yiming", "lei-jun", "friend", "recruiter", "project-hub", tester["id"])}
        check(groups == {"zhang-yiming": "产品研发", "lei-jun": "产品研发", "friend": "对话", "recruiter": "对话", "project-hub": "对话", tester["id"]: ""},
              f"升级后默认数字员工只在「产品研发」和「对话」两个组，自己建的不分组（{groups}）")
        # The general digital employee left the defaults: gone when nothing used it, else the person's own.
        general = employees.get("generalist")
        used = any(s.get("employee") == "generalist" for p in setup["presets"] for s in p["seats"] + [p["lead"]])
        check(general is None and not used or general is not None and "seed" not in general and general.get("group") != "通用",
              f"通用数字员工不再是默认：没人用就删掉，团队在用的留给用户（{'保留' if general else '删除'}，团队{'在用' if used else '没用'}）")
        switched = [rid for rid, r in employees.items() if {"hires", "proposeEmployees", "canDispatch"} & set(r)]
        check(not switched, f"升级后没有人再带「可以提议」「可以派活」的开关（{switched}）")
        check((employees.get("project-hub") or {}).get("seed", {}).get("id") == "project-hub", "升级后有项目主控，派活归它")
        rv = employees["lei-jun"]
        check(rv["prompt"] == "我自己写的质量要求：先跑全部测试。", "改过指令的 reviewer 保留用户的文本")
        check(rv["duty"] == current_seeds["lei-jun"][1], "reviewer 没改过的职责换成当前默认文本")
        # Data from before data version 2 does not say which default an edited field started from,
        # so the current default is offered once; later, only a changed default is offered.
        if old_seeds["lei-jun"][2] != current_seeds["lei-jun"][2] or old_version < 2:
            check(rv.get("seedUpdates", {}).get("prompt") == current_seeds["lei-jun"][2], "reviewer 提示有新版默认指令")
        else:
            check("seedUpdates" not in rv, "默认指令没有新版本时 reviewer 不提示")
        t = employees[tester["id"]]
        b = dict({r["id"]: r for r in before[was["employees"]]}[tester["id"]])
        # Data version 96 named the duty and proposing employees as the screens do; 145 dropped the color and the
        # initials, and the service says the `hue` instead.
        if "desc" in b:
            b["duty"] = b.pop("desc")
        # Version 1 dropped `role`, version 9 may unbind a custom-command agent, version 11 dropped
        # `resources`, version 16 added `avatar` (empty, given a default face at the start), version 25 `group` and version
        # 27 `hires` (`proposeEmployees` from 96, gone with `canDispatch` in 164; both checked above), and version 90 named the bound agent
        # `agent` (it was `connection`; checked below). `unavailable`, `permLabel`, `setupLine`,
        # `leadChoice` (an older service's `canLead`), `memberChoice`, `displayInit` (`displayInitials`
        # from 96), `line`, `modelLine`, `usage`, `presets`, `spare` and `inUse` are not stored: the
        # service says why the employee cannot run now, whether a team can take it in and which do, how
        # much it is used and what keeps it from being deleted, and writes its lines. `archived` came with projects: nobody is.
        changed = ("role", "connection", "agent", "resources", "avatar", "group", "hires", "proposeEmployees", "canDispatch", "unavailable", "permLabel",
                   "setupLine", "canLead", "leadChoice", "memberChoice", "displayInit", "displayInitials", "line", "modelLine", "usage", "presets", "init",
                   "spare", "inUse", "archived", "otherName", "color", "initials", "hue")
        differ = {k: (b.get(k), t.get(k)) for k in {**b, **t} if k not in changed and b.get(k) != t.get(k)}
        check(not differ, f"自定义数字员工除「定位」、选的资源和绑定的 Agent 外不变{differ or ''}")
        check("hue" in t and not any(k in r for r in setup["employees"] for k in ("color", "initials", "displayInitials")),
              "数字员工不再带颜色和头像字，颜色由服务从头像推出")
        check("resources" not in t and t.get("avatar") and t.get("archived") is False, "数字员工不再带选的资源，分到一张默认头像，没有归档")
        agents = {c["id"]: c for c in setup["agents"]}
        if custom:
            check(t["agent"] == "", "绑定「自定义命令」Agent 的数字员工改为没有绑定 Agent")
            check(agents[conn["id"]]["name"] == "Claude" and custom["id"] not in agents, "Claude Code Agent 不变，「自定义命令」的 Agent 已删除")
        else:
            check(t["agent"] == conn["id"] and agents[conn["id"]]["name"] == "Claude", "数字员工和绑定的 Claude Code Agent 不变")
        check_teams(before, was, setup, ws)
        check_records(teams["e2e"], rows, teams.values())
        db = sqlite3.connect(home_db(home))
        members = json.loads(db.execute("SELECT snapshot FROM runs WHERE id = 'run-old'").fetchone()[0])["members"]
        worktree = json.loads(db.execute("SELECT snapshot FROM runs WHERE id = 'run-wt'").fetchone()[0])["worktree"]
        db.close()
        branch = subprocess.run(["git", "-C", ws, "branch", "--show-current"], capture_output=True, text=True).stdout.strip()
        check(worktree == {"repo": ws, "branch": branch}, f"worktree 中的旧 Run 记下验收时合并回的分支 {branch}：{worktree}")
        check(all(k not in m for m in members for k in ("role", "model_label", "color", "initials")) and members[0]["employee"] == "zhang-yiming",
              "Run 快照的成员去掉了定位、模型标签、颜色和头像字，其余不变")
        made = [m.get("employeeVersion", "缺") for m in members]
        check(made == ([1, 1] if old_version >= 120 else [None, None]),
              f"Run 快照的成员记下数字员工的版本，有员工历史之前的记为空（{made}）")
        check_old_settings(home, seeded, current_id(ids["coordinator"]), teams["e2e"], folder)
        kept = api("POST", "/api/employees/lei-jun/seed", {"field": "prompt", "adopt": False})
        check(kept["prompt"] == rv["prompt"] and "seedUpdates" not in {r["id"]: r for r in api("GET", "/api/setup")["employees"]}["lei-jun"],
              "选择「保留我的」后不再提示")
    finally:
        new.stop()

    check_settled(tag, tmp, home, new, new_bin, old_version, latest)


def check_preview(home, new_bin, old_version, latest):
    """`janus migrate --dry-run` says what would be upgraded, and changes nothing."""
    preview = subprocess.run([new_bin, "migrate", "--dry-run"], env=dict(os.environ, JANUS_HOME=home), capture_output=True, text=True)
    expect = f"数据版本 {old_version} → {latest}" if old_version < latest else "已是最新"
    check(preview.returncode == 0 and expect in preview.stdout and "所有数据都符合" in preview.stdout,
          f"migrate --dry-run 预览（{expect}）且没有遗留问题：{preview.stdout.strip() or preview.stderr.strip()}")
    check(db_version(home) == old_version and not backups(home), "预览没有改动数据")


def check_upgraded(meta, home, old_version, latest):
    """The first start on the old data, which said `meta`, brought it to `latest` and backed it up."""
    check(meta.get("dataVersion") == latest, f"数据版本升到 {latest}（实际 {meta.get('dataVersion')}）")
    if old_version < latest:
        check(len(backups(home)) == 1 and backups(home)[0].startswith(f"janus-v{old_version}-"), f"升级前做了备份：{backups(home)}")
        if old_version < 159:
            with contextlib.closing(sqlite3.connect(f"{Path(home_db(home)).as_uri()}?mode=ro", uri=True)) as db:
                shown = db.execute("SELECT data FROM configs WHERE kind = 'get_started'").fetchall()
            check([json.loads(d)["shown"] for d, in shown] == ["closed"], f"用过的人升级后，看不到「开始使用」清单：{shown}")
    else:
        check(not backups(home), "没有要升级的数据时不备份")
    check("README.md" in os.listdir(home) and not foreign(home), f"Janus home 顶层有说明，没有别的（{sorted(os.listdir(home))}）")


def check_settled(tag, tmp, home, new, new_bin, old_version, latest):
    """Nothing is left to upgrade, a second start takes no backup, and newer data is refused."""
    after = subprocess.run([new_bin, "migrate", "--dry-run"], env=dict(os.environ, JANUS_HOME=home), capture_output=True, text=True)
    check("已是最新" in after.stdout and "所有数据都符合" in after.stdout, f"升级后 migrate --dry-run 没有遗留问题：{after.stdout.strip()}")
    meta = new.start()
    new.stop()
    check(meta.get("dataVersion") == latest and len(backups(home)) == (1 if old_version < latest else 0), "再次启动不重复升级、不再备份")

    newer = os.path.join(tmp, "home-newer-" + tag)
    shutil.copytree(home, newer, ignore=shutil.ignore_patterns("janus.pid"))
    db = sqlite3.connect(home_db(newer))
    db.execute(f"PRAGMA user_version = {latest + 1}")
    db.commit()
    db.close()
    refused = subprocess.run([new_bin], env=dict(os.environ, JANUS_HOME=newer, JANUS_ADDR=free_addr()), capture_output=True, text=True, timeout=30)
    check(refused.returncode != 0 and "更新的 Janus" in (refused.stdout + refused.stderr), "拒绝打开更新版本的数据")


def newest_tags():
    """The three newest releases. With as many candidates since, the newest stable one takes the place
    of the third: it is what most people upgrade from."""
    tags = subprocess.run(["git", "-C", ROOT, "tag", "--list", "v*", "--sort=-creatordate"], capture_output=True, text=True, check=True).stdout.split()
    stable = next((t for t in tags if "-rc." not in t), None)
    return tags[:3] if stable is None or stable in tags[:3] else tags[:2] + [stable]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--from", dest="tags", action="append", help="release tag to upgrade from (repeatable)")
    p.add_argument("--keep", action="store_true", help="keep the temporary directory")
    p.add_argument("--pack", metavar="FILE", help="write the home the release given with --from leaves to this file, and test nothing")
    p.add_argument("--packed", metavar="FILE", help="upgrade the home packed in this file alone, building no release")
    p.add_argument("--dump-fixture", help="write the oldest tag's pre-upgrade data as SQL to this path")
    a = p.parse_args()
    machine_lock(" ".join(["just e2e-upgrade"] + sys.argv[1:]))
    lower_priority()
    tags = [] if a.packed else a.tags or newest_tags()
    tmp = tempfile.mkdtemp(prefix="janus-upgrade-e2e-")
    say(f"临时目录：{tmp}")
    try:
        if a.pack:
            return pack(tags[0], tmp, a.pack)
        say("构建当前版本的服务…")
        new_bin = build_server()
        shape = json.loads(subprocess.run([new_bin, "migrate", "--shape"], capture_output=True, text=True, check=True).stdout)
        current_seeds = seeds_in(os.path.join(ROOT, "backend"))
        if a.packed or not a.tags:
            upgrade_packed(a.packed or PACKED, os.path.join(tmp, "packed"), new_bin, shape["dataVersion"], current_seeds)
        oldest = min(tags, default=None)
        for tag in tags:
            upgrade_from(tag, tmp, new_bin, shape["dataVersion"], current_seeds, a.dump_fixture if tag == oldest else None)
    finally:
        if a.keep:
            say(f"保留了临时目录：{tmp}")
        else:
            shutil.rmtree(tmp, ignore_errors=True)
    failed = [what for ok, what in check.items if not ok]
    say("\n升级端到端测试：" + ("全部通过" if not failed else f"{len(failed)} 项失败"))
    for f in failed:
        say("  ✗ " + f)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
