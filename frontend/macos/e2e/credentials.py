# @project-doc docs/decisions/20261223-e2e_in_vm.md#real_agents
"""What the scenarios with a real model take into the virtual machine: a Janus home made of the one
record and the one credential each of them reads (`scenario(takes=…)`), nothing else of the person's
own home. It is made in memory and goes in as `vm.Given`."""

import json
import os
import sqlite3
import tempfile

from lib import Failure
import vm
from scenarios.real import DERIVED, agent_secrets, person_agents
from scenarios.real_steward_wiki import person_model


def _strings(value):
    """Every text in a JSON value, the names of its fields aside."""
    if isinstance(value, dict):
        value = list(value.values())
    if isinstance(value, list):
        return [s for v in value for s in _strings(v)]
    return [value] if isinstance(value, str) else []


def _claude(home):
    """The person's Claude Code agent with an API key or a long-lived token. Never a sign-in: its
    refresh token is replaced when it is used, so the copy in the machine could sign out the
    person's own."""
    cfg = next((a for a in person_agents(home, "claude") if a.get("auth") in ("apikey", "oauth")), None)
    if not cfg:
        raise Failure(f"{home} 里的 Claude Code 用的是登录的账号，不放进虚拟机：在那里刷新登录，可能让这台 Mac 上的失效。"
                      "用 --real-from 指定一个填了 API Key 或长期令牌的 Janus home，或者加 --this-mac 在本机跑")
    # Without the path of a program of the person's own: it is not in the machine.
    record = {k: v for k, v in cfg.items() if k in ("env", "status") or k not in DERIVED | {"bin", "commandPath"}}
    path = agent_secrets(home, cfg["id"])
    if not path:
        return ("agent", cfg["id"], record), {}, []
    with open(path) as f:
        secrets = json.load(f)
    return ("agent", cfg["id"], record), {f"data/secrets/agents/{cfg['id']}.json": secrets}, _strings(secrets)


def _steward(home):
    """The model the person set for their steward, and its key."""
    model = person_model(home)
    record = {k: model[k] for k in ("api", "baseUrl", "model", "thinking")}
    return ("steward", "app", record), {"data/secrets/steward/key.json": {"key": model["key"]}}, [model["key"]]


TAKES = {"claude": _claude, "steward": _steward}


def pack(chosen, home):
    """(what the scenarios `chosen` take from the Janus home `home`, None when that is nothing;
    {scenario: why it cannot run in the machine})."""
    found, refused, left = {}, {}, []
    for s in chosen:
        try:
            for name in s.takes:
                if name not in found:
                    found[name] = TAKES[name](home)
        except (Failure, OSError, ValueError, sqlite3.Error) as e:
            # Not what a broken file holds: a parser's own words may quote it.
            refused[s.name] = str(e) if isinstance(e, Failure) else f"读不出 {home} 里的设置（{type(e).__name__}）"
        else:
            if s.takes:
                left += [f"{s.name}/home/data/{part}" for part in ("agents", "secrets")]
    if not found:
        return None, refused
    files = {path: json.dumps(value).encode() for _, held, _ in found.values() for path, value in held.items()}
    files["data/janus.db"] = _database([record for record, _, _ in found.values()])
    return vm.Given(files, [s for _, _, secrets in found.values() for s in secrets], left), refused


def _database(records):
    """A database with these `configs` rows, as the scenarios read the person's. The credentials are
    not in it."""
    with tempfile.TemporaryDirectory(prefix="janus-e2e-given-") as tmp:
        path = os.path.join(tmp, "janus.db")
        db = sqlite3.connect(path)
        db.execute("CREATE TABLE configs (kind TEXT, id TEXT, data TEXT)")
        db.executemany("INSERT INTO configs VALUES (?, ?, ?)", [(k, i, json.dumps(d)) for k, i, d in records])
        db.commit()
        db.close()
        with open(path, "rb") as f:
            return f.read()
