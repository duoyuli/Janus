#!/usr/bin/env python3
"""Which end-to-end scenarios a release needs, on both systems: `FEATURES`, the main path and what people use most, every time; the others when what
they are about changed since the last stable release (`RULES`). `just e2e` and `just e2e-windows run` run these, `just mark-tested` asks for them. Coarse
on purpose: a rule names folders and whole files of scenarios. What it cannot tell (no earlier release, a file no rule knows) is every scenario, never fewer.

Usage: just e2e-scope [COMMIT] [--all]     (says what would run and why, starts nothing; without a commit, the working tree as it is)
"""
# @project-doc docs/operations/20261229-release_scope.md#which

import argparse
import ast
import fnmatch
import io
import os
import re
import subprocess
import sys
import tarfile
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MAC, WINDOWS = "frontend/macos/e2e/scenarios", "frontend/windows/e2e"


@dataclass(frozen=True)
class Feature:
    """`shared` runs on the Mac with the app and on Windows without one; `mac` needs the Mac's app or a real model; `window` drives the Windows app."""
    name: str
    shared: tuple = ()
    mac: tuple = ()
    window: tuple = ()
    # Why one of the apps has none; only then.
    why: str = ""


# Without these the app is of no use.
MAIN = (
    Feature("启动和首次配置", ("setup",), ("app-server", "setup-run", "get-started"), ("service", "get-started", "agent-editor")),
    Feature("登录 Agent 的账号", ("agent-login",), (), ("agent-login",)),
    Feature("新建项目，开始对话", ("new-projects", "chats", "project-chats"), (), ("first-path",)),
    Feature("团队做完一个目标并交付", ("goal-claude", "goal-codex"), (), ("team-task", "delivery")),
    Feature("服务重启或断开后接着用", ("restart",), (), ("window",)),
    Feature("应用内更新", (), ("updates",), ("updates",)),
    Feature("谁能用接口", ("access",), why="查的是服务认不认凭据，和界面无关"),
    Feature("真实的 Agent 和模型", (), ("real",), why="真实模型只在 Mac 上跑，后端是同一份；Windows 每次都跑真实 Agent 接替身模型那一步"),
)
OFTEN = (
    Feature("看会话、说话", ("sessions",), (), ("writing", "chat-edits", "session-bar")),
    Feature("回答审批和提问，收件箱", ("decisions",), (), ("answering", "requests", "inbox")),
    Feature("在副本里做", ("chat-copies", "worktrees"), (), ("chat-copy",)),
    Feature("直接改文件夹", ("in-folder",), (), ("in-folder",)),
    Feature("对话报错", ("chat-failed",), (), ("pi-failed",)),
    Feature("中途拉人", ("bring-in",), (), ("bring-in",)),
    Feature("接口人派活", ("liaison-entry", "hub-work", "hub-chats"), (), ("liaison-entry", "dispatch")),
    Feature("审阅交付的改动", ("review",), (), ("changes",)),
    Feature("项目页，暂停、停止和删除任务", ("controls",), (), ("project",)),
    Feature("数字员工", ("employees",), (), ("employees",)),
    Feature("管家", ("steward", "steward_chats"), (), ("steward",)),
    Feature("关掉窗口后留在后台", (), (), ("tray",), "Mac 应用被测试驱动时不显示菜单栏图标，场景点不到"),
    Feature("真实模型：对话、接口人、管家", (), ("real-chats", "real-hub-claude", "real-steward"), why="真实模型只在 Mac 上跑，后端是同一份"),
)
FEATURES = MAIN + OFTEN


@dataclass(frozen=True)
class Rule:
    """A change under `paths` (a regular expression) adds `mac`, files of the Mac's scenarios (what Windows can run of them, there too when the change is of
    the service), and `window`, files or names of the Windows app's."""
    name: str
    paths: str
    mac: tuple = ()
    window: tuple = ()


CRATE, SWIFT, CS = "^backend/crates/janus-", "^frontend/macos/Sources/Janus", r"^frontend/windows/src/Janus\."
RULES = (
    Rule("管家", f"{CRATE}(steward/|assets/sidecar/)|{SWIFT}(Steward|Apple)/|{CS}Steward/",
         ("steward*.py", "hub_asks.py", "about_you.py", "wechat.py", "connectors.py", "apple_apps.py"), ("stewarding.py", "routines.py", "wiki.py")),
    Rule("Agent、运行组件和设置", f"{CRATE}(agents|setup|assets/(pi|cli|home))/|^backend/src/cli/|{SWIFT}Settings/|{CS}Settings/",
         ("setup.py", "cli.py", "agent_login.py", "runtimes.py", "computer_use.py", "pi.py", "own_programs.py", "host_env.py", "problems.py", "language.py", "time_zone.py"),
         ("preferences.py", "settings")),
    Rule("数字员工、资源库和 Artifact", f"{CRATE}(library|code-mode|assets/(employees|faces|artifact_frame))/|{SWIFT}(Settings|People)/|{CS}(Employees|Library)/",
         ("employees*.py", "skills.py", "mcp_eras.py", "artifacts.py"), ("employees", "employees-fixed", "library", "presets", "proposal", "hiring")),
    Rule("团队任务", f"{CRATE}(runs|assets/issues_page)/|{SWIFT}Runs/|{CS}Runs/",
         ("journeys.py", "review.py", "decisions.py", "settled_asks.py", "failures.py", "unfinished.py", "controls.py", "lead_*.py", "critique.py", "queue.py", "activity.py", "seats.py",
          "crew.py", "in_folder.py", "worktrees.py", "subfolder.py", "restart.py"), ("teaming.py", "reaching.py")),
    Rule("对话、派活、值班和记忆", f"{CRATE}solos/|{SWIFT}Solos/|{CS}Solos/",
         ("chats.py", "project_chats.py", "chat_*.py", "hub_*.py", "liaison.py", "crew.py", "retract.py", "loops.py", "memory*.py"), ("solos.py",)),
    Rule("会话", f"{CRATE}session/|{SWIFT}Session/|{CS}(Session|Review|Markdown)/",
         ("sessions.py", "chats.py", "chat_*.py", "decisions.py", "settled_asks.py", "retract.py", "doc_links.py", "seats.py", "processes.py", "restart.py", "skills.py"),
         ("talking.py", "dispatching.py", "passing.py", "reviewing.py", "delivering.py", "enduring.py")),
    Rule("项目、侧栏和收件箱", f"{CRATE}(holding|view)/|{SWIFT}(Shell|Projects|People)/|{CS}(Projects|People|Overview)/",
         ("new_projects.py", "navigation.py", "get_started.py", "guide.py", "tour.py", "liaison.py"), ("overview.py", "starting.py")),
    Rule("窗口、任务栏和系统", rf"{SWIFT}(Platform)?/|{CS}(Shell|Platform)/|^frontend/windows/src/Janus/|^frontend/macos/(Info\.plist|Package\.swift|scripts/)",
         ("app_server.py", "launch_at_login.py", "feedback.py", "updates.py"), ("staying.py", "updating.py", "window", "settings", "asking", "guide")),
    Rule("进程、路径和 Git", f"{CRATE}base/src/(sys|process|paths|files|git)", ("processes.py", "runtimes.py", "own_programs.py", "worktrees.py", "subfolder.py", "host_env.py")),
    Rule("控件的样子", f"{CS}Design/|^frontend/windows/Draws.props$", (), ("accessible.py", "reaching.py")),
    Rule("给 Agent 的提示词、ACP 和 Agent 的版本",
         rf"{CRATE}(runs|solos|session)/.*(prompts?|guide|tools|copy|in_project|consolidation|above|converse)\.rs$|{CRATE}(session/src/acp|agents/src/(kinds|runtimes)|assets/(employees|pi))/",
         ("real.py", "real_critique.py", "real_pi.py", "real_recruiter.py", "real_hub.py", "real_chats.py")),
    Rule("管家的提示词和模型接口", rf"{CRATE}(steward/src/(agent|sidecar|wiki|routines)|assets/sidecar)/|{CRATE}steward/src/briefs\.rs$", ("real_steward*.py",)),
    # Every scenario goes through these.
    Rule("公共代码", rf"{CRATE}(base|kernel|model|store|ports|access|migrations|assets/(src/|Cargo))|^backend/src/|^backend/(Cargo\.|rust|clippy)|{SWIFT}(Base|Design|State|Wire)/"
         rf"|{CS}(Base|State|Wire)/|^frontend/windows/[^/]+$"),
)
# Installing, updating and removing the Windows app: what packs it, and what it carries.
INSTALL = re.compile(rf"^frontend/windows/(scripts/|[^/]+\.(props|json|config|slnx)$|e2e/(install|updating)\.py$|src/Janus/)|{CS}Platform/|\.csproj$|/packages\.lock\.json$"
                     r"|^backend/(Cargo\.(toml|lock)|rust-toolchain\.toml)$|^\.github/scripts/release_files\.py$|^frontend/macos/scripts/package\.sh$")
# Not in the product: documents, the tests and what drives them. What tests a release without scenarios runs every time.
OUTSIDE = re.compile(rf"^[^/]+$|^(docs|research|examples|\.agents|\.claude|\.github)/|^backend/(e2e|testdata)/|^backend/crates/janus-architecture/|/(tests|testkit|flow_tests)/|(tests?|testkit)\.rs$"
                     rf"|\.test\.mjs$|stand-in|^frontend/macos/(Tests|e2e)/|^frontend/windows/(tests|e2e)/|{SWIFT}Driver/|{CS}Driver/|/\.(gitignore|editorconfig)$")


@dataclass
class Scenarios:
    """All there are, each with its file: the Mac's, those of them Windows runs without the app, and the Windows app's."""
    mac: dict
    service: dict
    window: dict


@dataclass
class Plan:
    mac: list
    service: list
    window: list
    install: bool
    # Every one there is.
    whole: bool
    # What is said of it, line by line.
    said: list = field(default_factory=list)

    def windows(self):
        """As `just e2e-windows run --only` takes it; empty for everything."""
        return [] if self.whole else [*(f"scenarios:{n}" for n in self.service), *(f"window:{n}" for n in self.window), "agents", *(["install"] if self.install else [])]

    def needs(self, system):
        """What a report of `system` has to have run: names by kind, as its `ran` has them."""
        if system == "mac":
            return {"scenarios": self.mac}
        return {"steps": ["start", "scenarios", "upgrade", "window", "agents", *(["pack", "install"] if self.install else [])], "scenarios": self.service, "window": self.window}


def git(repo, *args, text=True):
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, **({"encoding": "utf-8"} if text else {})).stdout


def decorated(text):
    """The names given to `@scenario` in a file, with the flags set there. Read, not imported: those of the Windows app load on Windows alone."""
    for node in ast.parse(text).body:
        for made in node.decorator_list if isinstance(node, ast.FunctionDef) else ():
            if isinstance(made, ast.Call) and getattr(made.func, "id", "") == "scenario":
                yield ast.literal_eval(made.args[0]), {k.arg for k in made.keywords if isinstance(k.value, ast.Constant) and k.value.value is True}


def scenarios(commit=None, repo=ROOT):
    """Those of `commit`, or of the files as they are."""
    if commit:
        with tarfile.open(fileobj=io.BytesIO(git(repo, "archive", commit, MAC, WINDOWS, text=False))) as tar:
            files = {m.name: tar.extractfile(m).read().decode() for m in tar if m.isfile() and m.name.endswith(".py")}
    else:
        files = {f"{folder}/{at.name}": at.read_text(encoding="utf-8") for folder in (MAC, WINDOWS) for at in Path(repo, folder).glob("*.py")}
    found = Scenarios({}, {}, {})
    for path, text in sorted(files.items()):
        folder, _, file = path.rpartition("/")
        for name, flags in decorated(text):
            if folder == WINDOWS:
                found.window[name] = file
                continue
            found.mac[name] = file
            if not flags & {"app", "mac", "real"}:
                found.service[name] = file
    return found


def unknown(found, features=FEATURES):
    """What the list says that is not so: names of no scenario, one-sided features without a reason."""
    wrong = []
    for f in features:
        for names, there, where in ((f.shared, found.service, "两边共用的"), (f.mac, found.mac.keys() - found.service.keys(), "只在 Mac 跑的"), (f.window, found.window, "Windows 界面")):
            wrong += [f"「{f.name}」的 {n} 不是{where}场景" for n in names if n not in there]
        one_sided = not (f.shared or f.mac) or not f.window
        if one_sided != bool(f.why):
            wrong.append(f"「{f.name}」" + ("只在一边有，没有写原因" if one_sided else "两边都有，不用写原因"))
    return wrong


def last_release(commit, repo=ROOT):
    """The newest stable release `commit` is built on; None when there is none here. One made of `commit` itself is not before it."""
    at = git(repo, "rev-parse", commit + "^{commit}").strip()
    tags = [t for t in git(repo, "tag", "--merged", at, "--list", "v*").split() if re.fullmatch(r"v\d+\.\d+\.\d+(\.\d+)?", t)]
    for tag in sorted(tags, key=lambda t: [int(n) for n in t[1:].split(".")], reverse=True):
        if git(repo, "rev-parse", tag + "^{commit}").strip() != at:
            return tag
    return None


def changed(base, commit=None, repo=ROOT):
    """The files that differ from `base`, under the old name and the new; without a commit those not committed too."""
    files = git(repo, "diff", "--name-only", "--no-renames", "-z", base, *([commit] if commit else [])).split("\0")
    if not commit:
        files += git(repo, "ls-files", "--others", "--exclude-standard", "-z").split("\0")
    return sorted({f for f in files if f})


def named(there, asked):
    """Of the scenarios `there`, those `asked` for by name or by file."""
    return {name for name, file in there.items() if any(fnmatch.fnmatch(file, a) if a.endswith(".py") else name == a for a in asked)}


def plan(commit=None, everything=False, repo=ROOT):
    """What to run for `commit`, or for the working tree."""
    found = scenarios(commit, repo)

    def whole(why):
        return Plan(list(found.mac), list(found.service), list(found.window), True, True, [f"跑全套：{why}"])
    if everything:
        return whole("指定了 --all")
    if wrong := unknown(found):
        raise SystemExit("发版前要跑的清单（backend/e2e/release_scope.py）不对：\n" + "\n".join(f"- {w}" for w in wrong))
    try:
        base = last_release(commit or "HEAD", repo)
        files = changed(base, commit, repo) if base else []
    except subprocess.CalledProcessError as e:
        return whole(f"比不出上一个稳定版以来改了什么（{e.stderr.strip()[:200]}）")
    if not base:
        return whole("这里没有上一个稳定版的标签，不知道改了什么（先 git fetch --tags 再试）")

    mac = {n for f in FEATURES for n in f.shared + f.mac}
    service, window = {n for f in FEATURES for n in f.shared}, {n for f in FEATURES for n in f.window}
    said = [f"和 {base} 比，改了 {len(files)} 个文件", f"清单，每次都跑：Mac {len(mac)} 个场景；Windows 不开界面 {len(service)} 个、界面 {len(window)} 个，加真实 Agent 接替身模型"]

    def add(why, of, more_mac=(), more_service=(), more_window=()):
        more = [(where, sorted(set(names) - have)) for where, names, have in (("Mac", more_mac, mac), ("Windows 不开界面", more_service, service), ("Windows 界面", more_window, window))]
        said.append(f"{why}（{of[0]}{f' 等 {len(of)} 个文件' if len(of) > 1 else ''}）：" + ("；".join(f"{where} 加 {'、'.join(names)}" for where, names in more if names) or "清单和上面已经有，不另加"))
        mac.update(more_mac)
        service.update(more_service)
        window.update(more_window)

    left, product = set(files), [f for f in files if not OUTSIDE.search(f)]
    for folder, there in ((MAC, found.mac), (WINDOWS, found.window)):
        of = [f for f in files if os.path.dirname(f) == folder and os.path.basename(f) in there.values()]
        names = named(there, [os.path.basename(f) for f in of])
        if names:
            add("改了场景", of, *((names, names & found.service.keys(), ()) if folder == MAC else ((), (), names)))
    for rule in RULES:
        of = [f for f in product if re.search(rule.paths, f)]
        left -= set(of)
        if of and not rule.mac and not rule.window:
            said.append(f"{rule.name}（{of[0]} 等 {len(of)} 个文件）：不另加，清单里的场景都经过它；改得多时用 --all")
        elif of:
            ours, theirs = [any(f.startswith(at) for f in of) for at in ("frontend/macos/", "frontend/windows/")]
            of_service = any(f.startswith("backend/") for f in of)
            names = named(found.mac, rule.mac)
            add(rule.name, of, names if ours or of_service else (), names & found.service.keys() if of_service else (), named(found.window, rule.window) if theirs else ())
    install = [f for f in files if INSTALL.search(f)]
    said.append(f"Windows 安装、更新和卸载：跑，改了 {install[0]} 等 {len(install)} 个文件" if install else "Windows 安装、更新和卸载：不跑，没有改到安装、更新、打包或它们的依赖")
    strange = [f for f in product if f in left and not INSTALL.search(f)]
    if strange:
        return whole(f"没有规则认得 {'、'.join(strange[:5])}{' 等' if len(strange) > 5 else ''}，不知道影响什么；在 backend/e2e/release_scope.py 的 RULES 里补上")
    if outside := len(files) - len(product):
        said.append(f"测试、文档和脚本（{outside} 个文件）：不在产品里，除了上面写的不另加")
    return Plan([n for n in found.mac if n in mac], [n for n in found.service if n in service], [n for n in found.window if n in window], bool(install), False, said)


def told(p, system=None):
    """What `p` runs and why, for people."""
    lines = ["发版前要跑的场景：", *(f"- {s}" for s in p.said)]
    if system != "windows":
        lines += [f"Mac，{len(p.mac)} 个场景：{'、'.join(p.mac)}"]
    if system != "mac":
        lines += [f"Windows 不开界面，{len(p.service)} 个场景：{'、'.join(p.service)}", f"Windows 界面，{len(p.window)} 个场景：{'、'.join(p.window)}",
                  f"Windows 另外：真实 Agent 接替身模型、旧数据升级、启动{'；打包，安装、更新和卸载' if p.install else ''}"]
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser(prog="just e2e-scope", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("commit", nargs="?")
    ap.add_argument("--all", action="store_true")
    args = ap.parse_args()
    print(told(plan(args.commit, args.all)))


if __name__ == "__main__":
    main()
