"""The scripted agent asked to sign in to its maker's account (`fake_acp.py` started with `login`
among its arguments): no browser opens and nothing is asked over the network. FAKE_DIR/login says
what happens, read again until it settles: "hold" waits for it to say something else, "fail" ends
with status 1, "ok" (or no file) leaves what the maker's program would leave in the agent's own
folders. It prints what a real one may print, the maker's page among things Janus must not keep.
Each start is a line of calls.log ("login <arguments>"), and the process it keeps running while it
waits, as Claude's adapter does, is named in FAKE_DIR/login-child."""

import json
import os
import subprocess
import sys
import time

# What it prints that must reach neither a file, the API nor the person.
SECRETS = ["ABCD-EFGH", "someone@example.com", "sk-login-secret", "https://elsewhere.example.com/login"]


def kind():
    """Who it was started as, the file it leaves once signed in and what that says, and its maker's page.
    Claude Code's and Antigravity's tokens go to the keychain, which a stand-in leaves alone: the file
    says who signed in, or that someone did."""
    env = os.environ
    if env.get("CODEX_HOME"):
        return env["CODEX_HOME"], "auth.json", {"tokens": {"access_token": SECRETS[2]}}, "https://auth.openai.com/oauth/authorize?state=s"
    if env.get("CLAUDE_CONFIG_DIR"):
        return env["CLAUDE_CONFIG_DIR"], ".claude.json", {"oauthAccount": {"accountUuid": "u"}}, "https://claude.com/cai/oauth/authorize?code=true&state=s"
    if env.get("GROK_HOME"):
        return env["GROK_HOME"], "auth.json", {"https://auth.x.ai::c": {"key": SECRETS[2]}}, "https://auth.x.ai/oauth2/authorize?state=s"
    if env.get("AGY_CLI_DISABLE_AUTO_UPDATE"):
        return env["HOME"], ".gemini/antigravity-unified-session", None, "https://accounts.google.com/o/oauth2/v2/auth?state=s"
    raise SystemExit("not an agent that signs in")


def run():
    fake = os.environ["FAKE_DIR"]
    folder, name, left, page = kind()
    child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
    # Whole before it is seen, and before the start is on record: a test that saw either may end this process at once.
    named = os.path.join(fake, "login-child")
    with open(named + ".new", "w") as f:
        f.write(str(child.pid))
    os.replace(named + ".new", named)
    with open(os.path.join(fake, "calls.log"), "a") as f:
        f.write("login " + " ".join(sys.argv[1:]) + "\n")
    print(f"Go to {SECRETS[3]} or\n\x1b[4m{page}\x1b[0m\nand enter {SECRETS[0]}", flush=True)
    print(f"Signing in {SECRETS[1]} with {SECRETS[2]}", file=sys.stderr, flush=True)
    while True:
        try:
            with open(os.path.join(fake, "login")) as f:
                said = f.read().strip()
        except FileNotFoundError:
            said = "ok"
        if said in ("ok", "fail"):
            break
        time.sleep(0.05)
    child.kill()
    if said == "fail":
        sys.exit(1)
    path = os.path.join(folder, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(json.dumps(left) if left else "")
    sys.exit(0)
