"""What the stand-in agent (fake_acp.py) remembers of each session, with a `rewind` file in FAKE_DIR, and how it forgets
its last prompts, as each kind does: Claude Code and Codex take `_session/rewind` to the cursor they gave for the prompt,
Grok `_x.ai/rewind/*` to one of its points, Antigravity a `session/fork` after the turn before.

Before a prompt is answered "remembers <session> <JSON list>" is logged: the prompts its model gets, this one last. They
stay with the session in FAKE_DIR/remembered.json, for the process that loads it next; loading repeats them to the client.
Kept as the real ones do: the first prompt of a session has no cursor.

The `rewind` file may hold JSON: {"late": <n>} fails the next <n> requests to forget as an agent still putting a stopped
turn away does, {"refuse": "<reason>"} turns them all down, {"exit": true} ends the process at one. With {"begins": true} a session
that is closed has just begun a turn by itself, of which nothing more is said (Claude Code 0.120.1)."""
import json
import os
import time
from datetime import datetime, timezone


def path(here, name):
    return os.path.join(here.DIR, name)


def on(here):
    return os.path.exists(path(here, "rewind"))


def asked_for(here):
    return json.loads(open(path(here, "rewind")).read() or "{}")


def remembered(here):
    try:
        return json.load(open(path(here, "remembered.json"), encoding="utf-8"))
    except FileNotFoundError:
        return {}


def keep(here, sid, turns):
    whole = dict(remembered(here), **{sid: turns})
    with open(path(here, "remembered.json"), "w", encoding="utf-8") as f:
        json.dump(whole, f, ensure_ascii=False)


def declare(here, res):
    """The answer to `initialize`, saying what it can. Grok says nothing of it."""
    if not on(here) or here.GROK:
        return
    if here.ANTIGRAVITY:
        res["agentCapabilities"].setdefault("sessionCapabilities", {}).update(fork={}, close={})
    else:
        res["agentCapabilities"].setdefault("sessionCapabilities", {})["close"] = {}
        res.setdefault("_meta", {})["jetbrains"] = {"air": {"version": 1, "capabilities": ["sessionRewind"]}}


def update(here, sid, u):
    here.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})


def cursor(here, sid, turn, can):
    update(here, sid, {"sessionUpdate": "cursor_update", "cursorId": turn["id"], "capabilities": can})


def cursors(here):
    return not (here.GROK or here.ANTIGRAVITY)


def prompted(here, sid, text):
    """Prompt `text` goes to its model in session `sid`."""
    if not on(here):
        return
    turns = remembered(here).get(sid, [])
    turn = {"id": "t-" + os.urandom(4).hex(), "text": text, "at": datetime.now(timezone.utc).isoformat()}
    if turns and cursors(here):
        cursor(here, sid, dict(turn, id="before:" + turn["id"]), {"fork": {}, "rewind": {}})
    keep(here, sid, turns + [turn])
    here.log(f"remembers {sid} " + json.dumps([t["text"] for t in turns + [turn]], ensure_ascii=False))


def message_id(here, sid):
    """The id its messages of the turn that runs have."""
    turns = remembered(here).get(sid) if on(here) else None
    return {"messageId": "m-" + turns[-1]["id"]} if turns else {}


def loaded(here, sid):
    """Session `sid` is loaded: its prompts and replies once more."""
    if not on(here) or here.GROK:
        return
    for i, turn in enumerate(remembered(here).get(sid, [])):
        update(here, sid, {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": turn["text"]}})
        if i and cursors(here):
            cursor(here, sid, dict(turn, id="before:" + turn["id"]), {"fork": {}, "rewind": {}})
        update(here, sid, {"sessionUpdate": "agent_message_chunk", "messageId": "m-" + turn["id"],
                           "content": {"type": "text", "text": "回放"}})


def unwilling(here):
    """Why it does not forget now, when the `rewind` file says so."""
    want = asked_for(here)
    if want.get("exit"):
        os._exit(1)
    if want.get("late"):
        with open(path(here, "rewind"), "w") as f:
            json.dump(dict(want, late=want["late"] - 1), f)
        raise RuntimeError("unknown cursor")
    return want.get("refuse")


def closing(here, sid):
    """The answer to closing session `sid`."""
    if on(here) and asked_for(here).get("begins"):
        update(here, sid, {"sessionUpdate": "async_task_spawned", "asyncTaskId": "autonomous-turn-1", "name": "Claude is working",
                           "taskType": "turn"})
    return {}


def answer(here, method, params):
    """The answer to a request to forget; None for any other, and where it cannot."""
    if not on(here) or method not in ("_session/rewind", "_x.ai/rewind/points", "_x.ai/rewind/execute", "session/fork"):
        return None
    sid = params["sessionId"]
    turns = remembered(here).get(sid, [])
    if method == "_x.ai/rewind/points":
        return {"rewind_points": [{"prompt_index": i, "created_at": t["at"], "prompt_preview": t["text"][:40]}
                                  for i, t in enumerate(turns)]}
    why = unwilling(here)
    here.log(f"{method} {sid}" + (f" refused {why}" if why else ""))
    if method == "_x.ai/rewind/execute":
        if why:
            return {"success": False, "error": why}
        keep(here, sid, turns[:params["targetPromptIndex"]])
        return {"success": True, "mode": "conversation_only"}
    if method == "_session/rewind":
        if why:
            return {"rewound": False, "reason": why}
        at = next((i for i, t in enumerate(turns) if "before:" + t["id"] == params["cursorId"]), None)
        if not at:
            raise RuntimeError("unknown cursor")
        keep(here, sid, turns[:at])
        return {"rewound": True}
    if why:
        raise RuntimeError(why)
    after = params["_meta"]["jetbrains"]["air"]["fork"]["messageId"]
    at = next(i for i, t in enumerate(turns) if "m-" + t["id"] == after)
    new = "s-" + os.urandom(6).hex()
    keep(here, new, turns[:at + 1])
    here.forked(sid, new)
    return {"sessionId": new, "configOptions": here.config_options()}
