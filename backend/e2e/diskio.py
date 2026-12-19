#!/usr/bin/env python3
"""`just diskio <command>`: how many bytes a command writes to disk, with everything it starts
(docs/operations/20261031-testing.md#disk_writes).

The command runs as a launchd job of its own (`launchctl bootstrap` of a plist in a temporary
directory), so the system puts it in a resource coalition of its own: every process it starts,
however short-lived, adds its disk I/O to that coalition, and the kernel keeps the totals after
the process is gone. Sampling the processes instead loses the bytes a compiler or `git` writes
just before it exits. Inside the job this script restores the caller's environment and folder,
runs the command, and before it exits reads its own coalition's totals
(`coalition_info_resource_usage`). Output goes through a FIFO to the caller's terminal.

Not counted: processes the command has launchd or LaunchServices start (`open`, XPC services),
which get coalitions of their own, and writes the kernel makes for the file system itself. The
whole machine's write counter (`ioreg`, IOBlockStorageDriver) over the same time is printed as
side evidence; other programs write into it too.

`--top` measures nothing: it lists the coalitions alive now by what they wrote since they began
(for an app or a terminal, since it opened), with the processes in each, to see which program the
machine's writes come from.

Usage: just diskio [--json FILE] [--label NAME] -- <command …>
       just diskio --top [N]
"""

import argparse
import ctypes
import json
import os
import plistlib
import re
import resource
import shlex
import signal
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shell_env import undo_xcrun  # noqa: E402

# struct coalition_resource_usage (xnu osfmk/mach/coalition.h), the fields read here.
FIELDS = {"tasks_started": 0, "tasks_exited": 1, "bytes_read": 6, "bytes_written": 7,
          "logical_immediate_writes": 12, "logical_deferred_writes": 13,
          "logical_invalidated_writes": 14, "logical_metadata_writes": 15}
PROC_PIDCOALITIONINFO = 20
LABEL = "local.janus.diskio"
LIMITS = ("RLIMIT_NOFILE", "RLIMIT_NPROC")


def coalition_usage(pid=None):
    """The totals of the resource coalition `pid` (this process by default) belongs to."""
    libproc = ctypes.CDLL("/usr/lib/libproc.dylib")
    kernel = ctypes.CDLL("/usr/lib/system/libsystem_kernel.dylib")
    kernel.coalition_info_resource_usage.argtypes = [ctypes.c_uint64, ctypes.c_void_p, ctypes.c_size_t]
    ids = (ctypes.c_uint64 * 5)()
    if libproc.proc_pidinfo(pid or os.getpid(), PROC_PIDCOALITIONINFO, 0, ids, ctypes.sizeof(ids)) <= 0:
        raise OSError("no coalition info")
    usage = (ctypes.c_uint64 * 64)()
    if kernel.coalition_info_resource_usage(ids[0], usage, ctypes.sizeof(usage)) != 0:
        raise OSError("no coalition usage")
    return {name: usage[i] for name, i in FIELDS.items()}


def coalitions():
    """The resource coalitions alive now: {id: [names of their processes]}."""
    libproc = ctypes.CDLL("/usr/lib/libproc.dylib")
    n = libproc.proc_listallpids(None, 0)
    pids = (ctypes.c_int * (n + 256))()
    n = libproc.proc_listallpids(pids, ctypes.sizeof(pids))
    found, name = {}, ctypes.create_string_buffer(256)
    for pid in pids[:n]:
        ids = (ctypes.c_uint64 * 5)()
        # Another user's processes (root's daemons) do not say: their coalitions are left out.
        if libproc.proc_pidinfo(pid, PROC_PIDCOALITIONINFO, 0, ids, ctypes.sizeof(ids)) > 0:
            libproc.proc_name(pid, name, ctypes.sizeof(name))
            found.setdefault(ids[0], []).append(name.value.decode(errors="replace"))
    return found


def top(count):
    kernel = ctypes.CDLL("/usr/lib/system/libsystem_kernel.dylib")
    kernel.coalition_info_resource_usage.argtypes = [ctypes.c_uint64, ctypes.c_void_p, ctypes.c_size_t]
    rows = []
    for cid, names in coalitions().items():
        usage = (ctypes.c_uint64 * 64)()
        if kernel.coalition_info_resource_usage(cid, usage, ctypes.sizeof(usage)) == 0:
            rows.append((usage[FIELDS["bytes_written"]], usage[FIELDS["tasks_started"]], cid, names))
    rows.sort(reverse=True)
    total = machine_written()
    print(f"开机以来整机写盘 {gib(total)}，下面这些 coalition 合计 {gib(sum(r[0] for r in rows))}（其余是内核、root 的进程和已经结束的 coalition）")
    for written, tasks, cid, names in rows[:count]:
        common = sorted(set(names), key=names.count, reverse=True)[:6]
        print(f"{gib(written):>12}  {tasks:>11} 个进程  coalition {cid}：{'、'.join(common)}")


def machine_written():
    """Bytes the internal disks have written since boot (every program's, not only the command's)."""
    out = subprocess.run(["ioreg", "-c", "IOBlockStorageDriver", "-r", "-w0"], capture_output=True, text=True).stdout
    return sum(int(n) for n in re.findall(r'"Bytes \(Write\)"=(\d+)', out))


def inside(spec_path):
    """In the job: run the command as the caller would have, then leave the coalition's totals."""
    with open(spec_path) as f:
        spec = json.load(f)
    out = open(spec["fifo"], "w")
    os.chdir(spec["cwd"])
    # launchd starts a job with limits of its own (256 open files): the caller's soft limits, as
    # far as the job's hard ones allow.
    for name, soft in spec["limits"].items():
        _, hard = resource.getrlimit(getattr(resource, name))
        soft = hard if soft == resource.RLIM_INFINITY or (hard != resource.RLIM_INFINITY and soft > hard) else soft
        try:
            resource.setrlimit(getattr(resource, name), (soft, hard))
        except (ValueError, OSError) as e:
            print(f"diskio：没能把 {name} 设成 {soft}（{e}）", file=out, flush=True)
    before = coalition_usage()
    start = time.time()
    try:
        child = subprocess.Popen(spec["argv"], env=spec["env"], stdout=out, stderr=out, start_new_session=True)
    except OSError as e:
        print(f"diskio：没能启动 {spec['argv'][0]}（{e}）", file=out, flush=True)
        child = subprocess.Popen(["false"])
    signal.signal(signal.SIGTERM, lambda *_: (os.killpg(child.pid, signal.SIGTERM), sys.exit(143)))
    code = child.wait()
    seconds = time.time() - start
    after = coalition_usage()
    result = {k: after[k] - before[k] for k in after}
    result.update(code=code, seconds=round(seconds, 1))
    with open(spec["result"] + ".new", "w") as f:
        json.dump(result, f)
    os.replace(spec["result"] + ".new", spec["result"])
    out.close()
    # Stay until the caller takes the job down: launchd would otherwise count a quick exit as a crash.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    time.sleep(3600)


def gib(n):
    return f"{n / 2**30:.2f} GiB" if n >= 2**30 else f"{n / 2**20:.0f} MiB"


def measure(argv, label=None):
    """Run `argv` in a coalition of its own, its output on this terminal; its totals."""
    work = tempfile.mkdtemp(prefix="janus-diskio-")
    # The terminal's environment, not the one xcrun gave this Python (shell_env).
    spec = {"argv": argv, "cwd": os.getcwd(), "env": undo_xcrun(dict(os.environ)), "fifo": os.path.join(work, "out"),
            "result": os.path.join(work, "result.json"),
            "limits": {n: resource.getrlimit(getattr(resource, n))[0] for n in LIMITS}}
    os.mkfifo(spec["fifo"])
    with open(os.path.join(work, "spec.json"), "w") as f:
        json.dump(spec, f)
    job = f"{LABEL}.{os.getpid()}"
    plist = os.path.join(work, job + ".plist")
    with open(plist, "wb") as f:
        plistlib.dump({"Label": job, "ProgramArguments": [sys.executable, "-I", os.path.abspath(__file__), "--inside", os.path.join(work, "spec.json")],
                       "RunAtLoad": True, "KeepAlive": False, "ProcessType": "Standard", "Nice": os.nice(0),
                       "StandardErrorPath": os.path.join(work, "job.log")}, f)
    domain = f"gui/{os.getuid()}"
    disk_before = machine_written()
    subprocess.run(["launchctl", "bootstrap", domain, plist], check=True)
    stop = lambda *_: (subprocess.run(["launchctl", "bootout", f"{domain}/{job}"], capture_output=True), sys.exit(130))
    signal.signal(signal.SIGINT, stop)
    signal.signal(signal.SIGTERM, stop)
    def copy():
        # Opening the FIFO waits for the job to open its end; its output ends when the command's does.
        with open(spec["fifo"], "rb") as fifo:
            for chunk in iter(lambda: fifo.read1(65536), b""):
                sys.stdout.buffer.write(chunk)
                sys.stdout.flush()

    copier = threading.Thread(target=copy, daemon=True)
    copier.start()
    # The job leaves its result and stays; one that is gone without a result failed to start.
    while not os.path.exists(spec["result"]):
        if subprocess.run(["launchctl", "print", f"{domain}/{job}"], capture_output=True, text=True).stdout.count("pid = ") == 0:
            time.sleep(1)
            if not os.path.exists(spec["result"]):
                subprocess.run(["launchctl", "bootout", f"{domain}/{job}"], capture_output=True)
                log = os.path.join(work, "job.log")
                sys.exit("diskio：测量没能开始，launchd 任务的输出：\n" + (open(log).read() if os.path.exists(log) else "（没有）"))
        time.sleep(0.5)
    copier.join(5)
    subprocess.run(["launchctl", "bootout", f"{domain}/{job}"], capture_output=True)
    with open(spec["result"]) as f:
        result = json.load(f)
    result["machine_bytes_written"] = machine_written() - disk_before
    result["command"] = shlex.join(argv)
    if label:
        result["label"] = label
    for name in os.listdir(work):
        os.remove(os.path.join(work, name))
    os.rmdir(work)
    return result


def report(r):
    logical = r["logical_immediate_writes"] + r["logical_deferred_writes"]
    print(f"\n写盘（{r.get('label') or r['command']}）：{gib(r['bytes_written'])}，用时 {r['seconds']:.0f} 秒，"
          f"启动了 {r['tasks_started']} 个进程，退出码 {r['code']}\n"
          f"  写进文件 {gib(logical)}（其中写盘前就被删掉或覆盖的 {gib(r['logical_invalidated_writes'])}），"
          f"文件系统元数据 {gib(r['logical_metadata_writes'])}，读盘 {gib(r['bytes_read'])}\n"
          f"  同一时间整机写盘 {gib(r['machine_bytes_written'])}（含其他程序，只作旁证）", file=sys.stderr)


def main():
    if sys.argv[1:2] == ["--inside"]:
        return inside(sys.argv[2])
    if sys.argv[1:2] == ["--top"]:
        return top(int(sys.argv[2]) if len(sys.argv) > 2 else 15)
    p = argparse.ArgumentParser(usage="just diskio [--json FILE] [--label NAME] -- <command …>")
    p.add_argument("--json", help="把结果追加到这个 JSON Lines 文件（放在仓库之外）")
    p.add_argument("--label")
    p.add_argument("command", nargs=argparse.REMAINDER)
    a = p.parse_args()
    argv = a.command[1:] if a.command[:1] == ["--"] else a.command
    if not argv:
        p.error("缺少要测量的命令")
    if sys.platform != "darwin":
        sys.exit("只能在 macOS 上测量")
    r = measure(argv, a.label)
    report(r)
    if a.json:
        with open(a.json, "a") as f:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    sys.exit(r["code"])


if __name__ == "__main__":
    main()
