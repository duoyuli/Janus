"""Runs in the tests' virtual machine, over SSH: one command, in the login session at the machine's
screen (vm.Machine.run). A command started by SSH itself is in a session without a screen.

The command is JSON on standard input: `step`, `argv`, `cwd`, `env`, `log`. What it prints is
passed on as it comes, and its exit code is this one's.
"""

import json
import os
import plistlib
import subprocess
import sys
import time


def main():
    spec = json.load(sys.stdin)
    log, code, label = spec["log"], spec["log"] + ".code", f"janus-e2e.{spec['step']}"
    for path in (log, code):
        if os.path.exists(path):
            os.remove(path)
    plist = spec["log"] + ".plist"
    with open(plist, "wb") as f:
        plistlib.dump({
            "Label": label, "RunAtLoad": True,
            # Not slowed down as a background job.
            "ProcessType": "Interactive",
            "WorkingDirectory": spec["cwd"], "EnvironmentVariables": spec["env"],
            "ProgramArguments": ["/bin/sh", "-c", 'code=$1; log=$2; shift 2; "$@" >"$log" 2>&1; echo $? >"$code.new"; mv "$code.new" "$code"', "sh", code, log, *spec["argv"]],
        }, f)
    domain = f"gui/{os.getuid()}"
    subprocess.run(["launchctl", "bootout", f"{domain}/{label}"], capture_output=True)
    subprocess.run(["launchctl", "bootstrap", domain, plist], check=True)
    out, at = sys.stdout.buffer, 0
    while True:
        # Read before the log: what was printed before the end is all there.
        ended = os.path.exists(code)
        if os.path.exists(log):
            with open(log, "rb") as f:
                f.seek(at)
                new = f.read()
            at += len(new)
            out.write(new)
            out.flush()
        if ended:
            break
        time.sleep(0.2)
    with open(code) as f:
        # 255 is SSH's own: the connection broke.
        sys.exit(min(int(f.read()), 254))


if __name__ == "__main__":
    main()
