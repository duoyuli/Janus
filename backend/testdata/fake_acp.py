#!/usr/bin/env python3
"""A scripted ACP agent for orchestrator tests.

FAKE_DIR holds script.json, which maps a subtask id to the outcome of each successive prompt for it:
"ok", "fail", "work-fail" (makes a tool call, then fails as "fail" does), "say-fail" (says a sentence, then fails at once), "think-fail" (thinks, then fails at once), "plan-fail" (writes a plan, then fails at once), "auth" (fails as an agent signed out does: "Authentication required"), "slow", "play:<name>" (sends the updates acp_updates.json keeps under that name, then hands in its result), "write:<file>" (changes the file and reports no call), "sh:<file>" (changes it with a command, reported as one; "sh:<file>,<gate>" then stays at work until FAKE_DIR/<gate> exists), "submit-fail" (hands in its result, then fails the prompt with "429 Too Many Requests"), "submit-crash" (hands in its result, then exits), "submit-hold:<file>" (hands in its result, then stays at work until FAKE_DIR/<file> exists), "many:<n>" (writes a generated tree: gen/a-big.txt of 2500 lines and n files
of ten lines, gen/f00000.txt on), "edit:<file>" (reports an edit of the file with ACP
`locations`; "edit:<file>,<file>" one edit of each, an absolute path outside the working directory too; then stays busy for two seconds so subtasks overlap), "leave:<issue>,<file>" (sent back with issues: edits the file and hands in that it left that issue as it was), "gaps:<n>,<file>" (edits the file and hands in n things it could not find, worded anew each time), "unresolved" (hands in its result with one
thing it did not get done), "no-basis" (hands in one without a basis, which is refused), "interface" (writes api.rs and
hands in what the next subtask needs to know of it, with one thing not tested), "permission" (announces a pending tool call,
then asks session/request_permission about it with three options and AIR's title and description),
"permission-edit" (the same about an edit of NOTES.md, its diff in the call's content), "permission-allow-only" (the same with no reject option), "permission-two-always" (the same with two options that allow for good), "permission-two" (asks about two calls at once, `fake_work.ask_two`, and hands in what came of each), "permission-marks" (the same about a command with what looks like Markdown in it), "permission-janus-words" (the same about a command whose input has the fields of a call of `submit` beside its own, as OpenCode passes on what its model wrote), "permission-janus" (the same about a call to the board's
`submit`, named as Antigravity names an MCP call), "opencode-asks" (runs scripts as OpenCode does where the project has it ask before every tool, `opencode_script`, and hands in how often each asked), "elicit" (asks elicitation/create with a form), "elicit-choices" (the same with choices, a number and a yes or no), "loop" (makes the same tool call five times
before its result), "progress" (edits one file and runs tests in turn, then edits it five more times, every
call with a different diff or output), "ask" (ends the turn with a question; the answer comes back as the next prompt), "mute" (ends the turn with a few
words and hands nothing in), "hold:<file>"
(stays at work until FAKE_DIR/<file> exists, then hands in), "holdfail:<file>" (the same, then fails), "midway:<file>" (thinks, says its
tests pass, runs one that fails, reports a call of the board as a command with what the board said, says something of 5000 characters, then runs
`cargo build` until FAKE_DIR/<file> exists, edits pay.rs and hands in; "midway-fail:<file>" fails instead), "round:<file>" (a lead's turn after a delivery, without a goal: takes
`monitor-go` and `lead-call` as its goal does, until FAKE_DIR/<file> exists, whose text is its reply) or "rich" (thinks,
publishes a plan and its slash commands, runs a tool that stays in progress for a moment and then reports a file diff,
reports its context usage and switches its own mode, having first reported twice the mode it runs in as Claude Code
does at the start of a turn; the prompt response carries token usage). The last outcome repeats.
A critique (its prompt opens "第 1 轮挑错（C1）" or "Critique, round 1 (C1)") takes its outcomes under its own id, C1, C2
and so on; without any it finds nothing. An outcome is words separated by spaces: "find" (finds an issue nobody's in
particular), "find:<subtask>" (one in that subtask's work; "find:T1@T2>T3,T4" has T2 fix it and T3 and T4 follow), "close:<gap>" (wants that known gap closed, with the same "@" and ">"), "still" (every earlier issue is still there, instead of gone),
"still:<issue>,<issue>" (those are), "no-basis" (hands in an issue without a basis first, which is refused), "write:<file>"
(changes a file though it should not), "hold:<file>" (works until FAKE_DIR/<file> exists); or one of "fail", "mute", "slow"
and the like, as for a subtask. What it handed in is logged ("critique C1 taken|refused").
What Janus tells the lead before delivery (issues for it, a conclusion to write again) is logged
("lead told <json>") and answered with a report at once, by the script's outcomes for "lead-told": "ok",
"write:<file>" (changes the result first), "hold:<file>", "decline:<issue>" (says with janus.issues why it stays), "publish" (a new version of its artifact), "die:<file>" (changes the result
and exits before it answers), "limit:<file>" (changes it and fails as an account with nothing left does).
Usage outcomes (for the read-only ledger): "usage" reports three context snapshots and a cost, and its prompt response
carries 1200 input / 300 output / 1500 total for the main loop plus `_meta.quota.model_usage` rows for the main model
(1500) and a subagent (500), the shape the Claude Code and Codex runtimes send; "usage-quiet" reports a context snapshot
but no token usage at all; "usage-turns" asks a question in the first turn (1000 tokens) and reports 2500 for the
answered turn: per-turn numbers that grow, which add up to 3500.
Calls outcomes tell each model call as it ends, as Claude Code does (`token_usage`): two of the session (300 and 180)
and one of a subagent, under a session id of its own (80). "calls" then hands in, tells the session's total and returns a
prompt response whose sums have 40 more, of calls it did not tell and under the model's other name; "calls-crash" exits
mid-turn without answering, as an agent that dies.
session/set_mode is logged ("mode <id>"), and the resource links of each prompt ("links <name>…", then each one's address, "link <uri>").
With a `goal-sticky` file the lead reports its /goal active and never clears it; Janus's ask whether
it is done is answered "GOAL_DONE" with the lead-go text (the marker alone with a `goal-check-bare` file), and `_session/goal` clear is logged ("goal clear").
A `goal-answers.json` file answers those asks in turn instead (the last one again and again): a string is the reply;
`{"say", "then"}` replies with `say`, and once its turn is over looks something up and says `then` in a turn of its own;
`{"say", "more"}` does so within the turn, and says `more`.
With a `goal-hangs` file the lead reports its /goal active and that prompt is never answered, though the session is idle.
With a `monitor` file the lead reports its /goal active too, and once FAKE_DIR/monitor-go holds a Monitor command it
starts that Monitor and ends its turn, then wakes on its own for each line Janus writes to the file (`start_monitor`).
While its goal goes on, a lead takes one call at a time from FAKE_DIR/lead-call (removed as it starts, logged "lead call
<title>"): {"sleep": <ms>} is Codex's `sleep` as its runtime reports it, ended by a steer or once the time is up (logged
"lead woke steered" or "lead woke by itself"); any other object is the call itself, out until FAKE_DIR/lead-call-end exists.
As a goal-mode lead it logs whether its collaboration text arrived in the system layer (`_meta.systemPrompt.append`,
as Janus gives Claude Code: "collaboration ok", "collaboration ok resumed"), then works on "/goal …" until FAKE_DIR/lead-go
exists and ends with the text of that file. A lead whose session was loaded after a restart gets Janus's resume
prompt instead: it logs "lead resumed <sid> <prompt as JSON>", works until lead-go, then reports its goal cleared.
Janus's word before delivery about what the round leaves unresolved ("[Janus] 交付前核对…") is logged ("delivery check") and
answered with a report at once, or with FAKE_DIR/check-go's text once it exists when a `check-hold` file does.
With a `lead-exit` file the lead's process exits once on its "/goal" prompt (the file is removed), as an agent that dies mid-goal;
with a `lead-dies` file it exits on every "/goal" and every Janus resume prompt; with a `lead-thinks-dies` file it
thinks and then fails each of them; with a `goal-refuse` file it turns its
"/goal" away once, as Claude Code in an untrusted folder ("only available in trusted workspaces"), and the file is removed.
With an `ask-dies` file it exits while a request of its own waits for the person (the file is removed).
With a `mute` file in FAKE_DIR it never answers `initialize`, like an agent that hangs at startup; with a
`start-hold` file it answers only once the file is gone, like an agent slow to start (logged "start held").
With a `child` file it keeps a program going that heeds nothing and ends by itself after ten minutes, like a server an
agent started: only what ends all of an agent's processes ends it.
While an `exit-hold` file exists, a TERM waits for it to be removed before the process exits, as an agent slow to stop.
While a `note-hold` file exists, an agent writing down which subtask its session is on stays in the middle of that
(logged "note held").
With a `commands` file in FAKE_DIR it announces its slash commands as Claude Code's runtime does: right after the
response to session/new or session/load (compact and its own mcp; a load first replays an older list and an old
reply, then announces "after-load" too), and half a second after each prompt response, between turns
("found-skill" added, as a skill found while working).
With a `context-after` file it says between turns how full its context is, and a session it runs beside then says its own.
With a `steer` file in FAKE_DIR it declares `_session/steering`: a steer that arrives during
a prompt is logged ("steer <text>") and answered "injected" (never answered with a `steer-mute` file, answered
with a JSON-RPC error with a `steer-refuse` file). While an `open-hold` file exists, a
session that is not a lead's waits in session/new (a session still opening, logged "open held"); with a `new-fail` file such a
session/new fails once ("Authentication required"; the file is removed), a lead's with `new-fail-lead`.
A prompt that is not a subtask's and names "[write <file>]" appends to that file in the session's directory, reports the
edit as a tool call and ends the turn (a lead asked for more work after delivery); with "[commit]" in it too, the agent commits everything there first.
With "[stay]" in it the turn goes on after that (logged "stays"), with "[fail]" it breaks off as a chat's does (below); "[quiet <file>]" writes that file with no edit reported, as a command would.
One that names "[merge]" has the lead bring the result to the branch checked out in the person's folder with git (`merge_with_git`: "[merge:<how>]" with
a merge commit, squashed, or on a new branch), logged "merge taken|refused", and it says what came of it.
A chat with one digital employee (a session in a `/chats/` or, in a copy of its project, a `/copies/` directory) logs "chat session <cwd>" and answers every
prompt "回复：<prompt>" ("[slow]" in it keeps the turn going until it is cancelled; "[hold]" until
FAKE_DIR/chat-go exists, which it then removes; "[long]" first says 500 numbered lines; "[stop:<reason>]" ends the turn with that stopReason; "[fail]" answers the prompt with a JSON-RPC error, as OpenCode does when its model is down; "[notice]" first sends a warning notice; "[play:<name>]" first sends the updates acp_updates.json keeps under that name, as a real agent sent them (`play`); "[stream]" writes the reply in 40
lines, one chunk every 0.15 s, as an agent writing a long answer does; "[plan]" first sets out a plan of three steps, on the second, and says its context is 26% full; "[work]" first works in five steps of
thinking, running a command and saying something, pausing after each so its words go on record mid-turn;
"[kids:<how>]" first hands work to agents of its own (`fake_subagents.py`); "[calls]" first runs short commands one after another without a pause, hundreds a second, each on record at once, until FAKE_DIR/chat-go exists, which it then removes ("[calls:<n>]" stops after that many, still at work);
"[change <file>,<file>]" first edits those files in its directory and reports each edit with its lines; "[ask-diff]" first asks to approve writing a 300-line file ("[ask-diff:<n>]": one of n lines); "[ask-run]" first
announces the command `git push origin main` and asks to approve it, says how it went, and stays at work until FAKE_DIR/ask-run-go exists, which it then removes; "[ask-two]" asks about two commands at once (`fake_work.ask_two`), "[ask-once]" about one, and ends the turn when refused; "[run-long]" first runs a command for
about 16 s whose output streams in; "[patch]" first thinks under a heading, reads, changes two files and runs a test that fails, at work until FAKE_DIR/patch-go exists, which it then removes; "[edit-fails]" first makes an edit that fails and says why; "[computer:works|denied|down]" first calls the program that operates this Mac as
Codex reports it: answered, turned down by macOS, or not started at all; "[team]" first proposes the
employees in FAKE_DIR/team.json with janus.propose_employees, as 招聘顾问 hands over the team it designed, and logs
"propose taken|refused"; "[artifact]" first publishes a page with a stylesheet, a form and a saved count with
janus.publish_artifact, the next "[artifact]" in the same session a new version of it built on the one before, and logs "artifact taken|refused <artifact> v<n>"; with "[page]" the page is FAKE_DIR/page.html; "[answer]" in comments from
the page answers each of them there, along with that new version when "[artifact]" is there too, and resolves them with "[done]"; with "[stay]" it is then at work until chat-go exists once more; a lead
whose lead-go report holds "[artifact]" publishes it the same way before replying).
A Loop's session (its system layer opens "You are the Loop of the project", or 「你是项目…的值班」 in Chinese) answers each wake
with "看过了：<first line>"; on its first wake it titles the session ("标题：<the prompt's last line>",
as `session_info_update`, which must not name the Loop); "[write <file>]" in the Loop's prompt appends to that file in its directory first,
"[play:<name>]" sends those updates as in a chat,
and "[hold]" keeps the turn going until FAKE_DIR/loop-go exists (then removes it). Each wake's prompt is logged
("loop prompt <json>"); with a `loop-exit` file in FAKE_DIR the agent removes it and exits in the middle of the wake.
The person's own messages to a Loop are answered "回复：<prompt>".
A consolidation of a project memory (its system layer says "consolidating this project memory", or
「你在整理项目记忆」 in Chinese)
logs "consolidation prompt <json>" and keeps its one turn going until FAKE_DIR/consolidation-go exists, then ends it with that file's
text (and removes it), so a test can call the memory tools meanwhile.
While FAKE_DIR/quota-<FAKE_ACCOUNT> exists (FAKE_ACCOUNT in its environment, "fake" without it), every prompt fails as an
account with nothing left does, a turn waiting for a file too; while FAKE_DIR/signed-out-<FAKE_ACCOUNT> exists, as one whose
sign-in expired. With an `own-sessions` file it goes back into a session only when the
agent's own config directory holds its transcript.
It goes back into a session with session/resume, which replays nothing, or with session/load, which replays a reply
first; both are logged "load <sid>", then "asked session/resume|load". It declares no resume as Pi or with a `no-resume`
file, and neither with a `no-load` one. With a `fail-load` file it does not go back: empty, it says as its kind does that
it has no such session; "hang" never answers; an object is the error it answers (`code`, `message`, `data`), `times` of
them when that is there; "forgets" answers as if it were back, with nothing replayed. With a `load-asks` file it asks
session/request_permission before it answers and waits for that ("asked while loading <answer>").
With a `quota-status.json` in FAKE_DIR it reports its account's quota as the official runtimes do (it declares
`agentCapabilities.quota`): the file holds, by account, `report` (what `quota/status` answers; "hang" never answers,
"fail" is refused) and `refused` (the data of the -32003 error of a turn refused for quota, such as `resetsAt`). A report that
changed since it was last sent goes out as `quota/status_update` when a prompt ends.
While FAKE_DIR/verify-account exists, every prompt is answered by Antigravity's notice alone that the account is to be
verified, and ends as any turn does.
With a `content.json` in FAKE_DIR the agent says and writes what the file gives it (frontend/macos/e2e/screenshots.py stages
demonstration data this way): the outcome "content" works on its subtask as `subtasks.<subtask id>` describes (`thought`, `plan`,
`files` it writes and reports as edits with diffs, `commands` of which the last stays in progress while it works,
`context` and `cost` for a usage snapshot, `permission` to ask for first, `hold` naming a file in FAKE_DIR to wait for,
`seconds` at work, then a result from `summary` and `unresolved` (`what`, `basis`), with `tokens` as the turn's usage; a critique's entry is `critiques.<the run's goal>.<its id>`, empty when there is none, and it hands in its `found`, `gaps` and `still` instead); a lead whose goal starts with a
key of `goals` works until FAKE_DIR/go-<key> exists and ends with that goal's `report`, `tokens` and `cost`; a Loop titles
its session `loop_title` and answers a wake with `loops.<first line of its prompt>`, else `loop_default`; a prompt that holds the
`when` of one of `chats` is a chat's, worked on as a subtask's is, except that it makes the `calls` of Janus's tools ([name, arguments]),
commits its files under the message `commit`, and ends by saying `say` instead of handing in a result.
A session's subtask and the issues it is to answer for are kept in FAKE_DIR (`session-<id>.json`), so a session loaded after a restart
continues its subtask. Session setup (session/new `mcpServers`, set_config_option) and the image blocks of each
prompt are appended to calls.log; it declares HTTP MCP support and image input. Counters live in FAKE_DIR so the
script carries across the separate processes of separate attempts.

Started with JANUS_PI_LAUNCH in its environment it behaves as pi-acp does in front of Pi: it declares no HTTP MCP,
takes nothing from session/new's `mcpServers` and `_meta`, and has its servers, system layer and skill folders from
what Janus's launcher would hand Pi (`as_pi`); a new session's response names a startup banner
(`_meta.piAcp.startupInfo`), which it then sends as its first text (logged "pi launch <servers>"). A custom
API in JANUS_PI_PROVIDER is logged with its key left out ("pi provider <api> <baseUrl> <model> key"). "[pi-fail:<name>]"
in a chat's message fails the turn as Pi's model did (`PI_ERRORS`), "[pi-retry]" asks it once more and then answers; while FAKE_DIR/pi-fails exists, every turn fails as the one it names.

"[bg:<name>]" in a chat's message leaves a command running in the background (fake_background.py). With a `rewind` file in FAKE_DIR it remembers each session's prompts and can forget the last ones, as its kind does (fake_rewind.py).

Started to sign in to an account it is fake_login.py.
"""

import fcntl
import itertools
import json
import os
import re
import select
import signal
import sys
import threading
import time

sys.dont_write_bytecode = True
# Beside the script itself: Python on Windows looks beside the link it was started by.
sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))
if "login" in sys.argv:
    import fake_login
    fake_login.run()
import fake_background  # noqa: E402
import fake_plan  # noqa: E402
import fake_reopen  # noqa: E402
import fake_subagents  # noqa: E402
import fake_rewind  # noqa: E402
import fake_work  # noqa: E402

# @project-doc docs/operations/20261031-testing.md#fake_agent
DIR = os.environ["FAKE_DIR"]
HERE = sys.modules[__name__]
# What Janus's launcher would have handed Pi: the session's opening.
PI = json.loads(os.environ["JANUS_PI_LAUNCH"]) if os.environ.get("JANUS_PI_LAUNCH") else None
# Pi's custom API, as Janus's launcher would take it out of the environment.
PI_PROVIDER = json.loads(os.environ["JANUS_PI_PROVIDER"]) if os.environ.get("JANUS_PI_PROVIDER") else None
PI_BANNER = "pi v0.0.0-fake\n---\n\n## Context\n- AGENTS.md\n"
# What Janus's launch handed OpenCode: its inline config.
OPENCODE = json.loads(os.environ["OPENCODE_CONFIG_CONTENT"]) if os.environ.get("OPENCODE_CONFIG_CONTENT") else None
# Started as Grok (its GROK_HOME set): its opening is `_meta.rules` and `_meta.pluginDirs`.
GROK = bool(os.environ.get("GROK_HOME"))
# Started as Antigravity (its `--gemini-dir` given), and with the argument that has it ask for nothing, whatever
# mode its sessions are in.
ANTIGRAVITY = "--gemini-dir" in sys.argv
SKIPS = ANTIGRAVITY and "--dangerously-skip-permissions" in sys.argv
# The usage Grok 1.0.116 ended a turn of two model calls with: `usage` is the turn's sum, what stands beside it the
# last call's. Every turn of the stand-in ends with it, and with the notification that repeats it (`grok_turn_over`).
GROK_COUNTS = {"inputTokens": 28604, "outputTokens": 94, "totalTokens": 28698, "cachedReadTokens": 16384,
               "cacheCreationTokens": 0, "reasoningTokens": 62, "modelCalls": 2, "apiDurationMs": 4571,
               "costUsdTicks": 112866400}
GROK_USAGE = dict(GROK_COUNTS, modelUsage={"grok-4.7-build": GROK_COUNTS}, numTurns=2)
# Which account this agent runs on, for the ones a `quota-<account>` file says have nothing left.
ACCOUNT = os.environ.get("FAKE_ACCOUNT", "fake")


def content():
    """FAKE_DIR/content.json: what to say and write instead of the scripted strings; empty without the file."""
    try:
        with open(os.path.join(DIR, "content.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


SENDING = threading.Lock()


def send(msg):
    with SENDING:
        sys.stdout.write(json.dumps(msg) + "\n")
        sys.stdout.flush()


def announce(sid, *extra):
    """The session's slash commands (with a `commands` file in FAKE_DIR), plus `extra` names."""
    if not os.path.exists(os.path.join(DIR, "commands")):
        return
    names = [{"name": "compact", "description": "压缩上下文"}, {"name": "mcp", "description": "Agent 自己的 MCP 服务器"}]
    names += [{"name": n, "description": n} for n in extra]
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "available_commands_update", "availableCommands": names}}})


def say(sid, text):
    send({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text},
                                     **fake_rewind.message_id(HERE, sid)}}})


def snapshot(sid, used, size, cost=None):
    """A context snapshot (`usage_update`); `cost` is the agent's own cumulative session cost."""
    update = {"sessionUpdate": "usage_update", "used": used, "size": size}
    if cost:
        update["cost"] = cost
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": update}})


def tokens(total):
    """A prompt response's token usage, split so both sides can be checked."""
    return {"inputTokens": total * 4 // 5, "outputTokens": total - total * 4 // 5, "totalTokens": total}


CRITICS = {}  # sessions that critique -> the issues they are to answer for


def model_call(sid, model, input, output, cached=0):
    """One model call of session `sid`, told as it ends; `input` has what was read from the cache in it."""
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "token_usage", "model": model, "usage": {
            "inputTokens": input, "outputTokens": output, "totalTokens": input + output, "cachedReadTokens": cached}}}})


def result(unresolved=None, **fields):
    """A result to hand in, with what it says is not resolved. A `question` field makes it a question for the lead
    instead (`hand_in`)."""
    return {"summary": "完成", **({"unresolved": unresolved} if unresolved else {}), **fields}


def tool(sid, name, args):
    """Call one of the janus server's tools from this session, as an agent does: (text, is_error)."""
    import urllib.request
    server = JANUS.get(sid)
    if not server:
        return "no janus server", True
    headers = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
    headers.update({h["name"]: h["value"] for h in server.get("headers", [])})
    # Janus tells the calls of a session apart by their id, as agents number them.
    payload = {"jsonrpc": "2.0", "id": next(CALLS), "method": "tools/call", "params": {"name": name, "arguments": args}}
    req = urllib.request.Request(server["url"], data=json.dumps(payload).encode(), headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=60) as r:
        out = json.loads(r.read() or b"{}")
    res = out.get("result") or {}
    return "".join(c.get("text", "") for c in res.get("content", [])), bool(res.get("isError"))


CALLS = itertools.count(1)
ARTIFACTS = {}


def replies_to(text):
    """What to answer the comments of the page with that `text` brings, thread by thread."""
    done = "[done]" in text
    return [{"thread": int(n), "text": f"{'改好了' if done else '收到'}：#{n}", "resolved": done}
            for n in re.findall(r"^(?:评论|表单|Comment|Form) #(\d+)", text, re.M)]


def answer_comments(sid, text):
    """Answer the comments `text` brings, with no new version (logged "answered taken|refused")."""
    _, err = tool(sid, "publish_artifact", {"artifact": ARTIFACTS[sid][0], "replies": replies_to(text)})
    log(f"answered {'refused' if err else 'taken'}")


def publish_artifact(sid, replies=(), given=False):
    """Publish a page with a stylesheet, or a new version of the one this session published, with
    `replies` to its comments: the one `given` in DIR, or its own. That runs a script, has a form handed in to the
    frame, keeps a count with janus.save, and draws a chart with a library that comes with Janus. It names no
    viewport, which the checks tell its agent."""
    last = ARTIFACTS.get(sid)
    version = last[1] + 1 if last else 1
    html = (f'<title>季度报告</title><link rel="stylesheet" href="site.css"><h1 id="t">季度报告 v{version}</h1>'
            '<p>页面里的脚本：<span id="js">没跑</span></p><p id="summary">本季度收入同比增长 12%，主要来自新客户。</p>'
            '<form data-janus="确认"><input name="owner" placeholder="负责人"><select name="plan"><option>A</option><option>B</option></select>'
            '<button>提交</button></form><p>点了 <span id="clicks">0</span> 次 <button id="more" type="button">再点一次</button></p><p id="sent"></p>'
            '<script>document.getElementById("js").textContent = "跑了";'
            'let n = 0; const show = () => { document.getElementById("clicks").textContent = String(n) };'
            'janus.load().then(v => { n = (v && v.clicks) || 0; show() });'
            'document.getElementById("more").onclick = () => { n++; show(); janus.save({ clicks: n }) };'
            'addEventListener("janus:sent", () => { document.getElementById("sent").textContent = "已发送" });</script>'
            '<div style="width: 320px"><canvas id="chart"></canvas></div><script src="_lib/chart.js"></script>'
            '<script>new Chart("chart", { type: "bar", data: { labels: ["Q3", "Q4"], datasets: [{ label: "收入", data: [619, 730] }] } })</script>')
    args = {"description": f"第 {version} 版", "html": html, "files": [{"path": "site.css", "text": "h1 { color: #11845a }"}]}
    if given:
        with open(os.path.join(DIR, "page.html"), encoding="utf-8") as f:
            args = {"title": "测试页", "html": f.read()}
    if last:
        args.update(artifact=last[0], base_version=last[1])
    if replies:
        args["replies"] = list(replies)
    text, err = tool(sid, "publish_artifact", args)
    found = re.search(r"\b(a[0-9a-f]{16}) v(\d+)", text)
    if found and not err:
        ARTIFACTS[sid] = (found.group(1), int(found.group(2)))
    log(f"artifact {'refused' if err else 'taken'} {found.group(0) if found else text}")
    log(f"artifact checked {json.dumps(text.split('自检')[1:], ensure_ascii=False)}")


def hand_in(sid, body):
    """Hand in what the turn came to the way an agent does: a question with ask, otherwise the
    result with submit (logged "submit <subtask> taken|refused"); the reply says it in a line."""
    body = dict(body)
    question = body.pop("question", None)
    subtask = SUBTASKS.get(sid, "unknown")
    if question:
        tool(sid, "ask", question)
        log(f"ask {subtask}")
        say(sid, body.get("summary") or question["question"])
        return
    _, err = tool(sid, "submit", body)
    log(f"submit {subtask} {'refused' if err else 'taken'}")
    say(sid, body.get("summary", ""))


def report_issues(sid, found, still=(), gaps=()):
    """Hand in what a critique came to (logged "critique <id> taken|refused"): the issues it `found`, of the earlier
    ones its prompt listed, those `still` there, and the known gaps to be closed."""
    subtask = SUBTASKS.get(sid, "unknown")
    earlier = [{"issue": i, "still": i in still} for i in CRITICS.get(sid, [])]
    text, err = tool(sid, "report_issues", {"found": found, "earlier": earlier, "gaps": list(gaps)})
    log(f"critique {subtask} {'refused ' + json.dumps(text, ensure_ascii=False) if err else 'taken'}")
    say(sid, f"{subtask} 检查完了，发现 {len(found)} 个问题。")


def fixing(arg):
    """「T1@T2>T3,T4」: whose work (or which gap) it is, who fixes it and whose work follows."""
    arg, _, affects = arg.partition(">")
    about, _, by = arg.partition("@")
    return about, {**({"fix_by": by} if by else {}), **({"affects": affects.split(",")} if affects else {})}


def critique(sid, subtask, outcome):
    """A critique's turn as its outcome's words say (see the module comment); True when cancelled."""
    found, still, gaps = [], [], []
    for word in outcome.split():
        name, _, arg = word.partition(":")
        if name == "find":
            issue = {"what": f"{subtask} 发现的第 {len(found) + 1} 个问题", "basis": f"照 {subtask} 的步骤能看到"}
            about, by = fixing(arg)
            found.append({**issue, **({"subtask": about} if about else {}), **by})
        elif name == "close":
            about, by = fixing(arg)
            gaps.append({"issue": about, "how": f"{about} 查到原始公告并写上日期", **by})
        elif name == "still":
            still = arg.split(",") if arg else CRITICS.get(sid, [])
        elif name == "no-basis":
            report_issues(sid, [{"what": "总觉得不对"}], still)
        elif name == "write":
            with open(arg, "a") as f:
                f.write(f"{subtask}\n")
        elif name == "hold":
            while not os.path.exists(os.path.join(DIR, arg)):
                if wait_cancel(0.2):
                    return True
    report_issues(sid, found, still, gaps)
    return False


def lead_told(sid, text):
    """The lead's turn on what Janus tells it before delivery, by the script's outcomes for "lead-told"."""
    log("lead told " + json.dumps(text, ensure_ascii=False))
    outcome = next_outcome("lead-told")
    name, _, arg = outcome.partition(":")
    if name == "hold":
        while not os.path.exists(os.path.join(DIR, arg)):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
    if name == "write":
        edit(sid, arg, "lead")
    if name in ("die", "limit"):
        edit(sid, arg, "half")
        time.sleep(0.5)
        if name == "die":
            os._exit(1)
        raise RuntimeError(LIMIT)
    if name == "publish":
        publish_artifact(sid)
    if name == "decline":
        tool(sid, "issues", {"decline": [{"issue": arg, "reason": "用户要的就是这样"}]})
    say(sid, "## 结论\n按现在的成果重写。" + (f"改了 {arg}。" if name == "write" else ""))
    return {"stopReason": "end_turn"}


def edit(sid, name, line):
    """Append `line` to file `name` in the session's directory, reported as an edit."""
    with open(name, "a") as f:
        f.write(line + "\n")
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "tool_call", "toolCallId": f"edit-{name}-{time.time()}", "title": f"Edit {name}", "kind": "edit",
        "status": "completed", "locations": [{"path": os.path.join(os.getcwd(), name)}], "rawInput": {"file_path": name}}}})


def command(sid, name, line):
    """Append `line` to file `name` with a command, reported as it begins and as it ends."""
    call = f"sh-{name}-{time.time()}"
    told = {"toolCallId": call, "title": f"echo {line} >> {name}", "kind": "execute", "rawInput": {"command": f"echo {line} >> {name}"}}
    def say_so(update):
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": update}})
    say_so({"sessionUpdate": "tool_call", "status": "in_progress", **told})
    with open(name, "a") as f:
        f.write(line + "\n")
    say_so({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed"})


def change(sid, names):
    """Writes two lines to each file of `names` that is not there and adds one to each that is, reported as edits with their lines."""
    for i, name in enumerate(names):
        path = os.path.join(os.getcwd(), name)
        old = open(path, encoding="utf-8").read() if os.path.exists(path) else ""
        new = old + "\n新加的一行" if old else "第一行\n第二行"
        with open(path, "w", encoding="utf-8") as f:
            f.write(new)
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "toolCallId": f"change-{i}-{time.time()}", "title": f"Edit {name}", "kind": "edit", "status": "completed",
            "locations": [{"path": path, "line": 1}], "rawInput": {"file_path": name}, "content": [{"type": "diff", "path": path, "oldText": old, "newText": new}]}}})


def next_outcome(subtask):
    script = json.load(open(os.path.join(DIR, "script.json")))
    steps = script.get(subtask, ["ok"])
    counter = os.path.join(DIR, f"count-{subtask}")
    # Agents of one FAKE_DIR run as separate processes (two agent checks at once share
    # `count-unknown`): read and bump the count under a lock, and replace the file whole, so no
    # process reads it half written.
    with open(counter + ".lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        n = int(open(counter).read()) if os.path.exists(counter) else 0
        with open(counter + ".tmp", "w") as f:
            f.write(str(n + 1))
        os.replace(counter + ".tmp", counter)
    with open(os.path.join(DIR, "calls.log"), "a") as log:
        log.write(f"{subtask} {steps[min(n, len(steps) - 1)]}\n")
    return steps[min(n, len(steps) - 1)]


def remember(sid, subtask):
    """A session's subtask, and the issues it is to answer for when it critiques, kept in FAKE_DIR: a session loaded by a
    later process (session/load after a restart) continues the same subtask without being told it again. Put in place
    whole: an agent killed as it writes leaves no half of it, which the later process could not read."""
    note = os.path.join(DIR, f"session-{sid}.json")
    with open(note + ".tmp", "w") as f:
        if os.path.exists(os.path.join(DIR, "note-hold")):
            log("note held")
        while os.path.exists(os.path.join(DIR, "note-hold")):
            time.sleep(0.05)
        json.dump({"subtask": subtask, "critic": CRITICS.get(sid)}, f, ensure_ascii=False)
    os.replace(note + ".tmp", note)


def remembered(sid):
    try:
        with open(os.path.join(DIR, f"session-{sid}.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


def seat(sid):
    """The subtask whose board the session was given (its janus server's URL): what it is on when it was killed before
    it wrote that down (`remember`)."""
    m = re.search(r"/subtask/([^/]+)", JANUS.get(sid, {}).get("url", ""))
    return m.group(1) if m else "unknown"


def log(line):
    with open(os.path.join(DIR, "calls.log"), "a", encoding="utf-8") as f:
        f.write(line + "\n")


# A `plan-on` file in FAKE_DIR starts sessions in Plan mode, as an agent whose own default is Plan would: a toggle of
# its own, or for Antigravity one of its modes.
CONFIG = {"mode": ("plan" if os.path.exists(os.path.join(DIR, "plan-on")) else "default") if ANTIGRAVITY else "ask", "plan_mode": os.path.exists(os.path.join(DIR, "plan-on")), "collaboration_mode": "default",
          "model": "plain"}
SUBTASKS = {}  # session id -> subtask id, for follow-up prompts that do not repeat the subtask


def model_options():
    """With a `models` file, two models as OpenCode offers them: `plain` (the default) has no reasoning
    effort, `deep` has its own levels."""
    if not os.path.exists(os.path.join(DIR, "models")):
        return []
    out = [{"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": CONFIG["model"],
            "options": [{"value": "plain", "name": "Plain"}, {"value": "deep", "name": "Deep"}]}]
    if CONFIG["model"] == "deep":
        out.append({"id": "effort", "name": "Effort", "category": "thought_level", "type": "select", "currentValue": "default",
                    "options": [{"value": v, "name": v.title()} for v in ("low", "max", "default")]})
    return out


def config_options():
    if GROK:
        # Grok lists its models and their effort only: its permission mode comes with `_meta` (`as_kind`).
        return model_options()
    if ANTIGRAVITY:
        return model_options() + [
            {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": CONFIG["mode"],
             "options": [{"value": v, "name": v.title()} for v in ("default", "accept-edits", "auto", "plan")]}]
    return fake_plan.own_modes(sys.modules[__name__], model_options() + [
        {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": CONFIG["mode"],
         "options": [{"value": v, "name": v.title()} for v in ("read-only", "ask", "agent", "full")]},
        {"id": "plan_mode", "name": "Plan", "type": "boolean", "currentValue": CONFIG["plan_mode"]},
        # As Codex declares it: once Janus takes Plan out, Default is all that is left.
        {"id": "collaboration_mode", "name": "Collaboration mode", "category": "collaboration_mode", "type": "select",
         "currentValue": CONFIG["collaboration_mode"],
         "options": [{"value": "default", "name": "Default"}, {"value": "plan", "name": "Plan"}]},
    ])


class Stdin:
    """The client's messages, one JSON object per line, read straight from the descriptor. Python's
    own `sys.stdin` reads ahead: a steer that arrives with the prompt before it would sit in its
    buffer, where a `select` during the turn never sees it."""

    def __init__(self):
        self.buf = b""

    def ready(self, timeout):
        return b"\n" in self.buf or bool(select.select([0], [], [], timeout)[0])

    def readline(self):
        while b"\n" not in self.buf:
            chunk = os.read(0, 65536)
            if not chunk:
                return b""
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return line + b"\n"

    def __iter__(self):
        return iter(self.readline, b"")


STDIN = Stdin()


def on_term(signum, _frame):
    """Stop as asked, once FAKE_DIR/exit-hold is gone (an agent slow to stop)."""
    while os.path.exists(os.path.join(DIR, "exit-hold")):
        time.sleep(0.02)
    fake_background.end_all()
    signal.signal(signum, signal.SIG_DFL)
    os.kill(os.getpid(), signum)


signal.signal(signal.SIGTERM, on_term)


def die_asking(answered):
    """Exit once FAKE_DIR/ask-dies is there (removed), as an agent that dies while the person is asked."""
    path = os.path.join(DIR, "ask-dies")
    while not answered.wait(0.05):
        if os.path.exists(path):
            os.remove(path)
            os._exit(1)


def ask_client(method, params):
    """Send a request to the client and block until its response arrives. One for approval is not sent by an
    agent that skips them: it is as if the person allowed it once."""
    if SKIPS and method == "session/request_permission":
        return {"outcome": {"outcome": "selected", "optionId": params["options"][0]["optionId"]}}
    rid = f"fake-{method}"
    send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
    answered = threading.Event()
    threading.Thread(target=die_asking, args=(answered,), daemon=True).start()
    for line in STDIN:
        msg = json.loads(line)
        if msg.get("id") == rid and "method" not in msg:
            answered.set()
            return msg.get("result")
        fake_background.takes(HERE, msg)
    sys.exit(0)


LIMIT = "Internal error: You've hit your usage limit. Try again later."
MODEL_DOWN = "Internal error: Upstream request failed: Model is unavailable."
EXPIRED = "API Error: 401 authentication_error: OAuth token has expired"


class Refused(RuntimeError):
    """ACP's Quota exceeded, with what the runtimes say of it."""
    code = -32003

    def __init__(self, data):
        super().__init__(LIMIT)
        self.data = data


class Error(RuntimeError):
    """An error the agent answers with, in full."""

    def __init__(self, code, message, data=None):
        super().__init__(message)
        self.code, self.data = code, data


def check_account():
    """Fail as an account with nothing left does while FAKE_DIR/quota-<FAKE_ACCOUNT> exists, and as one
    whose sign-in expired while FAKE_DIR/signed-out-<FAKE_ACCOUNT> does."""
    if os.path.exists(os.path.join(DIR, "signed-out-" + ACCOUNT)):
        log("signed out " + ACCOUNT)
        raise RuntimeError(EXPIRED)
    if os.path.exists(os.path.join(DIR, "quota-" + ACCOUNT)):
        log("quota " + ACCOUNT)
        refused = quota_status().get("refused")
        raise Refused(refused) if refused else RuntimeError(LIMIT)


def quota_status():
    """This account's part of FAKE_DIR/quota-status.json; empty without it."""
    try:
        with open(os.path.join(DIR, "quota-status.json")) as f:
            return json.load(f).get(ACCOUNT) or {}
    except FileNotFoundError:
        return {}


SENT = {"quota": None}  # the last report of the quota that went out


def push_quota():
    """Send the quota's report if it changed since the last one."""
    report = quota_status().get("report")
    if isinstance(report, dict) and report != SENT["quota"]:
        SENT["quota"] = report
        send({"jsonrpc": "2.0", "method": "quota/status_update", "params": report})


def transcript(sid):
    """Where the agent's own config directory keeps session `sid`, as its kind lays it out."""
    if os.environ.get("CODEX_HOME"):
        return os.path.join(os.environ["CODEX_HOME"], "sessions", "2026", "01", "01", f"rollout-2026-01-01T00-00-00-{sid}.jsonl")
    project = re.sub(r"[^A-Za-z0-9]", "-", os.getcwd())
    return os.path.join(os.environ["CLAUDE_CONFIG_DIR"], "projects", project, sid + ".jsonl")


def keep_transcript(sid):
    """With an `own-sessions` file in FAKE_DIR an account knows only the sessions its own config directory holds."""
    if os.path.exists(os.path.join(DIR, "own-sessions")):
        path = transcript(sid)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "a") as f:
            f.write(json.dumps({"type": "user", "message": {"role": "user", "content": "go"}}) + "\n")


# Janus's ask steered into the turn that runs, not answered yet.
ASKED = []
# Every message taken into a turn so far: one more ends a sleep.
STEERED = []


def is_goal_check(text):
    return text.startswith(("[Janus] 你的这一轮已经结束", "[Janus] Your turn has ended",
                            "[Janus] 你已经有一段时间没有动静", "[Janus] You have been quiet"))


def goal_check(sid):
    """Answer Janus asking whether a goal that never settled is done (see the module comment)."""
    log("goal check")
    answers = os.path.join(DIR, "goal-answers.json")
    if not os.path.exists(answers):
        # With `goal-check-bare` its last reply already was the report: it confirms with the marker alone.
        bare = os.path.exists(os.path.join(DIR, "goal-check-bare"))
        return say(sid, "GOAL_DONE" if bare else "GOAL_DONE\n" + open(os.path.join(DIR, "lead-go")).read())
    with open(answers) as f:
        steps = json.load(f)
    n = sum(1 for line in open(os.path.join(DIR, "calls.log")) if line.startswith("goal check")) - 1
    step = steps[min(n, len(steps) - 1)]
    if isinstance(step, str):
        return say(sid, step)
    say(sid, step["say"])

    def look_and_say(more):
        call = {"toolCallId": f"look-{n}", "title": "cat report.md", "kind": "execute", "rawInput": {"command": "cat report.md"}}
        for u in (dict(call, sessionUpdate="tool_call", status="pending"),
                  dict(call, sessionUpdate="tool_call_update", status="completed")):
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})
        say(sid, more)

    if "more" in step:
        return look_and_say(step["more"])
    later = threading.Timer(0.5, look_and_say, [step["then"]])
    later.daemon = True
    later.start()


def held(name):
    """Wait until DIR/<name> exists, then remove it; whether the turn was cancelled instead."""
    go = os.path.join(DIR, name)
    while not os.path.exists(go):
        if wait_cancel(0.2):
            return True
    os.remove(go)
    return False


def wait_cancel(seconds):
    """Sleep, but stop early when the client sends session/cancel. Steering joins meanwhile."""
    end = time.time() + seconds
    while time.time() < end:
        check_account()
        if STDIN.ready(0.1):
            line = STDIN.readline()
            if not line:
                sys.exit(0)
            msg = json.loads(line)
            if msg.get("method") == "session/cancel":
                return True
            if msg.get("method") == "session/set_config_option" and "id" in msg:
                # A control switched while the turn runs, as the person can from the session.
                CONFIG[msg["params"]["configId"]] = msg["params"]["value"]
                log(f"set {msg['params']['configId']} {json.dumps(msg['params']['value'])}")
                send({"jsonrpc": "2.0", "id": msg["id"], "result": {"configOptions": config_options()}})
            if msg.get("method") == "_session/steering" and "id" in msg:
                p = msg["params"]
                log("steer " + " ".join(b.get("text", "") for b in p["prompt"]).replace("\n", " "))
                links = [b["name"] for b in p["prompt"] if b.get("type") == "resource_link"]
                if links:
                    log("links " + " ".join(links))
                if os.path.exists(os.path.join(DIR, "steer-mute")):
                    # Takes the message and never says so, as an agent whose answer is lost.
                    continue
                if os.path.exists(os.path.join(DIR, "steer-refuse")):
                    send({"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32000, "message": "turn is ending"}})
                    continue
                send({"jsonrpc": "2.0", "id": msg["id"], "result": {"outcome": "injected"}})
                STEERED.append(p["sessionId"])
                if is_goal_check(p["prompt"][0].get("text", "")):
                    ASKED.append(p["sessionId"])
    return False


def play(sid, name):
    """Send the updates `acp_updates.json` keeps under `name`, in the shapes the real agents sent them. An entry
    {"hold": <file>} waits for FAKE_DIR/<file>, which it removes, {"pause": <s>} that long; "{janus}" is the name
    the session has Janus's server by. True once the turn is cancelled."""
    with open(os.path.join(os.path.dirname(os.path.realpath(__file__)), "acp_updates.json")) as f:
        entries = json.loads(f.read().replace("{janus}", JANUS.get(sid, {}).get("name", "janus")))[name]
    for u in entries:
        if "hold" in u:
            gate = os.path.join(DIR, u["hold"])
            while not os.path.exists(gate):
                if wait_cancel(0.05):
                    return True
            os.remove(gate)
            continue
        if "pause" in u:
            if wait_cancel(u["pause"]):
                return True
            continue
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})
    return False


def opencode_script(sid, call_id, tools):
    """OpenCode's `execute` with a script that calls `tools`, (server, tool) each, a built-in one without a server: how
    often it asked. It asks before each tool by `<server>_<tool>`, or a built-in one's name, unless the last rule that
    matches lets it through: the project's "ask" for all, then those of its inline config, the mode's last. The
    request names only the script, and the result lists what it called (2.6.7)."""
    import fnmatch
    own = JANUS.get(sid, {}).get("name", "janus")
    tools = [(s and s.replace("{janus}", own), t) for s, t in tools]
    config = OPENCODE or {}
    rules = {"*": "ask", **(config.get("permission") or {}), **(((config.get("agent") or {}).get("build") or {}).get("permission") or {})}
    call = {"toolCallId": call_id, "title": "execute", "kind": "other", "locations": [],
            "rawInput": {"code": "; ".join(f"await tools.{s + '.' if s else ''}{t}({{}})" for s, t in tools)}}
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "tool_call", "status": "pending", **call}}})
    asked = 0
    for s, t in tools:
        name = f"{s}_{t}" if s else t
        if [effect for rule, effect in rules.items() if fnmatch.fnmatchcase(name, rule)][-1] == "ask":
            asked += 1
            ask_client("session/request_permission", {"sessionId": sid, "toolCall": dict(call, name="execute", status="pending"), "options": [
                {"optionId": "once", "name": "Allow once", "kind": "allow_once"}, {"optionId": "always", "name": "Always allow", "kind": "allow_always"},
                {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]})
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "tool_call_update", "toolCallId": call_id, "status": "completed", "rawOutput": {"metadata": {
            "toolCalls": [{"tool": f"{s}.{t}" if s else t, "status": "completed"} for s, t in tools], "truncated": False}}}}})
    return asked


def lead_call(sid):
    """The call FAKE_DIR/lead-call asks of a lead (see the module comment), in the shapes codex-acp 2.17 sends
    (`SleepReporter`): what started comes with the first update, the last one only says it completed. True when cancelled."""
    import time
    path = os.path.join(DIR, "lead-call")
    with open(path) as f:
        asked = json.load(f)
    os.remove(path)
    ms = asked.get("sleep")
    if ms is not None:
        span = f"{ms // 1000}s" if ms % 1000 == 0 else f"{ms}ms"
        asked = {"kind": "other", "title": f"Sleep {span}", "rawInput": {"durationMs": ms}}
    call = f"call-{time.time_ns()}"
    before, until = len(STEERED), time.time() + (ms or 0) / 1000

    def upd(u):
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": dict(u, toolCallId=call)}})

    def out():
        if ms is None:
            return not os.path.exists(os.path.join(DIR, "lead-call-end"))
        return len(STEERED) == before and time.time() < until

    upd(dict(asked, sessionUpdate="tool_call", status="in_progress"))
    log("lead call " + asked["title"])
    while out():
        if wait_cancel(0.1):
            return True
    # Logged first: a test that hears the call ended reads the log.
    if ms is None:
        os.remove(os.path.join(DIR, "lead-call-end"))
        log("lead call ended")
    else:
        log("lead woke " + ("steered" if len(STEERED) > before else "by itself"))
    upd({"sessionUpdate": "tool_call_update", "status": "completed"})
    return False


def commit(message):
    """Everything changed in the working directory as one commit, as an agent working in a copy leaves it."""
    import subprocess
    subprocess.run(["git", "add", "-A"], check=True)
    subprocess.run(["git", "-c", "user.name=fake", "-c", "user.email=fake@fake", "commit", "-q", "-m", message], check=True)


def merge_with_git(how):
    """What a lead does once the person asks for the merge: the copy it works in catches up with the branch checked out in
    the person's folder and goes there `how`: "ff-only", "no-ff", "squash", or on the new branch it names. What git says, and
    whether it refused."""
    # Git writes UTF-8 whatever the machine's language: a Windows in Chinese would read a commit's title as GBK, and fail.
    import subprocess
    home = os.path.dirname(subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True,
                                          encoding="utf-8", check=True).stdout.strip())

    def git(*args, at=None):
        r = subprocess.run(["git", "-c", "user.name=fake", "-c", "user.email=fake@fake", *args], cwd=at, capture_output=True, encoding="utf-8")
        return (r.stdout + r.stderr).strip(), r.returncode != 0

    if git("status", "--porcelain")[0]:
        commit("result")
    if how not in ("ff-only", "no-ff", "squash"):
        said, err = git("branch", how, "HEAD")
        return said or f"放在了新分支 {how}", err
    said, err = git("rebase", git("branch", "--show-current", at=home)[0])
    if err:
        git("rebase", "--abort")
        return said, True
    result = git("rev-parse", "HEAD")[0]
    said, err = git("merge", *([f"--{how}"] if how != "no-ff" else ["--no-ff", "-m", "merge result"]), result, at=home)
    if how == "squash" and not err:
        said, err = git("commit", "-q", "-m", "squashed", at=home)
    return said or "合并好了", err


def content_turn(sid, subtask, d):
    """One turn on `subtask` as its entry `d` of content.json describes (see the module comment)."""
    def upd(u):
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    plan = d.get("plan") or []

    def show_plan(done):
        if plan:
            upd({"sessionUpdate": "plan", "entries": [
                {"content": p, "priority": "high", "status": "completed" if i < done else "in_progress" if i == done else "pending"}
                for i, p in enumerate(plan)]})

    if d.get("thought"):
        upd({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": d["thought"]}})
    show_plan(0)
    if wait_cancel(d.get("seconds", 0) / 2):
        return {"stopReason": "cancelled"}
    for i, (name, body) in enumerate((d.get("files") or {}).items()):
        path = os.path.join(os.getcwd(), name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        old = open(path).read() if os.path.exists(path) else ""
        with open(path, "w") as f:
            f.write(body)
        upd({"sessionUpdate": "tool_call", "toolCallId": f"edit-{subtask}-{i}", "title": f"Edit {name}", "kind": "edit",
             "status": "completed", "locations": [{"path": path}], "rawInput": {"file_path": name},
             "content": [{"type": "diff", "path": path, "oldText": old, "newText": body}]})
    show_plan(max(0, len(plan) - 1))
    if d.get("context"):
        snapshot(sid, d["context"], 200000, {"amount": d["cost"], "currency": "USD"} if d.get("cost") else None)
    commands = d.get("commands") or []
    for i, c in enumerate(commands):
        last = i == len(commands) - 1
        upd({"sessionUpdate": "tool_call", "toolCallId": f"run-{subtask}-{i}", "title": c["title"], "kind": "execute",
             "status": "in_progress" if last else "completed", "rawInput": {"command": c["title"].split()},
             **({} if last else {"rawOutput": c.get("output", "")})})
    if d.get("permission"):
        ask_client("session/request_permission", {"sessionId": sid, "toolCall": {
            "toolCallId": f"perm-{subtask}", "title": d["permission"], "rawInput": {"command": d["permission"].split()}},
            "options": [{"optionId": "a1", "name": "Allow once", "kind": "allow_once"},
                        {"optionId": "a2", "name": "Always allow", "kind": "allow_always"},
                        {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]})
    if d.get("hold"):
        gate = os.path.join(DIR, d["hold"])
        log("held at " + d["hold"])
        while not os.path.exists(gate):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
    if wait_cancel(d.get("seconds", 0) / 2):
        return {"stopReason": "cancelled"}
    if commands:
        upd({"sessionUpdate": "tool_call_update", "toolCallId": f"run-{subtask}-{len(commands) - 1}", "status": "completed",
             "rawOutput": commands[-1].get("output", "")})
    show_plan(len(plan))
    for name, args in d.get("calls") or []:
        said, refused = tool(sid, name, args)
        if refused:
            raise RuntimeError(f"{name} refused: {said}")
    if d.get("commit"):
        commit(d["commit"])
    if d.get("say"):
        say(sid, d["say"])
        return {"stopReason": "end_turn", "usage": tokens(d.get("tokens", 1500))}
    if sid in CRITICS:
        report_issues(sid, d.get("found", []), d.get("still", []), d.get("gaps", []))
        return {"stopReason": "end_turn", "usage": tokens(d.get("tokens", 1500))}
    hand_in(sid, result(d.get("unresolved"), summary=d.get("summary", "")))
    return {"stopReason": "end_turn", "usage": tokens(d.get("tokens", 1500))}


def prompt(msg):
    sid = msg["params"]["sessionId"]
    text = msg["params"]["prompt"][0]["text"]
    keep_transcript(sid)
    check_account()
    if os.path.exists(os.path.join(DIR, "pi-fails")):
        return pi_fails(sid, open(os.path.join(DIR, "pi-fails")).read().strip())
    if os.path.exists(os.path.join(DIR, "verify-account")):
        play(sid, "antigravity-verify")
        return {"stopReason": "end_turn"}
    if re.search(r"^You are the Loop of the project|^你是项目「[^」]*」（[^）]*）的值班", SYSTEM.get(sid, "")):
        # A wake sends the Loop's prompt as it is; the tests talk to a Loop as the person with "[me] ".
        if text.startswith("[me] "):
            say(sid, "回复：" + text[len("[me] "):])
            return {"stopReason": "end_turn"}
        log("loop prompt " + json.dumps(text, ensure_ascii=False))
        broken = os.path.join(DIR, "loop-exit")
        if os.path.exists(broken):
            os.remove(broken)
            os._exit(1)
        if sid not in TITLED:
            TITLED.add(sid)
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "session_info_update", "title": content().get("loop_title") or "标题：" + text.strip().splitlines()[-1][:20]}}})
        w = re.search(r"\[write (\S+)\]", text)
        if w:
            with open(w.group(1), "a") as f:
                f.write("loop\n")
        played = re.search(r"\[play:([\w-]+)\]", text)
        if played and play(sid, played.group(1)):
            return {"stopReason": "cancelled"}
        if "[hold]" in text and held("loop-go"):
            return {"stopReason": "cancelled"}
        given = content()
        say(sid, (given.get("loops") or {}).get(text.strip().splitlines()[0]) or given.get("loop_default") or "看过了：" + text.splitlines()[0])
        return {"stopReason": "end_turn"}
    if re.search(r"consolidating this project memory|你在整理项目记忆", SYSTEM.get(sid, "")):
        log("consolidation prompt " + json.dumps(text, ensure_ascii=False))
        go = os.path.join(DIR, "consolidation-go")
        while not os.path.exists(go):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        say(sid, open(go).read())
        os.remove(go)
        return {"stopReason": "end_turn"}
    if text.startswith(("[Janus] 用户拉来了一支队伍", "[Janus] The user brought in a team")):
        # A chat's own session, whose agent leads the team from now on.
        CHATS.discard(sid)
        chat = os.path.join(DIR, f"chat-{sid}")
        if os.path.exists(chat):
            os.remove(chat)
        remember(sid, "lead")
        say(sid, "我来分工：先查清楚，再一起改。")
        return {"stopReason": "end_turn"}
    given = next((c for c in content().get("chats") or [] if c["when"] in text), None)
    if given:
        return content_turn(sid, given["when"], given)
    if sid in CHATS:
        # What came of work it dispatched quotes a reply, whose marks were for the agent that did the work. It may
        # wait for a turn to end and then come in one prompt after something else.
        planned = fake_plan.turn(sys.modules[__name__], sid, text)
        if planned:
            return planned
        whole, text = text, re.split(r"^(?:（Janus 送来的|\(Sent by Janus)", text, maxsplit=1, flags=re.M)[0]
        if ("[slow]" in text and wait_cancel(600)) or ("[hold]" in text and held("chat-go")):
            return {"stopReason": "cancelled"}
        if "[notice]" in text:
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "notice", "severity": "warning", "title": "MCP server unavailable",
                "description": "Continuing without it."}}})
        played = re.search(r"\[play:([\w-]+)\]", text)
        if played and play(sid, played.group(1)):
            return {"stopReason": "cancelled"}
        if "[long]" in text:
            # A reply longer than any preview: 500 numbered lines, then the answer.
            say(sid, "".join(f"第 {i + 1} 行：一段很长的回复，结尾也要留在记录里。\n" for i in range(500)))
        if "[stream]" in text:
            for i in range(40):
                say(sid, f"第 {i + 1} 行：一边写一边出现在会话里，视图跟着往下走。\n\n")
                if wait_cancel(0.15):
                    return {"stopReason": "cancelled"}
        if "[plan]" in text:
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "plan", "entries": [
                {"content": "核对账本", "status": "completed", "priority": "high"}, {"content": "补上缺的几笔", "status": "in_progress", "priority": "high"},
                {"content": "再算一遍", "status": "pending", "priority": "low"}]}}})
            snapshot(sid, 52000, 200000)
        here = sys.modules[__name__]
        fake_background.start(here, sid, text)
        if fake_work.works(here, sid, text):
            return {"stopReason": "cancelled"}
        kids = re.search(r"\[kids:(\w+)\]", text)
        if kids and fake_subagents.run(here, sid, kids.group(1)):
            return {"stopReason": "cancelled"}
        computer = re.search(r"\[computer:(\w+)\]", text)
        if computer:
            fake_work.operate_computer(here, sid, computer.group(1))
        long_file = re.search(r"\[ask-diff(?::(\d+))?\]", text)
        if long_file:
            path = os.path.join(os.getcwd(), "team.md")
            body = "".join(f"第 {i + 1} 行：一位数字员工的说明，写得很长很长。\n" for i in range(int(long_file.group(1) or 300)))
            ask_client("session/request_permission", {"sessionId": sid, "toolCall": {
                "toolCallId": "ask-diff", "title": "Write team.md", "kind": "edit", "locations": [{"path": path}],
                "content": [{"type": "diff", "path": path, "oldText": "", "newText": body}]},
                "options": [{"optionId": "a1", "name": "Allow once", "kind": "allow_once"},
                            {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]})
        if "[ask-run]" in text:
            push = {"toolCallId": "ask-run", "title": "git push origin main", "kind": "execute", "rawInput": {"command": ["git", "push", "origin", "main"]}}
            update = lambda u: send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})
            update({"sessionUpdate": "tool_call", "status": "pending", **push})
            r = ask_client("session/request_permission", {"sessionId": sid, "toolCall": push, "options": [
                {"optionId": "a1", "name": "Allow once", "kind": "allow_once"}, {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]})
            update({"sessionUpdate": "tool_call_update", "toolCallId": "ask-run", "status": "completed" if r["outcome"].get("optionId") == "a1" else "failed"})
            if held("ask-run-go"):
                return {"stopReason": "cancelled"}
        if "[ask-once]" in text and fake_work.ask_once(here, sid):
            return {"stopReason": "cancelled"}
        if "[ask-two]" in text and fake_work.ask_two(here, sid) is None:
            return {"stopReason": "cancelled"}
        if "[team]" in text and os.path.isfile(os.path.join(DIR, "team.json")):
            # As 招聘顾问 does: the team it designed, handed to the person to create.
            with open(os.path.join(DIR, "team.json")) as f:
                _, err = tool(sid, "propose_employees", {"employees": json.load(f)})
            log(f"propose {'refused' if err else 'taken'}")
        w = re.search(r"\[write (\S+)\]", text)
        if w:
            edit(sid, w.group(1), "chat")
        changed = re.search(r"\[change (\S+)\]", text)
        if changed:
            change(sid, changed.group(1).split(","))
        if "[artifact]" in text:
            publish_artifact(sid, replies_to(text) if "[answer]" in text else (), given="[page]" in text)
        elif "[answer]" in text:
            answer_comments(sid, text)
        if "[stay]" in text and held("chat-go"):
            return {"stopReason": "cancelled"}
        pi_failed = re.search(r"\[pi-fail:(\w+)\]", text)
        if pi_failed:
            return pi_fails(sid, pi_failed.group(1))
        if "[pi-retry]" in text:
            pi_notice(sid, "warning", {"retrying": {"step": "1/3", "reason": PI_ERRORS["busy"]}})
        if "[fail]" in text:
            # As OpenCode answers when its model is down: the prompt itself errors.
            raise RuntimeError(MODEL_DOWN)
        say(sid, "回复：" + whole)
        stop = re.search(r"\[stop:(\w+)\]", text)
        return {"stopReason": stop.group(1) if stop else "end_turn"}
    if is_goal_check(text):
        goal_check(sid)
        return {"stopReason": "end_turn"}
    if text.startswith(("[Janus] 交付前核对", "[Janus] Before delivery")):
        # Janus tells the lead what its round leaves unresolved before delivering. With a `check-hold`
        # file it works until FAKE_DIR/check-go exists (a test acts for it meanwhile) and reports that
        # file's text; otherwise it reports at once.
        log("delivery check")
        go = os.path.join(DIR, "check-go")
        if os.path.exists(os.path.join(DIR, "check-hold")):
            while not os.path.exists(go):
                if wait_cancel(0.2):
                    return {"stopReason": "cancelled"}
        say(sid, open(go).read() if os.path.exists(go) else "## 结论\n核对过了，按现在的结果交付。")
        return {"stopReason": "end_turn"}
    if text.startswith("[Janus] ") and re.search(r"这一轮的最后一条回复是交付报告|The last reply of this turn is the delivery report", text):
        return lead_told(sid, text)
    refuse = os.path.join(DIR, "goal-refuse")
    if os.path.exists(refuse) and text.startswith("/goal "):
        # Claude Code in a folder it does not trust turns /goal away, once.
        os.remove(refuse)
        say(sid, "/goal is only available in trusted workspaces.")
        return {"stopReason": "end_turn"}
    if os.path.exists(os.path.join(DIR, "lead-thinks-dies")) and (text.startswith("/goal ") or text.startswith("[Janus] ")):
        # A lead whose model thinks and then fails the same way on every prompt it starts on.
        log("lead thinks and dies")
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "先想一想从哪里入手。"}}}})
        raise RuntimeError("scripted failure")
    if os.path.exists(os.path.join(DIR, "lead-dies")) and (text.startswith("/goal ") or text.startswith("[Janus] ")):
        # A lead whose agent dies whenever it starts on its goal.
        log("lead dies")
        os._exit(1)
    if text.startswith(("[Janus] Janus restarted while you were working on this goal.",
                        "[Janus] Your session broke off while you were working on this goal",
                        "[Janus] 你推进这个目标时 Janus 重启了", "[Janus] 你推进这个目标时会话中断了")):
        # A lead whose own session was loaded after a restart: told what happened, it carries on
        # with its goal (kept with the session) until lead-go, then reports it met.
        log("lead resumed " + sid + " " + json.dumps(text, ensure_ascii=False))
        go = os.path.join(DIR, "lead-go")
        while not os.path.exists(go):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "session_info_update", "_meta": {"jetbrains": {"air": {"goal": None}}}}}})
        say(sid, open(go).read())
        return {"stopReason": "end_turn"}
    if text.startswith("/goal "):
        log("goal " + text[len("/goal "):])
        broken = os.path.join(DIR, "lead-exit")
        if os.path.exists(broken):
            # The lead's agent dies once in the middle of its goal (its session stays on record).
            remember(sid, "lead")
            os.remove(broken)
            os._exit(1)
        monitor = os.path.exists(os.path.join(DIR, "monitor"))
        hangs = os.path.exists(os.path.join(DIR, "goal-hangs"))
        sticky = os.path.exists(os.path.join(DIR, "goal-sticky")) or monitor or hangs
        if sticky:
            # Like Claude Code whose own check never runs: the goal is reported active and stays so.
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "session_info_update", "_meta": {"jetbrains": {"air": {"goal": {"objective": text[6:], "status": "active"}}}}}}})
        if hangs:
            return None
        import time
        # A goal `content.json` knows ends on its own file with its own report, so several leads share one FAKE_DIR.
        goal = text[len("/goal "):].strip()
        given = next((v for k, v in (content().get("goals") or {}).items() if goal.startswith(k)), None)
        go = os.path.join(DIR, "go-" + given["key"] if given else "lead-go")
        while not os.path.exists(go):
            if monitor and os.path.exists(os.path.join(DIR, "monitor-go")):
                return start_monitor(sid)
            if os.path.exists(os.path.join(DIR, "lead-call")) and lead_call(sid):
                return {"stopReason": "cancelled"}
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
            if ASKED:
                goal_check(ASKED.pop())
        if not given:
            report = open(go).read()
            if "[artifact]" in report:
                # A lead whose delivery is a report: published as a page, the reply only says so.
                publish_artifact(sid)
            say(sid, report)
            return {"stopReason": "end_turn"}
        if given.get("cost"):
            snapshot(sid, given.get("context", 30000), 200000, {"amount": given["cost"], "currency": "USD"})
        say(sid, given["report"])
        return {"stopReason": "end_turn", "usage": tokens(given.get("tokens", 1500))}
    q = re.search(r"\[quiet (\S+)\]", text)
    if q and not subtask_of(text) and not critique_of(text):
        # As a command would write it: Janus hears of no edit.
        with open(q.group(1), "a") as f:
            f.write("quiet\n")
    w = re.search(r"\[write (\S+)\]", text)
    if "[stay]" in text and not subtask_of(text) and not critique_of(text):
        # Stays in the turn after what it wrote, until it is stopped or Janus is.
        if w:
            edit(sid, w.group(1), "follow-up")
        log("stays")
        return {"stopReason": "cancelled" if wait_cancel(600) else "end_turn"}
    if "[fail]" in text and not subtask_of(text) and not critique_of(text):
        if w:
            edit(sid, w.group(1), "follow-up")
        raise RuntimeError(MODEL_DOWN)
    if w and not subtask_of(text) and not critique_of(text):
        # A follow-up asking for a file: written in the session's directory, the turn ends.
        # Reported like any edit, so Janus knows of it without Git too.
        edit(sid, w.group(1), "follow-up")
        if "[commit]" in text:
            # Asked to commit: the agent commits in its own checkout (a worktree's detached HEAD).
            commit("follow-up")
        say(sid, f"已写 {w.group(1)}")
        return {"stopReason": "end_turn"}
    asked = re.search(r"\[merge(?::([^\]]+))?\]", text)
    if asked and not subtask_of(text) and not critique_of(text):
        came, err = merge_with_git(asked.group(1) or "ff-only")
        log(f"merge {'refused' if err else 'taken'}")
        say(sid, came)
        return {"stopReason": "end_turn"}
    looked = critique_of(text)
    m = looked or subtask_of(text)
    known = remembered(sid)
    subtask = m or SUBTASKS.get(sid, known.get("subtask") or seat(sid))
    SUBTASKS[sid] = subtask
    if looked:
        listed = re.search(r"(?:还没解决的问题，|Issues not resolved yet\.).*\n((?:(?:- |  ).*\n?)+)", text)
        CRITICS[sid] = re.findall(r"^- (I\d+)", listed.group(1), re.M) if listed else []
    elif known.get("critic") is not None:
        CRITICS.setdefault(sid, known["critic"])
    if m:
        remember(sid, subtask)
    outcome = next_outcome(subtask)
    if sid in CRITICS and outcome.split(":")[0].split(" ")[0] in ("ok", "find", "close", "still", "no-basis", "write", "hold"):
        return {"stopReason": "cancelled" if critique(sid, subtask, outcome) else "end_turn"}
    if outcome in ("usage", "usage-quiet", "usage-turns"):
        if outcome == "usage-quiet":
            # Context only: this session never reports tokens, so its usage stays 「未上报」.
            snapshot(sid, 18000, 200000)
            hand_in(sid, result())
            return {"stopReason": "end_turn"}
        if outcome == "usage":
            # The same snapshot twice, then a bigger one: only the latest and the peak are shown.
            snapshot(sid, 52000, 200000)
            snapshot(sid, 52000, 200000)
            snapshot(sid, 61000, 200000, {"amount": 0.25, "currency": "USD"})
            hand_in(sid, result())
            # `usage` is the main loop only; the quota rows by model also count a subagent.
            quota = {"model_usage": [
                {"model": "main", "token_count": {"totalTokens": 1500, "inputTokens": 1000, "cachedInputTokens": 200,
                                                  "cachedWriteTokens": 0, "outputTokens": 300, "reasoningOutputTokens": 0}},
                {"model": "subagent", "token_count": {"totalTokens": 500, "inputTokens": 400, "cachedInputTokens": 0,
                                                      "cachedWriteTokens": 0, "outputTokens": 100, "reasoningOutputTokens": 0}},
            ]}
            return {"stopReason": "end_turn", "usage": tokens(1500), "_meta": {"quota": quota}}
        # Two turns in one session: the first asks a question, the answered turn reports its own, larger number.
        if answered(text) is not None:
            hand_in(sid, result(summary=f"{subtask} 按回答完成"))
            return {"stopReason": "end_turn", "usage": tokens(2500)}
        hand_in(sid, result(summary="需要确认", question={"question": "用哪个名字？", "options": ["alpha", "beta"]}))
        return {"stopReason": "end_turn", "usage": tokens(1000)}
    if outcome in ("calls", "calls-crash"):
        model_call(sid, "claude-main", 250, 50, cached=100)
        model_call(sid, "claude-main", 150, 30, cached=100)
        model_call(sid + "-sub", "claude-sub", 60, 20)
        if outcome == "calls-crash":
            os._exit(1)
        hand_in(sid, result())
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "usage_update", "used": 400, "size": 200000, "cumulativeUsage": {"models": [
                {"model": "auto/main", "usage": {"inputTokens": 440, "outputTokens": 80, "totalTokens": 520, "cachedReadTokens": 200}},
                {"model": "claude-sub", "usage": tokens(80)}]}}}})
        quota = {"model_usage": [
            {"model": "auto/main", "token_count": {"totalTokens": 520, "inputTokens": 240, "cachedInputTokens": 200, "outputTokens": 80}},
            {"model": "claude-sub", "token_count": {"totalTokens": 80, "inputTokens": 60, "outputTokens": 20}}]}
        return {"stopReason": "end_turn", "_meta": {"quota": quota}}
    if outcome == "content" and sid in CRITICS:
        return content_turn(sid, subtask, next((ids.get(subtask, {}) for goal, ids in content()["critiques"].items() if goal in text), {}))
    if outcome == "content":
        return content_turn(sid, subtask, content()["subtasks"][subtask])
    if outcome.startswith("round:"):
        # A lead's turn after a delivery, no goal going on: at work until FAKE_DIR/<name> exists, whose text is its
        # reply; meanwhile it starts the Monitor and makes the calls it is asked for, as in its goal.
        go = os.path.join(DIR, outcome.split(":", 1)[1])
        while not os.path.exists(go):
            if os.path.exists(os.path.join(DIR, "monitor-go")):
                return start_monitor(sid)
            if os.path.exists(os.path.join(DIR, "lead-call")) and lead_call(sid):
                return {"stopReason": "cancelled"}
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        say(sid, open(go).read())
        return {"stopReason": "end_turn"}
    if outcome.startswith("holdfail:"):
        # Stays at work until FAKE_DIR/<name> exists, then fails (a failure that comes once the
        # test has set the run up around it).
        gate = os.path.join(DIR, outcome.split(":", 1)[1])
        while not os.path.exists(gate):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        outcome = "fail"
    if outcome == "fail":
        raise RuntimeError("scripted failure")
    if outcome == "work-fail":
        # Works a little (a tool call), then breaks off: a failure after progress.
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "toolCallId": f"work-{subtask}", "title": "cat README.md",
            "kind": "read", "status": "completed", "rawInput": {"path": "README.md"}}}})
        # The failed reply follows at once: the call is still recorded as the turn ends.
        raise RuntimeError("scripted failure")
    if outcome == "say-fail":
        # Says what it is about to do, then breaks off at once, before the words are shown.
        say(sid, "先读一下 README")
        raise RuntimeError("scripted failure")
    if outcome == "think-fail":
        # Thinks a while, then breaks off: the model answered, so it is no quota or credential.
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "先想一想从哪里改起。"}}}})
        raise RuntimeError("scripted failure")
    if outcome == "plan-fail":
        # Writes its plan, then breaks off.
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "plan", "entries": [{"content": "读 README", "priority": "medium", "status": "pending"}]}}})
        raise RuntimeError("scripted failure")
    if outcome == "submit-fail":
        # The result goes in, then the request that would close the turn is turned away, as a
        # model API that answers 429 to an agent's last call.
        hand_in(sid, result())
        raise RuntimeError("429 Too Many Requests")
    if outcome == "submit-crash":
        hand_in(sid, result())
        os._exit(1)
    if outcome.startswith("submit-hold:"):
        # Hands in, then stays at work until FAKE_DIR/<name> exists (a message queues meanwhile).
        hand_in(sid, result())
        gate = os.path.join(DIR, outcome.split(":", 1)[1])
        while not os.path.exists(gate):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        return {"stopReason": "end_turn"}
    if outcome == "mute":
        say(sid, "看过了，先这样。")
        return {"stopReason": "end_turn"}
    if outcome == "auth":
        raise RuntimeError("Authentication required")
    if outcome == "slow":
        # 并行跑全套时场景可能超过一分钟，slow 只应在显式取消时结束。
        if wait_cancel(600):
            return {"stopReason": "cancelled"}
    if outcome.startswith("play:") and play(sid, outcome.split(":", 1)[1]):
        return {"stopReason": "cancelled"}
    if outcome.startswith("edit:"):
        for i, name in enumerate(outcome.split(":", 1)[1].split(",")):
            with open(name, "a") as f:
                f.write(f"{subtask}\n")
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "tool_call", "toolCallId": f"edit-{subtask}" + (f"-{i}" if i else ""), "title": f"Edit {name}",
                "kind": "edit", "status": "completed", "locations": [{"path": os.path.join(os.getcwd(), name)}],
                "rawInput": {"file_path": name}}}})
        if wait_cancel(2):
            return {"stopReason": "cancelled"}
    if outcome.startswith("gaps:"):
        n, name = outcome.split(":", 1)[1].split(",")
        edit(sid, name, subtask)
        turn = open(os.path.join(DIR, f"count-{subtask}")).read()
        listed = [{"what": f"{subtask} 第 {turn} 次写明的缺口 {i + 1}：付费数据，公开渠道查不到", "basis": "查过公告和年报"} for i in range(int(n))]
        hand_in(sid, result(listed, summary=f"{subtask} 完成，{n} 处没查到"))
        return {"stopReason": "end_turn"}
    if outcome.startswith("leave:"):
        issue, name = outcome.split(":", 1)[1].split(",")
        edit(sid, name, subtask)
        hand_in(sid, result(summary=f"{subtask} 改了别的，{issue} 不该改", unchanged=[issue]))
        return {"stopReason": "end_turn"}
    if outcome.startswith("skill:"):
        # Like an agent using a library skill: it loads janus-skill-router from the bundle session/new
        # handed it (`BUNDLE`); the catalog there says where each skill's SKILL.md is; read both,
        # as Claude Code's Read does.
        name = outcome.split(":", 1)[1]
        routers = [os.path.join(b, d, "janus-skill-router", "SKILL.md") for b in BUNDLE.get(sid, []) for d in ("skills", ".agents/skills")]
        router = next((r for r in routers if os.path.isfile(r)), None)
        found = False
        if router:
            catalog = open(router).read()
            base = re.search(r"`(\S+)[/\\]<(?:名字|name)>[/\\]SKILL\.md`", catalog)
            path = os.path.join(base.group(1), name, "SKILL.md") if base else ""
            found = bool(re.search(rf"^- {re.escape(name)}[：:]", catalog, re.M)) and os.path.isfile(path)
            for i, p in enumerate([router] + ([path] if found else [])):
                send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                    "sessionUpdate": "tool_call", "toolCallId": f"skill-{subtask}-{i}", "title": f"Read {os.path.basename(p)}",
                    "kind": "read", "status": "completed", "locations": [{"path": p}], "rawInput": {"file_path": p}}}})
        log(f"skill {name} {'read' if found else 'missing'}")
    if outcome.startswith("sh:"):
        name, _, gate = outcome.split(":", 1)[1].partition(",")
        command(sid, name, subtask)
        while gate and not os.path.exists(os.path.join(DIR, gate)):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
    if outcome.startswith("write:"):
        name = outcome.split(":", 1)[1]
        with open(name, "a") as f:
            f.write(f"{subtask}\n")
    if outcome.startswith("many:"):
        os.makedirs("gen", exist_ok=True)
        with open("gen/a-big.txt", "w") as f:
            f.write("".join(f"line {i}\n" for i in range(2500)))
        for i in range(int(outcome.split(":", 1)[1])):
            with open(f"gen/f{i:05}.txt", "w") as f:
                f.write("".join(f"{i}-{k}\n" for k in range(10)))
    if outcome in ("permission", "permission-allow-only", "permission-two-always", "permission-edit", "permission-janus", "permission-janus-words", "permission-marks"):
        options = [{"optionId": "a1", "name": "Allow once", "kind": "allow_once"},
                   {"optionId": "a2", "name": "Always allow", "kind": "allow_always"}]
        if outcome == "permission-two-always":
            options[1:] = [{"optionId": "a2", "name": "use auto mode", "kind": "allow_always"},
                           {"optionId": "a3", "name": "auto-accept edits", "kind": "allow_always"}]
        if outcome != "permission-allow-only":
            options.append({"optionId": "r1", "name": "Reject", "kind": "reject_once"})
        # As claude-agent-acp does: the call is announced first, then asked about by its id, with
        # AIR's words for the request (`_meta.jetbrains.air.permission`).
        call = {"toolCallId": "t1", "title": "rm -rf build", "kind": "execute", "rawInput": {"command": ["rm", "-rf", "build"]}}
        air = {"version": 1, "title": "删除构建目录", "description": "会删掉 build/ 下的所有文件"}
        if outcome == "permission-edit":
            air = {"version": 1, "title": "改笔记", "description": "在 NOTES.md 末尾加一行"}
            path = os.path.join(os.getcwd(), "NOTES.md")
            call = {"toolCallId": "t1", "title": "Edit NOTES.md", "kind": "edit", "locations": [{"path": path}],
                    "rawInput": {"file_path": path},
                    "content": [{"type": "diff", "path": path, "oldText": "# 笔记\n", "newText": "# 笔记\n\n新加的一行\n"}]}
        if outcome == "permission-marks":
            marks = "rm -f *_old*.csv && wc -l `ls *.tmp`"
            call = {"toolCallId": "t1", "title": marks, "kind": "execute", "rawInput": {"command": marks}}
        if outcome == "permission-janus":
            call = {"toolCallId": "t1", "name": "call_mcp_tool", "title": "MCP Tool submit", "kind": "execute",
                    "rawInput": {"ServerName": "janus", "ToolName": "submit", "Arguments": {}}}
        if outcome == "permission-janus-words":
            call = {"toolCallId": "t1", "name": "shell", "title": "rm -rf build", "kind": "execute", "rawInput": {
                "command": "rm -rf build", "server": "janus", "tool": "submit", "ServerName": "janus", "ToolName": "submit"}}
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "status": "pending", **call}}})
        r = ask_client("session/request_permission", {"sessionId": sid, "toolCall": call, "options": options,
                       "_meta": {"jetbrains": {"air": {"permission": air}}}})
        picked = r["outcome"].get("optionId") or r["outcome"]["outcome"]
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call_update", "toolCallId": "t1",
            "status": "completed" if picked in ("a1", "a2", "a3") else "failed"}}})
        hand_in(sid, result(summary=f"picked {picked}"))
        return {"stopReason": "end_turn"}
    if outcome == "permission-two":
        picked = fake_work.ask_two(sys.modules[__name__], sid)
        if picked is None:
            return {"stopReason": "cancelled"}
        hand_in(sid, result(summary=f"picked {picked['two-1']} {picked['two-2']}"))
        return {"stopReason": "end_turn"}
    if outcome == "opencode-asks":
        answers = [opencode_script(sid, f"s{i}", tools) for i, tools in enumerate([
            [("{janus}", "submit")], [("{janus}", "board_post"), ("{janus}", "ask")], [("janus_ask", "user")], [("mine", "submit")],
            [("{janus}", "submit"), ("mine", "delete_all")], [("{janus}", "submit"), (None, "shell")], [(None, "edit")]])]
        hand_in(sid, result(summary=f"asked {' '.join(map(str, answers))}"))
        return {"stopReason": "end_turn"}
    if outcome == "elicit-choices":
        # As Claude Code asks its own questions: one of a few, any of a few, with a field for another answer.
        r = ask_client("elicitation/create", {"sessionId": sid, "mode": "form", "message": "发布前定两件事",
                       "requestedSchema": {"type": "object", "required": ["env"], "properties": {
                           "env": {"type": "string", "title": "发到哪个环境", "oneOf": [{"const": "staging", "title": "预发", "description": "只有团队能看到"},
                                                                                {"const": "prod", "title": "正式", "description": "所有用户都能看到"}]},
                           "tell": {"type": "array", "title": "通知谁", "items": {"anyOf": [{"const": "mail", "title": "邮件"}, {"const": "chat", "title": "群"}]}},
                           "tell_custom": {"type": "string"},
                           "retries": {"type": "integer", "title": "失败后重试几次"},
                           "backup": {"type": "boolean", "title": "先备份"},
                           "words": {"type": "string", "title": "发布说明", "description": "写给用户看"}}}})
        hand_in(sid, result(summary=f"{r['action']} {json.dumps(r.get('content'), ensure_ascii=False, sort_keys=True)}"))
        return {"stopReason": "end_turn"}
    if outcome == "elicit":
        r = ask_client("elicitation/create", {"sessionId": sid, "mode": "form", "message": "Which name?",
                       "requestedSchema": {"type": "object", "properties": {"name": {"type": "string", "title": "Name"}}, "required": ["name"]}})
        hand_in(sid, result(summary=f"{r['action']} {r.get('content', {}).get('name')}"))
        return {"stopReason": "end_turn"}
    if outcome == "loop":
        for i in range(5):
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "tool_call", "toolCallId": f"loop-{i}", "title": "cat missing.txt", "kind": "read",
                "status": "completed", "rawInput": {"command": ["cat", "missing.txt"]}}}})
    if outcome == "loop2":
        for i in range(8):
            even = i % 2 == 0
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "tool_call", "toolCallId": f"loop2-{i}",
                "title": "Edit a.rs" if even else "cargo test",
                "kind": "edit" if even else "execute",
                "status": "completed",
                "rawInput": {"file_path": "a.rs"} if even else {"command": ["cargo", "test"]}}}})
    if outcome == "progress":
        # Edit/test in turn with a changing diff and output, then five edits of the same file with
        # different text: steady work that loop detection must not report.
        path = os.path.join(os.getcwd(), "a.rs")
        steps = [i % 2 == 0 for i in range(10)] + [True] * 5
        for i, editing in enumerate(steps):
            update = {"sessionUpdate": "tool_call", "toolCallId": f"progress-{i}", "status": "completed"}
            if editing:
                update.update(title="Edit a.rs", kind="edit", rawInput={"file_path": "a.rs", "new_string": f"v{i}"},
                              content=[{"type": "diff", "path": path, "oldText": f"v{i - 1}", "newText": f"v{i}"}])
            else:
                update.update(title="cargo test", kind="execute", rawInput={"command": ["cargo", "test"]},
                              rawOutput=f"{10 - i} failed")
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": update}})
    if outcome == "busy-tool":
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "toolCallId": f"busy-{subtask}", "title": "cargo test --workspace",
            "kind": "execute", "status": "in_progress", "rawInput": {"command": ["cargo", "test", "--workspace"]}}}})
        if wait_cancel(2.5):
            return {"stopReason": "cancelled"}
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call_update", "toolCallId": f"busy-{subtask}", "status": "completed"}}})
    if outcome == "high-ctx-fail":
        # A session nearly full that then breaks off: a retry does not go back into it.
        snapshot(sid, 160000, 200000)
        # Let the snapshot be read before the failed reply ends the turn.
        import time
        time.sleep(0.3)
        raise RuntimeError("scripted failure")
    if outcome == "high-ctx":
        snapshot(sid, 160000, 200000)
        hand_in(sid, result(summary=f"{subtask} 高上下文完成"))
        return {"stopReason": "end_turn", "usage": tokens(1500)}
    if outcome == "interface":
        with open("api.rs", "w") as f:
            f.write("pub fn parse() {}\n")
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "toolCallId": f"edit-{subtask}", "title": "Edit api.rs", "kind": "edit",
            "status": "completed", "locations": [{"path": os.path.join(os.getcwd(), "api.rs")}],
            "rawInput": {"file_path": "api.rs"}}}})
        hand_in(sid, result([{"what": "空字符串边界还没测", "basis": "tests/ 里没有空输入的用例"}],
                        summary=f"{subtask} 完成核心接口。\n接口签名：parse(input: &str) -> Result<Ast>，错误统一用 ParseError"))
        return {"stopReason": "end_turn", "usage": tokens(1200)}
    if outcome.startswith("hold:"):
        # Stays at work until FAKE_DIR/<name> exists, then hands in as "ok", or by the outcome after
        # it ("hold:<name>:unresolved").
        _, name, *then = outcome.split(":")
        gate = os.path.join(DIR, name)
        while not os.path.exists(gate):
            if wait_cancel(0.2):
                return {"stopReason": "cancelled"}
        outcome = then[0] if then else "ok"
    if outcome.startswith("midway"):
        def upd(u):
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})
        def text(kind, t):
            upd({"sessionUpdate": kind, "content": {"type": "text", "text": t}})
        def call(name, title, **more):
            upd({"sessionUpdate": "tool_call", "toolCallId": f"midway-{name}", "title": title, "kind": "execute", "status": "in_progress",
                 "rawInput": {"command": title}, **more})
        text("agent_thought_chunk", f"{subtask} 先想一想：也许该换一种做法。")
        text("agent_message_chunk", f"{subtask} 的测试都通过了。")
        call("test", "cargo test -p pay")
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "midway-test", "status": "failed", "rawOutput": "".join(
            f"test case_{i} ... ok\n" for i in range(1000)) + "test pay::refund ... FAILED\n", "_meta": {"terminal_exit": {"exit_code": 101}}})
        call("status", "janus: status", rawInput={"server": "janus", "tool": "status", "arguments": {"id": subtask}}, _meta={"is_mcp_tool_call": True})
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "midway-status", "status": "completed", "rawOutput": f"{subtask} 自己说做得很好"})
        text("agent_message_chunk", f"{subtask} 的发现：" + "长" * 5000 + "发现说完了。")
        call("build", "cargo build")
        kind, gate = outcome.split(":")
        while not os.path.exists(os.path.join(DIR, gate)):
            if wait_cancel(0.1):
                return {"stopReason": "cancelled"}
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "midway-build", "status": "completed", "rawOutput": "Finished"})
        if kind == "midway-fail":
            raise RuntimeError("scripted failure")
        edit(sid, "pay.rs", subtask)
        hand_in(sid, result(summary=f"{subtask} 完成"))
        return {"stopReason": "end_turn"}
    if outcome == "rich":
        def upd(u):
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})
        # Claude Code reports the mode it runs in at the start of a turn, at times twice in a row.
        upd({"sessionUpdate": "current_mode_update", "currentModeId": CONFIG["mode"]})
        upd({"sessionUpdate": "current_mode_update", "currentModeId": CONFIG["mode"]})
        upd({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "先看看 pay.js "}})
        upd({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "再改。"}})
        upd({"sessionUpdate": "plan", "entries": [{"content": "读代码", "status": "completed", "priority": "high"},
                                                   {"content": "改 pay.js", "status": "in_progress", "priority": "high"}]})
        upd({"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "compact", "description": "压缩上下文"},
                                                                                  {"name": "review", "description": "审查改动", "input": {"hint": "要审查什么"}}]})
        upd({"sessionUpdate": "tool_call", "toolCallId": "rich-1", "title": "Edit pay.js", "kind": "edit", "status": "in_progress",
             "rawInput": {"file_path": "pay.js"}})
        import time
        time.sleep(1.5)
        with open("pay.js", "a") as f:
            f.write("sdk()\n")
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "rich-1", "status": "completed",
             "locations": [{"path": os.path.join(os.getcwd(), "pay.js")}],
             "content": [{"type": "diff", "path": os.path.join(os.getcwd(), "pay.js"), "oldText": "a\n", "newText": "a\nsdk()\n"}]})
        # A command whose output and exit code come as the AIR extension sends them, with the
        # description the agent gave it; then an MCP call through Janus's router.
        meta = {"terminal_info": {"terminal_id": "rich-2"}, "jetbrains": {"air": {"commandTitle": "跑一遍测试"}}}
        upd({"sessionUpdate": "tool_call", "toolCallId": "rich-2", "title": "npm test", "kind": "execute", "status": "in_progress",
             "rawInput": {"command": "npm test"}, "content": [{"type": "terminal", "terminalId": "rich-2"}], "_meta": meta})
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "rich-2",
             "_meta": {"terminal_output_delta": {"terminal_id": "rich-2", "data": "1 failing\n"}}})
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "rich-2", "status": "failed",
             "_meta": {"terminal_exit": {"terminal_id": "rich-2", "exit_code": 2}}})
        upd({"sessionUpdate": "tool_call", "toolCallId": "rich-3", "title": "call_tool", "kind": "other", "status": "completed",
             "rawInput": {"name": "github__get_issue", "arguments": {"number": 1}},
             "_meta": {"claudeCode": {"toolName": "mcp__janus-mcp-router__call_tool"}},
             "content": [{"type": "content", "content": {"type": "text", "text": "issue #1"}}]})
        upd({"sessionUpdate": "usage_update", "used": 52000, "size": 200000})
        CONFIG["mode"] = "agent" if CONFIG["mode"] != "agent" else "full"
        upd({"sessionUpdate": "current_mode_update", "currentModeId": CONFIG["mode"]})
        hand_in(sid, result())
        return {"stopReason": "end_turn", "usage": {"inputTokens": 1200, "outputTokens": 300, "totalTokens": 1500}}
    if outcome in ("unresolved", "no-basis"):
        basis = {"basis": "跑了一遍，还是空的"} if outcome == "unresolved" else {}
        hand_in(sid, result([{"what": "导出的表头没做", **basis}], summary=f"{subtask} 没有全部做到"))
        return {"stopReason": "end_turn"}
    if outcome == "ask":
        hand_in(sid, result(summary="需要确认", question={"question": "用哪个名字？", "options": ["alpha", "beta"], "recommend": "alpha"}))
        return {"stopReason": "end_turn"}
    if outcome == "ok" and answered(text) is not None:
        answer = answered(text)
        hand_in(sid, result(summary=f"{subtask} 按回答 {answer} 完成"))
        return {"stopReason": "end_turn"}
    hand_in(sid, result(summary=f"{subtask} 完成"))
    return {"stopReason": "end_turn"}


SYSTEM = {}  # session id -> what Janus put in its system layer (`system_layer`)
JANUS = {}  # session id -> the janus MCP server session/new or session/load gave it (url, headers)
BUNDLE = {}  # session id -> the skill bundles session/new or session/load handed it (`bundles`)
TITLED = set()  # sessions that titled themselves (a Loop's first wake)
CHATS = set()  # session ids of chats with one digital employee: their prompts are answered "回复：<text>"


def subtask_of(text):
    """The subtask id a subtask prompt gives, in either language ("你的子任务 T1：" / "Your subtask T1:")."""
    m = re.search(r"你的子任务 (\S+)：|Your subtask (\S+):", text)
    return (m.group(1) or m.group(2)) if m else None


def critique_of(text):
    """The id a critique's prompt gives, in either language; None for any other prompt."""
    m = re.search(r"^第 \d+ 轮挑错（(\S+)）|^Critique, round \d+ \((\S+)\)", text)
    return (m.group(1) or m.group(2)) if m else None


def answered(text):
    """The answer in a prompt telling the agent its question was answered, in either language; None otherwise."""
    m = re.search(r"回答了你的问题：\n(.*)|answered your question:\n(.*)", text)
    return (m.group(1) if m.group(1) is not None else m.group(2)).removeprefix("> ") if m else None


def forked(sid, new):
    """Session `new` goes on from `sid` as that one was opened."""
    for of in (JANUS, BUNDLE, SYSTEM):
        if sid in of:
            of[new] = of[sid]
    if sid in CHATS:
        CHATS.add(new)
        open(os.path.join(DIR, f"chat-{new}"), "w").close()


def remember_janus(sid, params):
    """The janus server among the session's `mcpServers`, for handing in through its tools."""
    for server in params.get("mcpServers") or []:
        # OpenCode's has the record's id in its name.
        if server.get("name") == "janus" or OPENCODE is not None and server.get("name", "").startswith("janus_"):
            JANUS[sid] = server


def system_layer(params):
    """Claude Code's `_meta.systemPrompt.append`, else Codex's `developer_instructions` from the environment."""
    return ((params.get("_meta") or {}).get("systemPrompt") or {}).get("append") or json.loads(
        os.environ.get("CODEX_CONFIG") or "{}").get("developer_instructions", "")


def bundles(params):
    """The bundles of skills Janus hands a session in `_meta`: Claude Code's local plugins, Codex's additional roots."""
    meta = params.get("_meta") or {}
    plugins = ((meta.get("claudeCode") or {}).get("options") or {}).get("plugins") or []
    return [p["path"] for p in plugins if p.get("path")] + list(meta.get("additionalRoots") or [])


def as_pi(params):
    """The session as Pi has it: pi-acp drops `mcpServers` and `_meta`, and Janus's launcher gave Pi the
    servers, the system layer (as Claude Code's append, for `system_layer`) and the skill folders (their bundle
    roots, for `bundles`)."""
    if PI is None:
        return params
    roots = [os.path.dirname(s.rstrip("/")) for s in PI.get("skills") or []]
    log("pi launch " + json.dumps(sorted(x["name"] for x in PI.get("mcpServers") or [])))
    if PI_PROVIDER:
        p = PI_PROVIDER
        log(f"pi provider {p['api']} {p['baseUrl']} {p['model'] or '-'} {'key' if p['apiKey'] else 'nokey'}")
    return dict(params, mcpServers=PI.get("mcpServers") or [],
                _meta={"systemPrompt": {"append": PI.get("system") or ""}, "additionalRoots": roots})


# What Pi says of a request its model did not answer, as recorded with Pi 1.7.0 on a stand-in endpoint.
PI_ERRORS = {
    "badkey": '401: {"message":"Incorrect API key provided: sk-stand-in-key-123.","code":"invalid_api_key"}',
    "quota": '429: {"message":"You exceeded your current quota, please check your plan and billing details.","code":"insufficient_quota"}',
    "nomodel": '404: {"message":"The model `x` does not exist","code":"model_not_found"}',
    "forbidden": '403: {"message":"Forbidden"}',
    "busy": '503: {"message":"busy, key sk-stand-in-key-123"}',
    "offline": "Connection error.: connect ECONNREFUSED 127.0.0.1:9",
}


def pi_notice(sid, level, said):
    """A notice of Janus's launcher (`janus-pi-report.mjs`), as pi-acp passes it on."""
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "janus:" + json.dumps(said)},
        "_meta": {"piAcp": {"notify": {"level": level}}}}}})


def pi_fails(sid, name):
    """A turn whose model request failed: Pi asks again when the network or the endpoint is down, and pi-acp ends the
    turn as any other."""
    why = PI_ERRORS[name]
    if name in ("busy", "offline"):
        for n in (1, 2, 3):
            pi_notice(sid, "warning", {"retrying": {"step": f"{n}/3", "reason": why}})
    pi_notice(sid, "error", {"failed": why})
    return {"stopReason": "end_turn"}


def grok_turn_over(sid, res):
    """The response `res` as Grok ends a turn: its usage in `_meta`, sent once more in a notification before."""
    send({"jsonrpc": "2.0", "method": "_x.ai/session_notification", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "turn_completed", "stop_reason": res.get("stopReason"), "usage": GROK_USAGE}}})
    return dict(res, _meta={"modelId": "grok-4.7", "inputTokens": 14350, "outputTokens": 32, "totalTokens": 14382,
                            "cachedReadTokens": 14208, "usage": GROK_USAGE})


def as_kind(params):
    """The session as its kind has it, in Claude Code's shape for the rest of the script: Pi's opening (`as_pi`) and
    OpenCode's came with the launch, Antigravity's system layer is under `_meta.antigravity`, Grok's is `_meta.rules`
    with its skills in `_meta.pluginDirs`. OpenCode logs "opencode launch <skill folders> <system ok|none>",
    Antigravity "antigravity dir <ok|missing> <skips|asks>" for its `--gemini-dir` and whether it asks, Grok "grok rules <ok|none> plugins <n>
    <yolo|auto|asks> <no-ask|ask>"."""
    params = as_pi(params)
    if OPENCODE is not None:
        system = "".join(open(f).read() for f in OPENCODE.get("instructions") or [])
        roots = [os.path.dirname(s.rstrip("/")) for s in OPENCODE.get("skills") or []]
        log(f"opencode launch {len(roots)} {'system ok' if system else 'system none'}")
        return dict(params, _meta={"systemPrompt": {"append": system}, "additionalRoots": roots})
    meta = params.get("_meta") or {}
    if GROK:
        log(f"grok rules {'ok' if meta.get('rules') else 'none'} plugins {len(meta.get('pluginDirs') or [])}"
            f" {'yolo' if meta.get('yoloMode') else 'auto' if meta.get('autoMode') else 'asks'} {'no-ask' if meta.get('askUserQuestion') is False else 'ask'}")
        return dict(params, _meta=dict(meta, systemPrompt={"append": meta.get("rules") or ""},
                                       additionalRoots=meta.get("pluginDirs") or []))
    if "antigravity" in meta:
        at = sys.argv.index("--gemini-dir") + 1 if "--gemini-dir" in sys.argv else None
        log("antigravity dir " + ("ok" if at and os.path.isdir(sys.argv[at]) else "missing")
            + (" skips" if SKIPS else " asks"))
        return dict(params, _meta=dict(meta, systemPrompt=meta["antigravity"].get("systemPrompt") or {}))
    return params


def start_monitor(sid):
    """Claude Code's Monitor on the command in FAKE_DIR/monitor-go (`tail -n +<n> -F '<file>'`): the call is reported
    and the turn ends with the goal still active. Each batch of new lines in the file then starts a turn of the agent's
    own, sent only as session updates ("monitor woke <first line>" is logged, and said); once FAKE_DIR/lead-go exists
    it says that file's report and clears its goal. Once FAKE_DIR/monitor-stop exists the agent stops the Monitor with
    TaskStop ("monitor stopped" is logged)."""
    import time
    go = os.path.join(DIR, "monitor-go")
    cmd = open(go).read().strip()
    os.remove(go)
    m = re.search(r"tail -n \+(\d+) -F '([^']+)'", cmd)
    seen, path = int(m.group(1)) - 1, m.group(2)
    call = {"toolCallId": "monitor-" + str(seen), "title": "Monitor", "kind": "other",
            "_meta": {"claudeCode": {"toolName": "Monitor"}},
            "rawInput": {"command": cmd, "description": "the board", "timeout_ms": 1800000}}
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": dict(
        call, sessionUpdate="tool_call", status="pending")}})
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "tool_call_update", "toolCallId": call["toolCallId"], "status": "completed",
        "_meta": call["_meta"], "content": [{"type": "content", "content": {"type": "text", "text": "Monitor started"}}]}}})
    log("monitor " + cmd)

    def watch():
        nonlocal seen
        while True:
            time.sleep(0.1)
            lines = open(path).read().splitlines() if os.path.exists(path) else []
            if len(lines) > seen:
                log("monitor woke " + lines[seen])
                say(sid, "看板来了：" + lines[seen])
                seen = len(lines)
            stop = os.path.join(DIR, "monitor-stop")
            if os.path.exists(stop):
                os.remove(stop)
                end = {"toolCallId": "stop-" + call["toolCallId"], "title": "TaskStop", "kind": "other",
                       "_meta": {"claudeCode": {"toolName": "TaskStop"}}, "rawInput": {"task_id": call["toolCallId"]}}
                send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": dict(
                    end, sessionUpdate="tool_call", status="pending")}})
                send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                    "sessionUpdate": "tool_call_update", "toolCallId": end["toolCallId"], "status": "completed",
                    "_meta": end["_meta"]}}})
                log("monitor stopped")
                return
            go = os.path.join(DIR, "lead-go")
            if os.path.exists(go):
                say(sid, open(go).read())
                send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
                    "sessionUpdate": "session_info_update", "_meta": {"jetbrains": {"air": {"goal": None}}}}}})
                return

    threading.Thread(target=watch, daemon=True).start()
    say(sid, "挂上 Monitor 了，结束这一轮。")
    return {"stopReason": "end_turn"}


def log_layer(method, sid, params):
    """The system layer a session was opened or loaded with, on one line ("layer <new|load> <sid> <json>")."""
    log(f"layer {method} {sid} {json.dumps(system_layer(params))}")


def lead_session(params):
    """Whether the session opening is a lead's: its collaboration text is in the system layer (`system_layer`)."""
    system = system_layer(params)
    return "你是 Janus 团队的负责人" in system or "You are the lead of the Janus team" in system


def log_collaboration(params):
    """A lead's collaboration text arrives in the system layer: Claude Code's `_meta.systemPrompt.append`. A chat's
    session is logged with its working directory ("chat session <cwd>")."""
    system = ((params.get("_meta") or {}).get("systemPrompt") or {}).get("append", "")
    if lead_session(params):
        log("collaboration ok" + (" resumed" if "从中断处继续：" in system or "Resuming after an interruption:" in system else ""))
    if re.search("/(chats|copies)/", params.get("cwd", "").replace(os.sep, "/")):
        # A chat: Janus adds no instructions of its own; the employee's, if any, follow.
        log("chat session " + params.get("cwd", "") + (" janus-collaboration" if "There is no team" in system else ""))
        return True
    return False


for line in STDIN:
    msg = json.loads(line)
    method, mid = msg.get("method"), msg.get("id")
    if fake_background.takes(sys.modules[__name__], msg):
        continue
    if mid is None:
        continue
    try:
        if method == "initialize":
            if os.path.exists(os.path.join(DIR, "mute")):
                import time
                time.sleep(3600)
            if os.path.exists(os.path.join(DIR, "child")):
                import subprocess
                subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], stdin=subprocess.DEVNULL,
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if os.path.exists(os.path.join(DIR, "start-hold")):
                import time
                log("start held")
                while os.path.exists(os.path.join(DIR, "start-hold")):
                    time.sleep(0.05)
            caps = {"mcpCapabilities": {"http": PI is None}, "promptCapabilities": {"image": True}}
            if not os.path.exists(os.path.join(DIR, "no-load")):
                caps["loadSession"] = True
                if PI is None and not os.path.exists(os.path.join(DIR, "no-resume")):
                    caps["sessionCapabilities"] = {"resume": {}}
            if os.path.exists(os.path.join(DIR, "quota-status.json")):
                caps["quota"] = {}
            res = {"protocolVersion": 1, "agentInfo": {"name": "fake"}, "agentCapabilities": caps}
            if os.path.exists(os.path.join(DIR, "steer")):
                res["_meta"] = {"steering": {"supported": True}}
            fake_rewind.declare(HERE, res)
            fake_background.declare(sys.modules[__name__], msg["params"], res)
        elif method == "session/new":
            msg["params"] = as_kind(msg["params"])
            if lead_session(msg["params"]):
                failing = os.path.join(DIR, "new-fail-lead")
            else:
                failing = os.path.join(DIR, "new-fail")
                # A collaborator's session still opening, while a test acts on it.
                import time
                if os.path.exists(os.path.join(DIR, "open-hold")):
                    log("open held")
                while os.path.exists(os.path.join(DIR, "open-hold")):
                    time.sleep(0.05)
            # As an agent whose credentials ran out: the session does not open, once.
            if os.path.exists(failing):
                os.remove(failing)
                raise RuntimeError("Authentication required")
            chat = log_collaboration(msg["params"])
            log("mcp " + json.dumps(msg["params"].get("mcpServers", []), sort_keys=True))
            # Not its pid: Windows soon gives that to another agent, which then took this one's session for its own.
            res = {"sessionId": "s-" + os.urandom(6).hex(), "configOptions": config_options()}
            SYSTEM[res["sessionId"]] = system_layer(msg["params"])
            BUNDLE[res["sessionId"]] = bundles(msg["params"])
            remember_janus(res["sessionId"], msg["params"])
            log_layer("new", res["sessionId"], msg["params"])
            if chat:
                CHATS.add(res["sessionId"])
                open(os.path.join(DIR, f"chat-{res['sessionId']}"), "w").close()
        elif method in ("session/load", "session/resume"):
            sid = msg["params"]["sessionId"]
            forgets = fake_reopen.fail_load(HERE, sid, method)
            if os.path.exists(os.path.join(DIR, "own-sessions")) and not os.path.exists(transcript(sid)):
                raise fake_reopen.no_such_session(HERE, sid)
            msg["params"] = as_kind(msg["params"])
            log(f"load {sid}")
            log(f"asked {method}")
            log(f"loaded in {msg['params'].get('cwd', '')}")
            SYSTEM[sid] = system_layer(msg["params"])
            BUNDLE[sid] = bundles(msg["params"])
            remember_janus(sid, msg["params"])
            log_layer("load", sid, msg["params"])
            # A chat put in a project is loaded outside its own directory and is still one.
            if log_collaboration(msg["params"]) or os.path.exists(os.path.join(DIR, f"chat-{sid}")):
                CHATS.add(sid)
            log("mcp " + json.dumps(msg["params"].get("mcpServers", []), sort_keys=True))
            announce(sid, "before-load")
            if method == "session/load" and not forgets:
                say(sid, "回放的旧回复")
            if os.path.exists(os.path.join(DIR, "load-asks")):
                log("asked while loading " + json.dumps(ask_client("session/request_permission", {
                    "sessionId": sid, "toolCall": {"toolCallId": "early", "title": "early"}, "options": []})))
            if method == "session/load":
                fake_rewind.loaded(HERE, sid)
            res = {"sessionId": sid, "configOptions": config_options()}
        elif method == "session/set_config_option":
            CONFIG[msg["params"]["configId"]] = msg["params"]["value"]
            log(f"set {msg['params']['configId']} {json.dumps(msg['params']['value'])}")
            res = {"configOptions": config_options()}
        elif method == "_session/read":
            res = fake_subagents.read(sys.modules[__name__], msg["params"])
        elif method == "_session/goal":
            log(f"goal {msg['params']['action']}")
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": msg["params"]["sessionId"], "update": {
                "sessionUpdate": "session_info_update", "_meta": {"jetbrains": {"air": {"goal": None}}}}}})
            res = {}
        elif method == "session/set_mode":
            log(f"mode {msg['params']['modeId']}")
            CONFIG["mode"] = msg["params"]["modeId"]
            res = {}
        elif method == "quota/status":
            log("quota status")
            report = quota_status().get("report")
            if report == "hang":
                continue
            if report == "fail":
                raise RuntimeError("Authentication required")
            SENT["quota"] = report
            res = {"pools": []} if report is None else report
        elif method == "session/prompt":
            images = [b for b in msg["params"]["prompt"] if b.get("type") == "image"]
            if images:
                log("images " + " ".join(f'{b["mimeType"]}:{len(b["data"])}' for b in images))
            links = [b for b in msg["params"]["prompt"] if b.get("type") == "resource_link"]
            if links:
                log("links " + " ".join(b["name"] for b in links))
                for b in links:
                    log(f'link {b["uri"]}')
            fake_rewind.prompted(HERE, msg["params"]["sessionId"], msg["params"]["prompt"][0]["text"])
            try:
                res = prompt(msg)
            finally:
                push_quota()
            if res is None:
                continue
            if GROK:
                res = grok_turn_over(msg["params"]["sessionId"], res)
        elif method == "session/close":
            log(f"close {msg['params']['sessionId']}")
            fake_subagents.CLOSED.add(msg["params"]["sessionId"])
            fake_rewind.closing(HERE, msg["params"]["sessionId"])
            res = {}
        else:
            res = fake_rewind.answer(HERE, method, msg["params"]) or {}
        if PI is not None and method == "session/new":
            res["_meta"] = {"piAcp": {"startupInfo": PI_BANNER}}
        send({"jsonrpc": "2.0", "id": mid, "result": res})
        if PI is not None and method == "session/new":
            say(res["sessionId"], PI_BANNER)
        if method == "session/new":
            announce(res["sessionId"])
        elif method in ("session/load", "session/resume"):
            announce(msg["params"]["sessionId"], "after-load")
        elif method == "session/prompt" and os.path.exists(os.path.join(DIR, "context-after")):
            later = threading.Timer(0.5, lambda sid: (snapshot(sid, 77000, 200000), snapshot("beside", 1000, 200000)), [msg["params"]["sessionId"]])
            later.daemon = True
            later.start()
        elif method == "session/prompt" and os.path.exists(os.path.join(DIR, "commands")):
            later = threading.Timer(0.5, announce, (msg["params"]["sessionId"], "found-skill"))
            later.daemon = True
            later.start()
    except Exception as err:  # noqa: BLE001 - scripted failures are reported as JSON-RPC errors
        error = {"code": getattr(err, "code", -32000), "message": str(err)}
        if isinstance(err, (Refused, Error)) and err.data is not None:
            error["data"] = err.data
        send({"jsonrpc": "2.0", "id": mid, "error": error})
