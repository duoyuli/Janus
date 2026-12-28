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

# Before the command, the system's Chinese typeface has to be whole. After a start the first that
# asks for PingFang in the login session is given one weight of its six, and asking is what brings the
# rest a moment later; an app started before that draws regular Chinese text in SwiftUI as boxes for
# as long as it runs, which only its pictures show. Asked elsewhere, over SSH, it says nothing of
# this session.
FONTS = """ObjC.import('AppKit'); const m = $.NSFontManager.sharedFontManager.availableMembersOfFontFamily('PingFang SC'); m.isNil() ? 0 : m.count"""
RUN = """code=$1; log=$2; fonts=$3; shift 3
i=0
until [ "$(osascript -l JavaScript -e "$fonts" 2>/dev/null)" = 6 ]; do
  i=$((i + 1))
  if [ $i = 60 ]; then echo "虚拟机的中文字体（PingFang SC）一直不完整，截图里会是方框" >"$log"; echo 1 >"$code"; exit; fi
  sleep 0.5
done
"$@" >"$log" 2>&1; echo $? >"$code.new"; mv "$code.new" "$code"
"""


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
            "ProgramArguments": ["/bin/sh", "-c", RUN, "sh", code, log, FONTS, *spec["argv"]],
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
