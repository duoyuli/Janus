#!/usr/bin/env python3
"""The installer end to end, on a Windows that is thrown away after: install as a person does, open the installed app, let its
service run an agent on the Node.js it brings, uninstall it while it runs, and look at what is left.

Usage: python install.py --package DIR --version V [--out DIR]     what scripts/package.py made

It installs into this account and works in its real Janus home. Where either is there already it refuses.
"""

import argparse
import glob
import json
import os
import subprocess
import sys
import time
import winreg

sys.dont_write_bytecode = True
if not hasattr(os, "getuid"):
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
sys.path[:0] = [HERE, os.path.join(ROOT, "frontend", "windows", "scripts"), os.path.join(ROOT, "frontend", "macos", "e2e"), os.path.join(ROOT, "backend", "e2e"),
                os.path.join(ROOT, "backend", "e2e", "windows")]

import lib  # noqa: E402
from app import App, drawn, run_scenario, write_report  # noqa: E402
from model_api import MODEL, ModelApi  # noqa: E402
from lib import free_addr, say, scratch, wait  # noqa: E402
from scenarios import leave, runs  # noqa: E402

FOLDER = os.path.join(os.environ["LOCALAPPDATA"], "Janus")
SHORTCUT = os.path.join(os.environ["APPDATA"], "Microsoft", "Windows", "Start Menu", "Programs", "Janus.lnk")
DESKTOP = os.path.join(os.environ["USERPROFILE"], "Desktop", "Janus.lnk")
HOME = os.path.join(os.environ["USERPROFILE"], ".janus")
ENTRY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Janus"
SYSTEM = os.environ["SystemRoot"]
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


def processes():
    """The programs that run from the installed folder: name to process ids."""
    found = {}
    asked = powershell("ConvertTo-Json -Compress @(Get-CimInstance Win32_Process | Where-Object ExecutablePath | Select-Object ProcessId,ExecutablePath)")
    for p in asked:
        if p["ExecutablePath"].lower().startswith(FOLDER.lower() + "\\"):
            found.setdefault(os.path.relpath(p["ExecutablePath"], FOLDER).lower(), []).append(p["ProcessId"])
    return found


def listening(pids):
    """The addresses these processes take connections on."""
    return {row["LocalAddress"] for row in powershell("ConvertTo-Json -Compress @(Get-NetTCPConnection -State Listen | Select-Object LocalAddress,OwningProcess)") if row["OwningProcess"] in pids}


def firewall():
    """The firewall's rules about a Janus: Windows writes them as it asks whether to let one onto the network."""
    return powershell("ConvertTo-Json -Compress @(Get-NetFirewallApplicationFilter | Where-Object Program -like '*janus*' | Select-Object -ExpandProperty Program)")


def files(folder):
    """The files in it. What a link in it leads to is elsewhere: an agent's own home leads back to the person's folders."""
    found = []
    for at, folders, names in os.walk(folder):
        folders[:] = [name for name in folders if not os.path.isjunction(os.path.join(at, name))]
        found += [os.path.relpath(os.path.join(at, name), folder) for name in names]
    return sorted(found)


class Ctx(lib.Ctx):
    def __init__(self, args, tmp, out):
        super().__init__(tmp=tmp, addr=free_addr(), version=args.version, home=HOME, out=out, app=None, model=None)
        self.setup = os.path.join(os.path.abspath(args.package), f"Janus-{args.version}-setup.exe")

    def open(self, name):
        """The installed app, on a computer with nothing but Windows to be found: no Node.js, no Python and no Git of this machine's."""
        bare = ";".join(os.path.join(SYSTEM, *p) for p in (("System32",), (), ("System32", "Wbem"), ("System32", "WindowsPowerShell", "v1.0")))
        self.app = App(os.path.join(FOLDER, "current", "Janus.exe"), HOME, self.addr, os.path.join(self.tmp, name), os.path.join(self.out, name + ".log"),
                       env={"PATH": bare, "JANUS_COMPUTER_USE_URL": "file:///nonexistent/", "JANUS_OTHER_DEVICES_HOST": ""})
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


def opens(ctx, c):
    """装好的应用打开窗口，启动自带的服务，用自带的 Node.js 装上并启动一个 Agent；退出时服务一起停下"""
    st = ctx.open("first")
    c(st["owned"] and st["backend"] == "ready", "应用启动了自带的服务并连上")
    meta = ctx.api("GET", "/api/meta")
    c(meta["version"] == ctx.version, f"服务的版本是 {meta['version']}")
    c(os.path.normcase(meta["home"]) == os.path.normcase(HOME), "数据在用户目录的 .janus 里，不在安装目录里")
    services = processes().get(os.path.join("current", "janus-server.exe"), [])
    c(services, "运行的是安装目录里的服务")
    at = listening(services)
    c(at == {"127.0.0.1", "::1"}, f"服务只监听这台电脑自己（{'、'.join(sorted(at))}）")
    rules = firewall()
    c(not rules, f"第一次打开后，防火墙没有为 Janus 添过规则，也就没有问过（{rules}）")
    ctx.app.do("shot installed-window")
    c(drawn(ctx.app.picture("installed-window")), "窗口画出来了（installed-window.png）")
    c((entry() or {}).get("DisplayVersion") == ctx.version, "「已安装的应用」里是人认得的版本号")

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

    service = processes().get(os.path.join("current", "janus-server.exe"), [])
    code = leave(ctx.app)
    c(code == 0 and service and wait(lambda: not any(runs(p) for p in service), "服务停下", 15), f"退出应用（退出码 {code}），服务也停下了")
    c(wait(lambda: not processes(), "安装目录里的程序都结束", 15), "没有留下进程")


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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--package", required=True)
    ap.add_argument("--version", required=True)
    ap.add_argument("--out", help="where the report, the pictures and the logs go")
    args = ap.parse_args()
    there = [p for p in (FOLDER, HOME) if os.path.exists(p)]
    if there or entry():
        raise SystemExit("这台电脑上已经有 Janus 或它的数据，不在这里试：它会装上又卸掉")
    tmp = scratch("janus-windows-install-")
    out = os.path.abspath(args.out or os.path.join(tmp, "report"))
    os.makedirs(out, exist_ok=True)
    ctx, results = Ctx(args, tmp, out), []
    stages = (("install", installs), ("open", opens), ("uninstall", leaves))
    for name, stage in stages:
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
    write_report(os.path.join(out, "report.md"), "Windows 安装包", results)
    failed = [r.name for r in results if not r.passed]
    say(f"{len(results) - len(failed)}/{len(stages)} 段通过" + (f"，没通过：{'、'.join(failed)}" if failed else "") + f"；报告在 {out}")
    return 1 if failed or len(results) < len(stages) else 0


if __name__ == "__main__":
    sys.exit(main())
