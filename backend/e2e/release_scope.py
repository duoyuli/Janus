#!/usr/bin/env python3
"""Which end-to-end scenarios are to run. For the acceptance of a commit on main, on both systems: `FEATURES`, the main path and what people use most, every
time, and what `RISKS` adds when the few things only those tests find out about changed since the last stable release. Before a merge: what `AREAS` says of the
files changed (changed.py). `just e2e` and the acceptance on Windows run the first, `just mark-tested` asks for it.

Usage: just e2e-scope [COMMIT] [--all] [--json]     (says what the acceptance would run and why, starts nothing; without a commit, the working tree as it is)
"""
# @project-doc docs/operations/20261229-release_scope.md#which

import argparse
import ast
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MAC, WINDOWS = "frontend/macos/e2e/scenarios", "frontend/windows/e2e"


@dataclass(frozen=True)
class Feature:
    """`mac` runs on the Mac, `service` on Windows without its app, `window` drives the Windows app."""
    name: str
    mac: tuple = ()
    service: tuple = ()
    window: tuple = ()
    # Why one of the systems has none; only then.
    why: str = ""


# Without these the app is of no use. The service is the same on both systems, and all its own tests run on Windows too: of the scenarios without the app
# Windows runs those that meet the system itself, its processes, paths, Git and accounts.
MAIN = (
    Feature("启动和首次配置", ("setup", "app-server", "setup-run", "get-started"), ("setup",), ("service", "get-started", "agent-editor")),
    Feature("登录 Agent 的账号", ("agent-login",), (), ("agent-login",)),
    Feature("新建项目，开始对话", ("new-projects", "chats", "project-chats"), (), ("first-path",)),
    Feature("团队做完一个目标并交付", ("goal-claude", "goal-codex"), (), ("team-task", "delivery")),
    Feature("服务重启或断开后接着用", ("restart",), ("restart",), ("window",)),
    Feature("停掉以后不留进程", ("processes",), ("processes",)),
    Feature("应用内更新", ("updates",), (), ("updates",)),
    Feature("谁能用接口", ("access",), ("access",)),
)
OFTEN = (
    Feature("看会话、说话", ("sessions", "chat-turns"), (), ("writing", "chat-edits", "chat-turns", "chat-reading", "session-bar")),
    Feature("回答审批和提问，收件箱", ("decisions",), (), ("answering", "requests", "inbox")),
    Feature("在副本里做", ("chat-copies", "worktrees"), ("chat-copies", "worktrees"), ("chat-copy",)),
    Feature("直接改文件夹", ("in-folder",), ("in-folder",), ("in-folder",)),
    Feature("对话报错", ("chat-failed",), (), ("pi-failed",)),
    Feature("中途拉人", ("bring-in",), (), ("bring-in",)),
    Feature("项目主控派活", ("project-hub-entry", "hub-work", "hub-chats"), (), ("project-hub-entry", "dispatch")),
    Feature("审阅交付的改动", ("review",), (), ("changes",)),
    Feature("项目页，暂停、停止和删除任务", ("controls",), (), ("project",)),
    Feature("数字员工", ("employees",), (), ("employees",)),
    Feature("管家", ("steward", "steward_chats"), (), ("steward",)),
    Feature("关掉窗口后留在后台", (), (), ("tray",), "Mac 应用被测试驱动时不显示菜单栏图标，场景点不到"),
    Feature("真实模型：对话、管家", ("real-chats", "real-steward"), why="真实模型要密钥，只在本机的 Mac 上跑，后端是同一份；Windows 每次都跑真实 Agent 接替身模型那一步"),
)
FEATURES = MAIN + OFTEN

CRATE, SWIFT, CS = "^backend/crates/janus-", "^frontend/macos/Sources/Janus", r"^frontend/windows/src/Janus\."


@dataclass(frozen=True)
class Risk:
    """A change under `paths` (a regular expression) that only these find out about: scenarios by name, and whether Windows installs, updates and removes the app."""
    name: str
    paths: str
    mac: tuple = ()
    service: tuple = ()
    install: bool = False


RISKS = (
    Risk("Windows 的安装、打包和依赖", rf"^frontend/windows/(scripts/(?!test)|(?!Draws)[^/]+\.(props|json|config|slnx)$|src/Janus/|src/.*(\.csproj|/packages\.lock\.json)$)|{CS}Platform/"
         r"|^backend/(Cargo\.(toml|lock)|rust-toolchain\.toml)$|^\.github/scripts/release_files\.py$|^frontend/macos/scripts/package\.sh$", install=True),
    Risk("提示词、ACP、Agent 的版本和任务的执行",
         rf"{CRATE}(session/src/(acp/|(above|checks|converse|launch|mcp|member|open|steer|steering|turn)\.rs)|agents/src/(kinds|runtimes)/|runs/src/((orchestrator|attempts|lead|board)/|queue\.rs)|assets/pi/)",
         ("real",)),
    Risk("@ 引用文件的链接", rf"{CRATE}session/src/acp/mentions", ("real-at-files",)),
    Risk("回到原来的会话", rf"{CRATE}(session/src/(reopen|converse)|agents/src/(agent_records|kinds/))", ("real-reopened",)),
    Risk("派活", rf"{CRATE}(solos/src/(dispatch/|solo/(copy|in_project)\.rs)|session/src/hub\.rs|(holding|model)/src/dispatch\.rs|assets/employees/project-hub\.md)", ("real-hub-claude",)),
    Risk("管家收发的文字", rf"{CRATE}(assets/sidecar/|steward/src/(sidecar/|agent/work\.rs)|base/src/text\.rs)", ("real-steward-lines",)),
    Risk("管家折叠长对话", rf"{CRATE}(assets/sidecar/|steward/src/(sidecar/|agent/(back|conversation|work)\.rs))", ("real-steward-fold",)),
    Risk("管家的提示词和 Wiki", rf"{CRATE}steward/src/(wiki/|sources/|agent/prompts\.rs)", ("real-steward-wiki",)),
    Risk("管家重启后接着答", rf"{CRATE}steward/src/(agent/(cut_off|prompts|shell)|view/activity)\.rs", ("real-steward-cut-off",)),
    Risk("管家的提示词和对话历史", rf"{CRATE}(assets/sidecar/context\.mjs|steward/src/agent/(conversation|earlier|prompts)\.rs)", ("real-steward-long",)),
    Risk("路径、进程、运行组件和 Agent 的环境",
         rf"{CRATE}(base/src/(sys/|git/|(process|paths|files)\.rs)|agents/src/(runtimes/|(host_env|sandbox|environment|env_text|local_config)\.rs)|session/src/launch\.rs|model/src/worktrees/)",
         ("host-env", "repo-subfolder"), ("host-env", "repo-subfolder")),
)


@dataclass(frozen=True)
class Area:
    """A part of the product, by its files (a regular expression, in either case of letters), and the scenarios that stand for it: `mac` when the service or the
    Mac's app changed there, `service` on Windows without the app when the service did, `window` when the Windows app did. `also` are other tests of it."""
    name: str
    paths: str
    mac: tuple = ()
    window: tuple = ()
    service: tuple = ()
    also: tuple = ()


UPGRADE, PAGES = "just e2e-upgrade", "just e2e-browser"
# A file is of the first that knows it: the narrow ones come first, the last ones take what is left of a folder.
AREAS = (
    Area("存储的数据和迁移", r"janus-(migrations|store)/", ("restart",), also=(UPGRADE,)),
    Area("更新", r"^frontend/.*(updat|whatsnew|releasenotes|/releases\.cs|versions\.cs|installedapps|codesigning|velopack)", ("updates",), ("updates",)),
    Area("命令行", r"^backend/src/cli/|assets/(cli|home)/", ("cli",)),
    Area("语言", r"lang\.rs$|localization|\.lproj/", ("language",), ("preferences",)),
    Area("管家：飞书", r"feishu", ("feishu",), ("steward-feishu",)),
    Area("管家：聊天渠道里的文件", r"janus-file-text/|steward.*(channels/(files|give|reading)|agent/send_file|(store|view)/files|messagefiles)", ("steward-files",), ("steward-telegram",)),
    Area("管家：聊天渠道", r"steward.*(wechat|telegram|channel)|channelsection", ("wechat", "telegram"), ("steward-wechat", "steward-telegram")),
    Area("管家：本机的日历、提醒事项和备忘录", r"JanusApple/|steward.*apple", ("apple-apps",)),
    Area("管家：信息源和账号", r"steward.*(connect|source|accountdetails)|servicemarks|sourcemark|state/connectsheet", ("connectors",), ("steward-sources", "steward-accounts")),
    Area("管家：Wiki 和「关于你」", r"steward.*wiki|wikistore|wire/wiki|about_you", ("steward-wiki-sync", "about-you"), ("wiki", "wiki-sync")),
    Area("管家：收拾文件夹", r"steward.*tidy", ("steward-tidy",), ("steward-sources",)),
    Area("管家：简报页", r"routine|steward.*brief", ("steward-routines", "steward-brief"), ("steward-routines", "steward-briefs")),
    Area("管家：读会话", r"steward.*(sessions|earlier)|keptsession", ("steward-sessions",), ("steward-sources",)),
    Area("管家：自身状况", r"steward.*health", ("steward_health",), ("steward-health",)),
    Area("管家：跟进和主动告诉", r"steward.*(follow_?up|settling|held|today|undo)", ("steward-follow-ups", "steward-told", "undo-order"), ("steward-follow-ups", "steward-handoffs", "undo-order")),
    Area("管家：派出的活从 Git 看到什么", r"turn_git|worktrees/turn", ("steward-turn-git",), service=("chat-copies", "in-folder")),
    Area("管家：转交和项目", r"steward.*(projects|handoff|draftcard)", ("steward_chats", "steward_teams", "steward_reads", "steward-turn-git"), ("steward-handoffs", "steward-direct", "steward-asks")),
    Area("管家：资源库和 Shell", r"steward.*agent/(library|shell)", ("steward_library", "steward_shell")),
    Area("管家：对话的 Agent", r"steward.*agent/(conversation|cut_off|work)", ("steward", "steward-cut-off"), ("steward", "steward-long")),
    Area("管家", r"steward|assets/sidecar/", ("steward",), ("steward", "steward-long", "steward-settings")),
    Area("登录账号", r"/(login|sign_in)\.rs$", ("agent-login",)),
    Area("Pi", r"assets/pi/|kinds/pi/", ("pi",)),
    Area("运行组件", r"agents/src/runtimes/|agentruntime|runtimefact|runtimetext|logview", ("runtime-updates", "own_programs"), ("runtimes",), ("runtime-updates",)),
    Area("操作电脑", r"computer_?use", ("computer-use",), ("computer-use",)),
    Area("Agent 的环境和权限", r"host_?env|env_?(text|drafts)|sandbox|environment\.rs|local_config|permissions(page|view|settings)|macpermissions", ("host-env",), ("permissions",), ("host-env",)),
    Area("额度和用量", r"quota|usage", ("quota", "usage"), ("quota", "preferences")),
    Area("谁能用接口", r"janus-access/|other_?devices", ("access",), (), ("access",)),
    Area("回复里的代码和图", r"diagram|code_?(colors|language|marks|text)", ("reply-code",), ("first-path",)),
    Area("Artifact", r"artifact", ("artifacts",), ("pages",), also=(PAGES,)),
    Area("资源库", r"mcp|skill|code-mode/|janus-library/src/(view/|deliver|sources)|session/src/(router/|calls)|library(view|store|page|row)|/library\.swift|\.library|sessionresources|resources(view)?\.|recommended",
         ("skills", "mcp-eras"), ("library", "session-resources")),
    Area("值班", r"loop|schedule", ("loops",), ("loops",)),
    Area("项目记忆读提交记录", r"memory/commits", ("memory-commits",)),
    Area("项目记忆", r"memor|consolidation", ("memory",), ("memory",)),
    Area("招聘顾问", r"employees/recruiter\.md", ("real-recruiter",)),
    Area("提议数字员工", r"propos|library/src/offers", ("employees",), ("proposal", "hiring")),
    Area("数字员工和团队预设", r"employee|people(settings|menus|page)|directory|facepicker|avatar|preset|faces/|historyview|tidybox", ("employees", "employees-fixed"), ("employees", "presets")),
    Area("项目主控派活", r"dispatch|hub\.rs|project[-_]?hub", ("hub-chats", "hub-work", "project-hub-entry"), ("dispatch", "project-hub-entry")),
    Area("选人和拉人", r"crew|peoplepicker|whopicker|peoplelist|peoplesearch|pickfield|seats|startteam|worksentence", ("bring-in", "temporary-team"), ("bring-in", "start-team")),
    Area("Agent 自己派的子 Agent", r"subagent", ("subagents",), ("subagents",)),
    Area("用 @ 引用文件", r"mentions|suggest|draftcaret|/caret\.", ("at-files",), ("at-files", "writing")),
    Area("对话里的计划模式", r"plan_(mode|review|answer)|planask|requestcard\.plan", ("plan-mode",), ("plan-mode",)),
    Area("挑错", r"critique|critic\.rs", ("critique",), ("team-task",)),
    Area("收件箱", r"inbox", ("decisions",), ("inbox",)),
    Area("审批和提问", r"/(ask|ask_user|asked_first|first_asked|requests?|permission|questions|pending|asks|stops)\.|requestcard", ("decisions", "settled_asks", "as-it-comes"), ("requests", "answering")),
    Area("副本和直接改", r"worktrees/|/(copy|in_folder|in_project|committed_later|merge|merged_with_git|merge_backs)\.rs|base/src/git/", ("chat-copies", "worktrees", "in-folder"),
         service=("chat-copies", "worktrees", "in-folder")),
    Area("进程、路径和系统", r"base/src/(sys/|process|paths|files|layout)|janushome", ("processes", "repo-subfolder", "app-server"), ("service",), ("processes", "repo-subfolder")),
    Area("审阅和交付", r"diff|review|issues|/(changes|report|delivery|unfinished|edits)\.rs|deliver(y|ies)|changespane|docsource|document|/(docs|links|files|preview)\.rs", ("review", "doc-links", "unfinished"),
         ("changes", "delivery", "documents")),
    Area("回到原来的会话", r"session/src/reopen|/refusal\.rs|record/replaced", ("chat-reopened", "restart"), service=("restart",)),
    Area("排队和恢复", r"/(queue|recovery|recover|resume|parking|lifecycle|run_state)\.rs|queuedview", ("queue", "restart"), ("team-task",), ("restart",)),
    Area("第一次打开", r"get_?started|guide|tour|firstview|firstpage|startuppage", ("get-started", "guide", "tour"), ("get-started", "guide")),
    Area("团队任务", r"janus-runs/|model/src/run/|JanusRuns/|Janus\.Runs/|goalsheet|auditlog|lanes", ("goal-claude", "goal-codex", "controls"), ("team-task", "team-asks", "team-said")),
    Area("项目的顺序和撤销", r"janus-library/src/order|projectdrag|projectmover|projectorder|sidebar\.order|undo(step|stack)", ("project-order", "undo-order"), ("project-order", "undo-order")),
    Area("项目和侧栏", r"janus-holding/|project|sidebar|recordline|recordspart|morerecords|recordpager|folderfield", ("new-projects", "navigation"), ("project", "window")),
    Area("Agent 和设置", r"janus-(agents|setup)/|src/api/setup|agent(s|edit|setup)|settings|setup(line)?\.|generalpage|shortcut|helpblock|preferencesstore|feedback", ("setup", "setup-settings", "setup-editors", "general"),
         ("agent-editor", "settings", "preferences")),
    Area("对话", r"janus-solos/|model/src/(solo|chat)|JanusSolos/|Janus\.Solos/|start(page|view|store|draft)", ("chats", "project-chats"), ("first-path",)),
    Area("后台命令", r"background", ("background",), ("background",)),
    Area("会话", r"janus-(session|view)/|model/src/(session|record)/|(JanusSession|Janus\.(Session|Review|Markdown|Wire))/|composer|markdown|timeline|attachment|record(model|store|page)|conversation|sidepanel|sidewindows",
         ("sessions", "chats", "retract", "retract-forgets", "waiting"), ("writing", "taking-back", "session-bar", "chat-edits")),
    Area("窗口和系统", rf"{SWIFT}(Platform|Shell)?/|{CS}(Platform|Shell)/|^frontend/windows/src/Janus/|tray|notifier|windowcommand", ("app-server", "launch-at-login", "menu-bar", "navigation"), ("service", "window", "tray")),
    Area("应用的公共代码", rf"{SWIFT}(Base|Design|State|Wire|People)/|{CS}(Base|Design|State|People|Projects|Overview)/|^frontend/windows/Draws\.props$", ("chats", "navigation"), ("first-path", "enlarged")),
    Area("服务的公共代码", rf"{CRATE}(base|kernel|model|ports|assets|library)/|^backend/(src/|Cargo\.|rust|clippy)", ("setup", "goal-claude", "chats"), service=("setup", "restart")),
    Area("构建应用", r"^frontend/macos/(Info\.plist|Package\.|scripts/)|^frontend/windows/([^/]+$|scripts/)", ("app-server",), ("service",)),
)
# What drives the scenarios: a mistake there breaks them all, and a few show it.
DRIVING = Area("测试的驱动", rf"^backend/(e2e/(lib|system|stand_in\w*|model_api|shell_env|windows/run_scenarios)\.py|testdata/fake_)|^frontend/macos/e2e/[^/]+\.py|^frontend/macos/e2e/scenarios/__init__\.py"
               rf"|{SWIFT}Driver/|{CS}Driver/|^frontend/windows/e2e/product\.py", ("setup", "goal-claude"), ("first-path",), ("setup",))
# Not in the product: documents, the tests and what drives them. What tests a release without scenarios runs every time.
OUTSIDE = re.compile(rf"^[^/]+$|^(docs|examples|\.agents|\.claude|\.github)/|^backend/(e2e|testdata)/|^backend/crates/janus-(architecture|bench)/|^frontend/(macos|windows)/perf/|/(tests|testkit|flow_tests)/|(tests?|testkit)\.rs$"
                     rf"|\.test\.mjs$|stand-in|^frontend/macos/(Tests|e2e)/|^frontend/windows/(tests|e2e)/|{SWIFT}Driver/|{CS}Driver/|/\.(gitignore|editorconfig)$")


def area(path):
    """The part of the product `path` is of; None when no one said, or when it is not of the product."""
    return None if OUTSIDE.search(path) else next((a for a in AREAS if re.search(a.paths, path, re.I)), None)


@dataclass
class Scenarios:
    """All there are, each with its file: the Mac's, those of them Windows runs without the app, and the Windows app's."""
    mac: dict
    service: dict
    window: dict


# The steps of `just e2e` (all.py), by the names its report has them under.
MAC_STEPS = ("product", "backend", "browser", "upgrade", "app-tests", "scripts")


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
            return {"steps": list(MAC_STEPS), "scenarios": self.mac}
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
        for names, there, where in ((f.mac, found.mac, "Mac "), (f.service, found.service, " Windows 不开界面能跑的"), (f.window, found.window, " Windows 界面")):
            wrong += [f"「{f.name}」的 {n} 不是{where}场景" for n in names if n not in there]
        one_sided = not f.mac or not (f.service or f.window)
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


def plan(commit=None, everything=False, repo=ROOT):
    """What the acceptance of `commit` runs, or of the working tree."""
    found = scenarios(commit, repo)

    def whole(why):
        return Plan(list(found.mac), list(found.service), list(found.window), True, True, [f"跑全套：{why}"])
    if everything:
        return whole("指定了 --all")
    if wrong := unknown(found):
        raise SystemExit("验收要跑的清单（backend/e2e/release_scope.py）不对：\n" + "\n".join(f"- {w}" for w in wrong))
    try:
        base = last_release(commit or "HEAD", repo)
        files = changed(base, commit, repo) if base else []
    except subprocess.CalledProcessError as e:
        return whole(f"比不出上一个稳定版以来改了什么（{e.stderr.strip()[:200]}）")
    if not base:
        return whole("这里没有上一个稳定版的标签，不知道改了什么（先 git fetch --tags 再试）")

    mac, service, window = ({n for f in FEATURES for n in getattr(f, kind)} for kind in ("mac", "service", "window"))
    said = [f"和 {base} 比，改了 {len(files)} 个文件", f"固定清单：Mac {len(mac)} 个场景；Windows 界面 {len(window)} 个、不开界面 {len(service)} 个，加真实 Agent 接替身模型"]
    install = False
    for risk in RISKS:
        of = [f for f in files if re.search(risk.paths, f)]
        if not of:
            continue
        more = [f"{where} 加 {'、'.join(names)}" for where, names in (("Mac", risk.mac), ("Windows 不开界面", risk.service)) if names]
        said.append(f"{risk.name}（{of[0]}{f' 等 {len(of)} 个文件' if len(of) > 1 else ''}）：" + "；".join(more + (["Windows 装、更新、卸载"] if risk.install else [])))
        mac.update(risk.mac)
        service.update(risk.service)
        install |= risk.install
    if strange := [f for f in files if not OUTSIDE.search(f) and not area(f)]:
        said.append(f"⚠ 不知道属于哪一块、没有据此加场景的文件：{'、'.join(strange)}。在 backend/e2e/release_scope.py 的 AREAS 里补上")
    return Plan([n for n in found.mac if n in mac], [n for n in found.service if n in service], [n for n in found.window if n in window], install, False, said)


def told(p, system=None):
    """What `p` runs and why, for people."""
    lines = ["验收要跑的场景：", *(f"- {s}" for s in p.said)]
    if system != "windows":
        lines += [f"Mac，{len(p.mac)} 个场景：{'、'.join(p.mac)}"]
    if system != "mac":
        lines += [f"Windows 不开界面，{len(p.service)} 个场景：{'、'.join(p.service)}", f"Windows 界面，{len(p.window)} 个场景：{'、'.join(p.window)}",
                  f"Windows 另外：真实 Agent 接替身模型、旧数据升级、启动{'；打包，安装、更新和卸载' if p.install else ''}"]
    return "\n".join(lines)


# When everything last ran here and passed. Of this Mac and not of a checkout: a worktree goes when its work is done.
WHOLE_RUN = Path("~/.local/share/janus/e2e-whole.json")
WHOLE_EVERY = 7 * 24 * 3600


def note_whole(commit):
    at = WHOLE_RUN.expanduser()
    at.parent.mkdir(parents=True, exist_ok=True)
    at.write_text(json.dumps({"at": time.time(), "commit": commit}), encoding="utf-8")


def last_whole():
    """When everything last passed on this Mac, in seconds since 1970; None when nothing says."""
    try:
        return float(json.loads(WHOLE_RUN.expanduser().read_text(encoding="utf-8"))["at"])
    except (OSError, ValueError, KeyError, TypeError):
        return None


def overdue(system, at, how):
    """A line to say when everything last ran on `system` too long ago; None when it did not."""
    if at is not None and time.time() - at <= WHOLE_EVERY:
        return None
    return f"⚠ {system} " + ("没有全套通过的记录" if at is None else f"上次全套是 {int((time.time() - at) // 86400)} 天前") + f"，每周要跑一次：{how}。这次不拦"


MAC_WHOLE = "just e2e --all --packaged --real"


def main():
    ap = argparse.ArgumentParser(prog="just e2e-scope", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("commit", nargs="?")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--json", action="store_true", help="for a program: what runs, without why")
    args = ap.parse_args()
    p = plan(args.commit, args.all)
    print(json.dumps({"mac": p.mac, "service": p.service, "window": p.window, "install": p.install, "whole": p.whole}) if args.json else told(p))


if __name__ == "__main__":
    main()
