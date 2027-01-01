"""The plan mode of the scripted agent (`fake_acp.py`) in a chat, as each real agent has it: tried with claude-agent-acp
0.120, codex-acp 2.18, Grok 1.0.122 and agy 1.6. `agent` is that script.

With a `plan-mode` file in FAKE_DIR its sessions list the agent's own plan mode: among the modes of Claude Code, in a
control of its own on Codex; Grok has one it does not list, Antigravity always lists one. "[change:<file>]" in a chat in
its plan mode makes it write a plan to put the chat's words into that file and hand it over, in the agent's own way;
told what to change it writes the plan anew. Carried out, it logs "plan done <file>"; with FAKE_DIR/plan-hold it first
stays at work until that is gone."""

import os
import re

PLANNED = {}  # session id -> [file, [what the person said of it]]


def own_modes(agent, options):
    """`options` of a session with the plan mode where its kind has it."""
    if not os.path.exists(os.path.join(agent.DIR, "plan-mode")) or agent.GROK or agent.ANTIGRAVITY:
        return options
    kept = [o for o in options if o["id"] not in ("plan_mode", *(() if codex() else ("mode", "collaboration_mode")))]
    if codex():
        return kept
    modes = ("default", "acceptEdits", "plan", "auto", "bypassPermissions")
    now = agent.CONFIG["mode"] if agent.CONFIG["mode"] in modes else "default"
    return kept + [{"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": now,
                    "options": [{"value": v, "name": v} for v in modes]}]


def codex():
    return bool(os.environ.get("CODEX_HOME"))


def control():
    return "collaboration_mode" if codex() else "mode"


def update(agent, sid, u):
    agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})


def leave(agent, sid, mode):
    """It goes on in `mode`, and says so."""
    agent.CONFIG[control()] = mode
    if not codex():
        update(agent, sid, {"sessionUpdate": "current_mode_update", "currentModeId": mode})
    if not agent.GROK:
        update(agent, sid, {"sessionUpdate": "config_option_update", "configOptions": agent.config_options()})


def turn(agent, sid, text):
    """The turn of prompt `text` in a chat when it plans in it, or carries out what it planned; None for any other."""
    asked = re.search(r"\[change:(\S+)\]", text)
    planning = agent.CONFIG[control()] == "plan"
    if asked:
        PLANNED[sid] = [asked.group(1), [text.replace(asked.group(0), "").strip()]]
    elif sid in PLANNED:
        PLANNED[sid][1].append(text)
    else:
        return None
    if not planning or (agent.ANTIGRAVITY and not asked):
        return carry_out(agent, sid)
    while True:
        file, words = PLANNED[sid]
        plan = f"# 改 {file}\n\n" + "\n".join(f"{i + 1}. {w}" for i, w in enumerate(words)) + "\n"
        agent.log("plan written")
        if agent.ANTIGRAVITY:
            agent.say(sid, plan)
            return {"stopReason": "end_turn"}
        went, more = hand_over(agent, sid, plan)
        if went == "approved":
            return carry_out(agent, sid)
        if went != "again":
            return {"stopReason": went}
        words.append(more)


def hand_over(agent, sid, plan):
    """Asks for `plan`: ("approved", ""), ("again", <what to change>), or how the turn ends."""
    if agent.GROK:
        r = agent.ask_client("_x.ai/exit_plan_mode", {"sessionId": sid, "toolCallId": "exit-plan", "planContent": plan}) or {}
        agent.log("plan answer " + str(r.get("outcome")))
        if r.get("outcome") == "cancelled" and r.get("feedback"):
            return "again", r["feedback"]
        if r.get("outcome") == "cancelled":
            return "cancelled", ""
        leave(agent, sid, "default")
        if r.get("outcome") == "approved":
            return "approved", ""
        PLANNED.pop(sid)
        return "end_turn", ""
    if codex():
        agent.say(sid, plan)
        call = {"toolCallId": "plan-review:1", "title": "Implement this plan?", "kind": "switch_mode", "rawInput": {"plan": plan}}
        options = [("implement_plan", "Yes, implement this plan", "allow_once"), ("revise_plan", "No, stay in Plan mode", "reject_once")]
    else:
        call = {"toolCallId": "exit-plan", "title": "Approve Plan", "rawInput": {"plan": plan, "planFilePath": "/tmp/plan.md"}}
        options = [("exit-plan-auto", "Yes, and use auto mode", "allow_always"), ("exit-plan-default", "Yes, manually approve edits", "allow_once"),
                   ("reject", "No, keep planning", "reject_once")]
    r = agent.ask_client("session/request_permission", {"sessionId": sid, "toolCall": call, "options": [
        {"optionId": i, "name": n, "kind": k} for i, n, k in options]}) or {}
    picked = r["outcome"].get("optionId")
    agent.log(f"plan answer {picked}")
    if picked in ("implement_plan", "exit-plan-default", "exit-plan-auto"):
        leave(agent, sid, "auto" if picked == "exit-plan-auto" else "default")
        return "approved", ""
    return ("end_turn" if picked and codex() else "cancelled"), ""


def carry_out(agent, sid):
    file, words = PLANNED.pop(sid)
    while os.path.exists(os.path.join(agent.DIR, "plan-hold")):
        if agent.wait_cancel(0.1):
            return {"stopReason": "cancelled"}
    with open(os.path.join(os.getcwd(), file), "w", encoding="utf-8") as f:
        f.write("\n".join(words) + "\n")
    agent.log(f"plan done {file}")
    agent.say(sid, f"改好了 {file}")
    return {"stopReason": "end_turn"}
