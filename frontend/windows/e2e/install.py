#!/usr/bin/env python3
"""The installer end to end, on a Windows that is thrown away after. DIR is what scripts/package.py made of a release.

    python install.py --package DIR --version V [--out DIR]
        whether it works at all, as a release is looked at before it goes out: install as a person does, open the installed app with its service,
        uninstall it while it runs, and look at what is left

    python install.py --package DIR --version V --next DIR --next-version V [--out DIR] [--official]
        what it does for people too, as `just e2e-windows run` tests it: its service runs an agent on the Node.js it brings, and it updates to the next release

Both were packed with --trial, so that the second is signed as the first asks. With --official the first has the keys of the ones for people, which ask for
Janus's own signature: it is held to refusing that second one, however it is signed.

It installs into this account and works in its real Janus home. Where either is there already it refuses.
"""

import argparse
import base64
import glob
import json
import os
import shutil
import subprocess
import sys
import threading
import time
import winreg

sys.dont_write_bytecode = True
if not hasattr(os, "getuid"):
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
sys.path[:0] = [HERE, os.path.join(ROOT, "frontend", "windows", "scripts"), os.path.join(ROOT, "frontend", "macos", "e2e"), os.path.join(ROOT, "backend", "e2e"),
                os.path.join(ROOT, "backend", "e2e", "windows"), os.path.join(ROOT, ".github", "scripts")]

import lib  # noqa: E402
from app import App, drawn, run_scenario, write_report  # noqa: E402
from model_api import MODEL, ModelApi  # noqa: E402
import release_files  # noqa: E402
from package import package_version  # noqa: E402
from lib import free_addr, say, scratch, wait  # noqa: E402
from releases import Releases  # noqa: E402
from scenarios import leave, runs  # noqa: E402
from staying import takes_icons  # noqa: E402

FOLDER = os.path.join(os.environ["LOCALAPPDATA"], "Janus")
SHORTCUT = os.path.join(os.environ["APPDATA"], "Microsoft", "Windows", "Start Menu", "Programs", "Janus.lnk")
DESKTOP = os.path.join(os.environ["USERPROFILE"], "Desktop", "Janus.lnk")
HOME = os.path.join(os.environ["USERPROFILE"], ".janus")
ENTRY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Janus"
SYSTEM = os.environ["SystemRoot"]
DUMPS = r"SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\Janus.exe"
WINDOWS = r"Software\Microsoft\Windows\CurrentVersion"
# What the app and Windows write for it as it is used: opening at sign-in, and notifications.
WRITTEN = ((WINDOWS + r"\Run", "Janus"), (WINDOWS + r"\Explorer\StartupApproved\Run", "Janus"), (r"Software\Classes\AppUserModelId\velopack.Janus", "Program"),
           (WINDOWS + r"\Notifications\Settings\velopack.Janus", "Enabled"), (WINDOWS + r"\PushNotifications\Backup\velopack.Janus", "setting"))


def written(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as there:
            return winreg.QueryValueEx(there, name)[0] is not None
    except FileNotFoundError:
        return False


def entry():
    """What Windows' list of installed apps says of Janus; None when it is not in it."""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, ENTRY) as key:
            return {name: value for name, value, _ in (winreg.EnumValue(key, i) for i in range(winreg.QueryInfoKey(key)[1]))}
    except FileNotFoundError:
        return None


def powershell(command):
    said = subprocess.run(["powershell", "-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8;" + command],
                          capture_output=True, encoding="utf-8", check=True).stdout.strip()
    return json.loads(said) if said else []


def processes(hooks=True):
    """The programs that run from the installed folder: name to process ids. The updater also starts the app for a moment
    to tell it what happens to it (`--veloapp-…`); without `hooks` those are left out."""
    found = {}
    asked = powershell("ConvertTo-Json -Compress @(Get-CimInstance Win32_Process | Where-Object ExecutablePath | Select-Object ProcessId,ExecutablePath,CommandLine)")
    for p in asked:
        if p["ExecutablePath"].lower().startswith(FOLDER.lower() + "\\") and (hooks or "--veloapp-" not in (p["CommandLine"] or "")):
            found.setdefault(os.path.relpath(p["ExecutablePath"], FOLDER).lower(), []).append(p["ProcessId"])
    return found


def services():
    """The installed services that run, each as its process id and when it began: Windows soon gives an id that is free to another program."""
    asked = powershell("ConvertTo-Json -Compress @(Get-CimInstance Win32_Process | Where-Object Name -eq 'janus-server.exe' | Where-Object ExecutablePath | "
                       "Select-Object ProcessId,ExecutablePath,@{n='Began';e={$_.CreationDate.Ticks}})")
    return {(p["ProcessId"], p["Began"]) for p in asked if p["ExecutablePath"].lower().startswith(FOLDER.lower() + "\\")}


def listening(pids):
    """The addresses these processes take connections on."""
    return {row["LocalAddress"] for row in powershell("ConvertTo-Json -Compress @(Get-NetTCPConnection -State Listen | Select-Object LocalAddress,OwningProcess)") if row["OwningProcess"] in pids}


def firewall():
    """The firewall's rules about a Janus: Windows writes them as it asks whether to let one onto the network."""
    return powershell("ConvertTo-Json -Compress @(Get-NetFirewallApplicationFilter | Where-Object Program -like '*janus*' | Select-Object -ExpandProperty Program)")


def keep_dumps(folder):
    """Have Windows keep the memory of a Janus that crashes, in `folder`. That is a setting of the whole computer: only where it is thrown away after."""
    if not os.environ.get("GITHUB_ACTIONS"):
        return
    try:
        with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, DUMPS, 0, winreg.KEY_WRITE | winreg.KEY_WOW64_64KEY) as key:
            winreg.SetValueEx(key, "DumpFolder", 0, winreg.REG_EXPAND_SZ, folder)
            winreg.SetValueEx(key, "DumpCount", 0, winreg.REG_DWORD, 2)
            # The whole of it: what WinUI ends the app over (0xC000027B) lies in the heap.
            winreg.SetValueEx(key, "DumpType", 0, winreg.REG_DWORD, 2)
    except PermissionError:
        say("不是管理员，应用崩溃时不会留下转储")


def crashes():
    """What Windows wrote down of a Janus that crashed since the computer started: in which module and where, and .NET's own words."""
    try:
        return powershell("ConvertTo-Json -Compress @(Get-WinEvent -ErrorAction SilentlyContinue -FilterHashtable @{LogName='Application';ProviderName='Application Error','Windows Error Reporting','.NET Runtime'} | "
                          "Where-Object Message -like '*Janus*' | ForEach-Object { $_.TimeCreated.ToString('o') + ' ' + $_.ProviderName + \"`n\" + $_.Message })")
    except (subprocess.CalledProcessError, ValueError) as e:
        return [f"读不到 Windows 的记录：{e}"]


def files(folder):
    """The files in it. What a link in it leads to is elsewhere: an agent's own home leads back to the person's folders."""
    found = []
    for at, folders, names in os.walk(folder):
        folders[:] = [name for name in folders if not os.path.isjunction(os.path.join(at, name))]
        found += [os.path.relpath(os.path.join(at, name), folder) for name in names]
    return sorted(found)


class Opened:
    """A process this script did not start, as much of `Popen` as `App` uses."""

    def __init__(self, pid):
        self.pid, self.returncode = pid, None

    def poll(self):
        return None if runs(self.pid) else 0

    def wait(self, timeout):
        wait(lambda: not runs(self.pid), f"{self.pid} 结束", timeout)

    def kill(self):
        subprocess.run(["taskkill", "/F", "/PID", str(self.pid)], capture_output=True)


class Ctx(lib.Ctx):
    def __init__(self, args, tmp, out):
        super().__init__(tmp=tmp, addr=free_addr(), version=args.version, home=HOME, out=out, app=None, github=None, model=None,
                         next=args.next and os.path.abspath(args.next), next_version=args.next_version, official=args.official)
        self.setup = os.path.join(os.path.abspath(args.package), release_files.names("windows", args.version)["installer"])

    def publish(self):
        """The next release, as GitHub would have it."""
        self.github = Releases(self.path("releases"))
        assets = []
        for name in os.listdir(self.next):
            if name.endswith((".nupkg", ".json", ".sig")):
                with open(os.path.join(self.next, name), "rb") as f:
                    self.github.files[name] = f.read()
                assets.append({"name": name, "browser_download_url": f"{self.github.url}/files/{name}"})
        self.assets = assets
        self.github.list.append({"tag_name": f"v{self.next_version}", "draft": False, "prerelease": False, "assets": assets, "body": "改了什么",
                                 "html_url": f"https://github.com/duoyuli/Janus/releases/tag/v{self.next_version}"})

    def restart_to_update(self):
        """The page's 「重启并更新」. The app ends at once and answers nothing, so `do` would wait in vain."""
        with open(os.path.join(self.app.dir, "cmd"), "w", encoding="utf-8") as f:
            f.write("update restart\n")

    def reopened(self, before):
        """The app the updater opened, in place of the one that ended."""
        now = lambda: [p for p in processes(hooks=False).get(os.path.join("current", "janus.exe"), []) if p != before]  # noqa: E731
        self.app.proc = Opened(wait(now, "应用重新打开", 120)[0])
        return self.app.ready("重新打开的应用连上服务")

    def open(self, name):
        """The installed app, on a computer with nothing but Windows to be found: no Node.js, no Python and no Git of this machine's."""
        bare = ";".join(os.path.join(SYSTEM, *p) for p in (("System32",), (), ("System32", "Wbem"), ("System32", "WindowsPowerShell", "v1.0")))
        self.app = App(os.path.join(FOLDER, "current", "Janus.exe"), HOME, self.addr, os.path.join(self.tmp, name), os.path.join(self.out, name + ".log"),
                       env={"PATH": bare, "JANUS_COMPUTER_USE_URL": "file:///nonexistent/", "JANUS_OTHER_DEVICES_HOST": "",
                            **({"JANUS_E2E_UPDATES": json.dumps({"releases": self.github.url, "install": True})} if self.github else {})})
        self.app.do("size 1100x720", timeout=120)
        return self.app.ready("装好的应用连上它自己的服务")

    def close(self):
        if self.app:
            self.app.quit()
            self.app.collect_shots(self.out)
            self.app = None


def installs(ctx, c):
    """安装包装进用户自己的目录，不要管理员，开始菜单和「已安装的应用」里有 Janus"""
    began = time.time()
    done = subprocess.run([ctx.setup, "--silent", "--log", os.path.join(ctx.out, "setup.log")], timeout=300)
    c(done.returncode == 0, f"安装完成（{time.time() - began:.0f} 秒，退出码 {done.returncode}）")
    there = [os.path.join("current", name) for name in ("Janus.exe", "janus-server.exe", "janus-code-mode.exe", os.path.join("node", "node.exe"))] + ["Update.exe"]
    c(all(os.path.isfile(os.path.join(FOLDER, name)) for name in there), "应用、服务、代码模式、Node.js 和更新程序都在用户自己的目录里")
    said = entry() or {}
    c(said.get("DisplayName") == "Janus" and said.get("InstallLocation", "").lower() == FOLDER.lower(), f"「已安装的应用」里有它（{said.get('DisplayName')} {said.get('DisplayVersion')}）")
    target = powershell(f"ConvertTo-Json -Compress @((New-Object -ComObject WScript.Shell).CreateShortcut('{SHORTCUT}').TargetPath)")[0] if os.path.exists(SHORTCUT) else ""
    c(target.lower().startswith(FOLDER.lower()) and os.path.exists(target), "开始菜单的快捷方式指向装好的应用")
    c(not os.path.exists(DESKTOP), "桌面上没有放快捷方式")
    c(not processes(), "静默安装之后没有自己打开")


def quits(ctx, c):
    """Quit the app, and nothing of it stays."""
    service = services()
    code = leave(ctx.app)
    c(code == 0 and service and wait(lambda: not service & services(), "服务停下", 15), f"退出应用（退出码 {code:#x}），服务也停下了")
    c(wait(lambda: not processes(), "安装目录里的程序都结束", 15), "没有留下进程")


def opens(ctx, c):
    """装好的应用打开窗口，启动自带的服务；退出时服务一起停下"""
    st = ctx.open("first")
    c(st["owned"] and st["backend"] == "ready", "应用启动了自带的服务并连上")
    meta = ctx.api("GET", "/api/meta")
    c(meta["version"] == ctx.version, f"服务的版本是 {meta['version']}")
    c(os.path.normcase(meta["home"]) == os.path.normcase(HOME), "数据在用户目录的 .janus 里，不在安装目录里")
    service = services()
    c(service, "运行的是安装目录里的服务")
    at = listening({pid for pid, _ in service})
    c(at == {"127.0.0.1", "::1"}, f"服务只监听这台电脑自己（{'、'.join(sorted(at))}）")
    rules = firewall()
    c(not rules, f"第一次打开后，防火墙没有为 Janus 添过规则，也就没有问过（{rules}）")
    ctx.app.do("shot installed-window")
    c(drawn(ctx.app.picture("installed-window")), "窗口画出来了（installed-window.png）")
    c((entry() or {}).get("DisplayVersion") == ctx.version, "「已安装的应用」里是人认得的版本号")
    quits(ctx, c)


def runs_an_agent(ctx, c):
    """用自带的 Node.js 装上并启动一个 Agent；退出时它们一起停下"""
    ctx.open("agent")
    # Pi asks the endpoint for its models as it starts, and has none to work with when nothing answers.
    ctx.model = model = ModelApi("exit")
    agent = ctx.api("POST", "/api/setup/agents", {"id": "pi-e2e", "kind": "pi", "name": "Pi", "auth": "apikey", "api": "openai-completions", "apiKey": "stand-in",
                                                  "baseUrl": model.url + "/v1", "model": MODEL}, timeout=300)
    ctx.api("POST", f"/api/agents/{agent['id']}/check")
    row = lambda: next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == agent["id"])  # noqa: E731
    ran = set()
    wait(lambda: ran.update(processes()) or row()["phase"] in ("ok", "failed", "error"), "Agent 装好并检查完", 300, 0.5)
    after = row()
    c(os.path.join("current", "node", "node.exe") in ran, "装和启动 Agent 时运行的是安装目录里的 Node.js")
    c(after["phase"] == "ok", f"路径里没有 Node.js 时，装上并启动了一个 Agent（{after['phase']}：{str(after.get('problem') or after.get('line'))[:300]}）")
    quits(ctx, c)


def unsigned(ctx, c, packages):
    """A release whoever can write to GitHub's could make, and nobody who has the key did."""
    files, release = ctx.github.files, ctx.github.list[0]
    manifest = release_files.MANIFEST
    kept = files[manifest]
    mine = release_files.read(kept)["windows"]

    def refuses(what, why="签名"):
        ctx.app.do("open updates")
        ctx.github.asked.clear()
        ctx.app.do("check-updates")
        st = ctx.app.until(lambda s: any(p.endswith(manifest) for p in ctx.github.asked) and s["update"]["title"] == "没能检查更新", what)
        time.sleep(3)  # With automatic updates on, it would have been fetched by now.
        c(why in st["update"]["problem"]["title"] and not any(p.endswith(".nupkg") for p in ctx.github.asked) and ctx.api("GET", "/api/meta")["version"] == ctx.version,
          f"{what}：一个更新文件也没有下载，旧版照常在用（{st['update']['problem']['title']}）")

    def lists(**part):
        files[manifest] = json.dumps({"platforms": {"windows": part}}).encode()

    lists(manifest=mine["manifest"])
    refuses("没有签名的新版本不装")
    lists(manifest=mine["manifest"], signature=base64.b64encode(files["strange.sig"]).decode())
    refuses("别人的钥匙签的不装")
    changed = json.loads(mine["manifest"])
    next(f for f in changed["files"] if f["kind"] == "full")["sha256"] = "0" * 64
    lists(manifest=json.dumps(changed), signature=mine["signature"])
    refuses("签名以后改过更新清单的不装")
    files[manifest] = kept
    if ctx.official:
        refuses("测试钥匙签的，正式版不装")
    else:
        release["tag_name"] = "v2999.02.02"
        refuses("签得对，但放到别的版本号下的不装", "更新清单")
        release["tag_name"] = f"v{ctx.next_version}"
    ctx.app.do("shot update-unsigned")
    c(drawn(ctx.app.picture("update-unsigned")), "更新页写着为什么没有更新（update-unsigned.png）")


def updates(ctx, c):
    """更新到下一个版本：没有签名、签得不对的不装；被改过的下载不装；换不上时旧版自己回来并说明；重试后换成新版，数据还在"""
    ctx.publish()
    st = ctx.open("update")
    packages = os.path.join(FOLDER, "packages")
    said = lambda s: s["update"]  # noqa: E731
    c(st["autoUpdate"] and st["updateChannel"] == "stable" and said(st)["enabled"], "默认自动更新，跟随稳定版")
    ctx.app.do("auto-update on" if ctx.official else "auto-update off")
    unsigned(ctx, c, packages)
    if ctx.official:
        return
    [base] = glob.glob(os.path.join(packages, "*-full.nupkg"))
    kept = shutil.copy(base, ctx.path("base"))
    st = ctx.app.until(lambda s: said(s)["action"] == "下载更新", "找到新版本", "check-updates")
    c(said(st)["latest"] == ctx.next_version, f"找到新版本（{said(st)['title']}，{said(st)['note']}）")

    ctx.github.broken = True
    ctx.app.do("update download")
    st = ctx.app.until(lambda s: said(s)["problem"], "说明下载的不对", timeout=180)
    c("不完整" in said(st)["problem"]["title"] and not [n for n in os.listdir(packages) if ctx.next_version in n or package_version(ctx.next_version) in n], f"被改过的下载没有留下，也没有装（{said(st)['problem']['title']}）")
    c(ctx.api("GET", "/api/meta")["version"] == ctx.version, "旧版照常在用")
    ctx.github.broken = False
    # Velopack clears its folder after a download that failed; most people's still have the package they installed from.
    shutil.copy(kept, base)
    ctx.github.asked.clear()
    ctx.app.do("update retry")
    ctx.app.until(lambda s: said(s)["action"] == "重启并更新", "下载并校验完", timeout=180)
    asked = [p for p in ctx.github.asked if p.endswith(".nupkg")]
    size = lambda paths: sum(len(ctx.github.files[p.rsplit("/", 1)[1]]) for p in paths)  # noqa: E731
    c(len(asked) == 1 and asked[0].endswith("-delta.nupkg"), f"只下载了和装着的这一版的差别（{size(asked) / 1e6:.1f} MB）")

    # A conversation at work: the model does not answer until it is let.
    answer, go = ctx.model.chat, threading.Event()
    ctx.model.chat = lambda body: go.wait(300) and answer(body)
    ctx.api("POST", "/api/setup/employees", {"id": "e2e", "name": "小周", "duty": "记账", "agent": "pi-e2e", "prompt": "x"})
    ctx.api("POST", "/api/start", {"who": {"employee": "e2e"}, "text": "你好"})
    at_work = lambda: ctx.api("GET", "/api/meta")["atWork"]  # noqa: E731
    wait(at_work, "对话开始做事", 90)
    ctx.app.do("update restart")
    st = ctx.app.until(lambda s: s["asked"], "更新前先问")
    c(st["asked"]["title"] == "现在重启并更新？" and at_work() and said(st)["action"] == "重启并更新", f"有对话在做事时点「重启并更新」会先问，回答「取消」后它接着做（{st['asked']['text']}）")
    ctx.app.do("auto-update on")
    time.sleep(8)  # Four times as long as a driven app waits for quiet.
    st = ctx.app.do("auto-update off")
    c(at_work() and said(st)["action"] == "重启并更新", "自动更新也等着，不打断它")
    go.set()
    wait(lambda: not at_work(), "对话做完", 90)

    # A file somebody has open in it keeps the folder from being swapped: a scanner, a terminal standing there.
    first = ctx.app.proc.pid
    before = services()
    began = time.time()
    with open(os.path.join(FOLDER, "current", "node", "LICENSE"), "rb"):
        ctx.restart_to_update()
        st = ctx.reopened(first)
    c(st["tray"]["windowShown"], "更新前开着的窗口，重新打开后也开着")
    c(ctx.api("GET", "/api/meta")["version"] == ctx.version and said(st)["title"] == f"没能更新到 {ctx.next_version}",
      f"换不上时旧版自己重新打开，说明没换上（{time.time() - began:.0f} 秒；{said(st)['problem']['title']}）")
    ctx.app.do("shot update-failed")
    c(before and not before & services(), "更新前先停下了原来的服务")

    second = ctx.app.proc.pid
    ctx.app.do("update retry")
    ctx.app.until(lambda s: said(s)["action"] == "重启并更新", "重新下载并校验完", timeout=180)
    # Where the taskbar takes no icon, a window put away could not be brought back: closing it quits, looked at once updated.
    clock = takes_icons()
    c(ctx.app.do()["tray"]["shown"] == clock, f"任务栏{'收图标，Janus 的在' if clock else '不收图标，Janus 也知道没有'}")
    if not clock:
        say("这台电脑的任务栏不收图标：更新时窗口开着，收起的那几项不看")
    else:
        ctx.app.do("answer yes", "close-window")
        ctx.app.until(lambda s: not s["tray"]["windowShown"], "窗口收起")
    began = time.time()
    ctx.restart_to_update()
    st = ctx.reopened(second)
    if clock:
        c(st["tray"]["shown"] and not st["tray"]["windowShown"], "更新前收起的窗口，更新后仍然收着，图标在任务栏里")
        st = ctx.app.do("tray", "size 1100x720")
        c(st["tray"]["windowShown"], "点图标，窗口出来")
    meta = ctx.api("GET", "/api/meta")
    c(said(st)["current"] == meta["version"] == ctx.next_version, f"应用和服务都是新版本 {meta['version']}（{time.time() - began:.0f} 秒后可用）")
    c(entry().get("DisplayVersion") == ctx.next_version and os.path.exists(SHORTCUT), "「已安装的应用」里是新版本，快捷方式还在")
    c(any(a["id"] == "pi-e2e" for a in ctx.api("GET", "/api/setup")["agents"]), "更新前添加的 Agent 还在")
    st = ctx.app.until(lambda s: said(s)["title"] == "已是最新", "再检查一次", "check-updates")
    c(not st["autoUpdate"], "关掉的自动更新仍然关着，没有更新的版本了")
    ctx.app.do("shot updated")
    c(drawn(ctx.app.picture("updated")), "新版本的窗口（updated.png）")
    if not clock:
        service = services()
        ctx.app.hand("answer yes", "close-window")
        wait(lambda: ctx.app.proc.poll() is not None, "应用退出", 30)
        c(service and wait(lambda: not service & services(), "服务停下", 30), "这台电脑的任务栏不收图标：关窗口就退出，服务也停下")


def leaves(ctx, c):
    """应用和服务运行着时卸载：程序、进程、快捷方式和「已安装的应用」里的那一项都没了，用户的数据一个文件不少"""
    ctx.open("second")
    c({os.path.join("current", "janus.exe"), os.path.join("current", "janus-server.exe")} <= set(processes()), "卸载时应用和服务都在运行")
    app = os.path.join(FOLDER, "current", "Janus.exe")
    for key, name in WRITTEN:
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as there:
            winreg.SetValueEx(there, name, 0, winreg.REG_SZ, f'"{app}"' if key.endswith(r"\Run") else app)
    before = files(os.path.join(HOME, "data"))
    # As Windows' own list of apps starts it, with nothing to answer.
    subprocess.run(entry()["QuietUninstallString"], timeout=180, check=True)
    c(wait(lambda: not processes(), "安装目录里的程序都结束", 60), "没有留下进程")
    c(wait(lambda: entry() is None, "从「已安装的应用」里消失", 60), "「已安装的应用」里没有它了")
    c(not os.path.exists(SHORTCUT), "开始菜单里没有它了")
    left = [key for key, name in WRITTEN if written(key, name)]
    c(not left, f"开机启动和通知的登记都清掉了（留下 {left}）")
    # The uninstaller cannot delete the program it is itself; it is gone a moment after.
    wait(lambda: not files(FOLDER) if os.path.exists(FOLDER) else True, "安装目录删掉", 60)
    c(True, "安装目录里没有留下文件")
    # The lock and what the database keeps beside itself while it is open come and go.
    passing = ("-wal", "-shm", "-journal")
    lost = [name for name in before if not name.endswith(passing) and not os.path.exists(os.path.join(HOME, "data", name))]
    c(before and not lost and os.path.isfile(os.path.join(HOME, "data", "janus.db")), f"用户的 .janus 还在（{len(before)} 个文件，少了 {len(lost)}：{lost[:5]}）")


def stages(args):
    """What is tried, in turn."""
    if not args.next:
        return {"install": installs, "open": opens, "uninstall": leaves}
    # The keys an app was packed with are all that --official is about.
    return {"install": installs, "open": opens, **({} if args.official else {"agent": runs_an_agent}), "update": updates, "uninstall": leaves}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--package", required=True)
    ap.add_argument("--version", required=True)
    ap.add_argument("--next", help="what was packed of the release after, with --previous; without it nothing is updated")
    ap.add_argument("--next-version")
    ap.add_argument("--official", action="store_true", help="--package has the keys of the ones for people, and takes nothing a test signed")
    ap.add_argument("--out", help="where the report, the pictures and the logs go")
    args = ap.parse_args()
    if bool(args.next) != bool(args.next_version) or args.official and not args.next:
        ap.error("--next 和 --next-version 要一起给，--official 也要它们")
    there = [p for p in (FOLDER, HOME) if os.path.exists(p)]
    if there or entry():
        raise SystemExit("这台电脑上已经有 Janus 或它的数据，不在这里试：它会装上又卸掉")
    tmp = scratch("janus-windows-install-")
    out = os.path.abspath(args.out or os.path.join(tmp, "report"))
    os.makedirs(out, exist_ok=True)
    ctx, results = Ctx(args, tmp, out), []
    keep_dumps(os.path.join(out, "dumps"))
    todo = stages(args)
    for name, stage in todo.items():
        try:
            results.append(run_scenario(stage, ctx, name))
        finally:
            ctx.close()
        if not entry():
            break  # Nothing is installed for the next one.
        for left in sum(processes().values(), []):  # What a stage that ended early left open.
            subprocess.run(["taskkill", "/F", "/PID", str(left)], capture_output=True)
    for log in glob.glob(os.path.join(HOME, "logs", "*.log")) + glob.glob(os.path.join(os.environ["LOCALAPPDATA"], "velopack", "*.log")):
        with open(log, encoding="utf-8", errors="replace") as said, open(os.path.join(out, "log-" + os.path.basename(log)), "w", encoding="utf-8") as kept:
            kept.write(said.read())
    if crashed := crashes():
        say(f"Janus 崩溃的记录在 crashes.log（{len(crashed)} 条），内存在 dumps 里")
        with open(os.path.join(out, "crashes.log"), "w", encoding="utf-8") as kept:
            kept.write("\n\n".join(crashed))
    write_report(os.path.join(out, "report.md"), "Windows 安装包", results)
    failed = [r.name for r in results if not r.passed]
    say(f"{len(results) - len(failed)}/{len(todo)} 段通过" + (f"，没通过：{'、'.join(failed)}" if failed else "") + f"；报告在 {out}")
    return 1 if failed or len(results) < len(todo) else 0


if __name__ == "__main__":
    sys.exit(main())
