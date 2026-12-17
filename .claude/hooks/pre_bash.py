#!/usr/bin/env python3
"""Claude Code PreToolUse hook for Bash, set in .claude/settings.json.

- `git add -A` / `--all` / `-u` / `.` and `git commit -a` are refused: add your own files by path,
  so another session's uncommitted work in a shared worktree is not swept in (LESSONS.md L-20).
- Before `git commit` in a Janus checkout (the main one or any worktree of it), the checks that
  are fast enough to run on every commit: `cargo fmt --check` and the doc library's
  `check_library.py --changed` (it compares the work tree with HEAD, so it only means something
  before the commit). Clippy and the tests are left to `just lint`, `just e2e` and CI.

Exit 2 with the reason on stderr refuses the command and shows the reason to the Agent; exit 0
lets it run. A command this cannot read is let through: the hook is a guard, not a parser.
"""

import json
import os
import re
import shlex
import subprocess
import sys

SEPARATORS = {";", "&&", "||", "|", "&", "(", ")", ";;", "|&"}
HEREDOC = re.compile(r"<<-?\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1")


def strip_heredocs(text):
    """The command without the bodies of its here-documents: a commit message may well mention
    `git add .`."""
    out, lines, i = [], text.split("\n"), 0
    while i < len(lines):
        line = lines[i]
        out.append(line)
        i += 1
        for m in HEREDOC.finditer(line):
            end = m.group(2)
            while i < len(lines) and lines[i].strip() != end:
                i += 1
            i += 1
    return "\n".join(out)


def tokens(text):
    """Shell words and operators, a line at a time; lines whose quotes span lines are read as one."""
    words, pending = [], ""
    for line in text.split("\n"):
        pending = f"{pending}\n{line}" if pending else line
        lexer = shlex.shlex(pending, posix=True, punctuation_chars=True)
        lexer.whitespace_split = True
        lexer.commenters = "#"
        try:
            line_words = list(lexer)
        except ValueError:
            continue
        words += line_words + [";"]
        pending = ""
    return words


def commands(words):
    """Each simple command's words, without leading `VAR=value` assignments and `env`."""
    cmd = []
    for w in words + [";"]:
        if w in SEPARATORS:
            while cmd and (re.match(r"^[A-Za-z_][A-Za-z0-9_]*=", cmd[0]) or cmd[0] == "env"):
                cmd.pop(0)
            if cmd:
                yield cmd
            cmd = []
        else:
            cmd.append(w)


def git_call(cmd, cwd):
    """For a git command: the folder it runs in and its subcommand with arguments."""
    args, here = cmd[1:], cwd
    while args and args[0].startswith("-"):
        opt = args.pop(0)
        if opt == "-C" and args:
            here = os.path.join(here, os.path.expanduser(args.pop(0)))
        elif opt == "-c" and args:
            args.pop(0)
    return here, args


def refuse(reason):
    print(reason, file=sys.stderr)
    sys.exit(2)


def janus_root(folder):
    try:
        top = subprocess.run(["git", "-C", folder, "rev-parse", "--show-toplevel"],
                             capture_output=True, text=True, timeout=10).stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return None
    if top and os.path.isfile(os.path.join(top, "backend", "Cargo.toml")) \
            and os.path.isfile(os.path.join(top, ".claude", "skills", "project-doc", "scripts", "check_library.py")):
        return top
    return None


def checks_before_commit(folder):
    root = janus_root(folder)
    if not root:
        return
    failed = []
    fmt = subprocess.run(["cargo", "fmt", "--check"], cwd=os.path.join(root, "backend"),
                         capture_output=True, text=True)
    if fmt.returncode != 0:
        diff = (fmt.stdout + fmt.stderr).strip().splitlines()
        failed.append("cargo fmt --check 没通过，先在 backend/ 运行 cargo fmt，把格式改动一起提交：\n"
                      + "\n".join(diff[:40]) + ("\n…" if len(diff) > 40 else ""))
    lib = subprocess.run([sys.executable, "-I", os.path.join(root, ".claude", "skills", "project-doc", "scripts", "check_library.py"), "--changed"],
                         cwd=root, capture_output=True, text=True)
    if lib.returncode != 0:
        failed.append("文档库检查（check_library.py --changed）没通过，按提示修好文档、索引或锚点再提交：\n"
                      + (lib.stdout + lib.stderr).strip())
    if failed:
        refuse("提交前的检查没通过，这次没有提交（.claude/hooks/pre_bash.py）：\n\n" + "\n\n".join(failed))


def main():
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return
    text = (event.get("tool_input") or {}).get("command") or ""
    cwd = event.get("cwd") or os.getcwd()
    if "git" not in text:
        return
    for cmd in commands(tokens(strip_heredocs(text))):
        name = os.path.basename(cmd[0])
        if name == "cd" and len(cmd) > 1:
            cwd = os.path.join(cwd, os.path.expanduser(cmd[1]))
        elif name == "git":
            here, args = git_call(cmd, cwd)
            if not args:
                continue
            everything = (args[0] == "add" and any(a in ("-A", "--all", "-u", "--update", ".", ":/", "*") for a in args[1:])) \
                or (args[0] == "commit" and any(a == "--all" or re.match(r"^-[^-]*a", a) for a in args[1:]))
            if everything:
                refuse("不要用 git add -A、-u、. 或 git commit -a：主工作区和 worktree 里可能有别的会话没提交的改动。"
                       "按路径添加自己改的文件，提交前看一眼 git diff --cached --stat（LESSONS.md L-20）。")
            if args[0] == "commit":
                checks_before_commit(here)


if __name__ == "__main__":
    main()
