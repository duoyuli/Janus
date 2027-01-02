#!/usr/bin/env python3
"""Tests of the end-to-end tests' virtual machine without one: the image's download (vm_setup.Image)
against a registry made here, and the guard (vm.guard) with a stand-in for Tart: what is left when
whoever asked for a machine ends, however it ends, and that a second one waits; and that a
credential the real scenarios take along (vm.Given, credentials.py) does not come back. Run:
`python3 -I backend/e2e/test_vm.py` (run as a script, it writes no bytecode into the checkout).
"""

import ast
import contextlib
import errno
import hashlib
import http.server
import inspect
import io
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import tempfile
import textwrap
import threading
import time
import types
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "testdata"), os.path.join(HERE, "..", "..", "frontend", "macos", "e2e")]

from lib import Failure  # noqa: E402
from local_http import LocalServer  # noqa: E402
import credentials  # noqa: E402
import product  # noqa: E402
import macvm  # noqa: E402
import vm  # noqa: E402
import vm_setup  # noqa: E402
import window_tests  # noqa: E402
from window_tests import verdict  # noqa: E402

LAYERS = [os.urandom(250_000), os.urandom(90_000), b"config"]


def digest(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


class Registry:
    """A registry with one image, which sends its blobs from another address, as ghcr.io does. It
    drops each connection after `drop` bytes and counts what it sent."""

    def __init__(self):
        self.blobs = {digest(b): b for b in LAYERS}
        self.manifest = json.dumps({"layers": [{"digest": digest(b), "size": len(b)} for b in LAYERS[:2]],
                                    "config": {"digest": digest(LAYERS[2]), "size": len(LAYERS[2])}}).encode()
        self.drop, self.sent, self.tokens_at_storage, self.refuse = None, 0, [], None
        registry = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                name = self.path.rpartition("/")[2]
                if self.path.startswith("/token"):
                    return self.answer(200, b'{"token": "secret"}')
                if self.path.startswith("/storage/"):
                    if registry.refuse:
                        return self.answer(registry.refuse, b"")
                    registry.tokens_at_storage.append(self.headers.get("Authorization"))
                    first, last = map(int, re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers["Range"]).groups())
                    return self.answer(206, registry.blobs[name][first:last + 1], registry.drop)
                if self.headers.get("Authorization") != "Bearer secret":
                    return self.answer(401, b"")
                if "/manifests/" in self.path:
                    return self.answer(200, registry.manifest)
                self.send_response(307)
                self.send_header("Location", f"{registry.url}/storage/{name}")
                self.end_headers()

            def answer(self, status, body, drop=None):
                self.send_response(status)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                registry.sent += len(body[:drop])
                self.wfile.write(body[:drop])

            def log_message(self, *a):
                pass

        self.server = LocalServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


class Download(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-e2e-test-")
        self.addCleanup(tmp.cleanup)
        self.dir, self.registry = tmp.name, Registry()
        self.addCleanup(self.registry.server.server_close)
        self.addCleanup(self.registry.server.shutdown)
        for patch in (mock.patch.object(vm_setup.Image, "PART", 100_000), mock.patch.object(vm_setup, "say", lambda *_: None)):
            patch.start()
            self.addCleanup(patch.stop)

    def image(self, wanted=None):
        return vm_setup.Image("some/image", wanted or digest(self.registry.manifest), self.dir, self.registry.url, at_once=2)

    def here(self):
        return {p.name: p.read_bytes() for p in pathlib.Path(self.dir).iterdir()}

    def assertWhole(self):
        self.assertEqual(self.here(), {"manifest.json": self.registry.manifest, **{digest(b).split(":")[1]: b for b in LAYERS}})

    def test_goes_on_after_dropped_connections(self):
        self.registry.drop = 60_000
        image = self.image()
        with mock.patch.object(image.stop, "wait", lambda seconds: seconds > 10 or image.stop.is_set()):
            image.download()
        self.assertWhole()

    def test_goes_on_where_an_earlier_run_was_stopped(self):
        whole = digest(LAYERS[0]).split(":")[1]
        for i, have in ((0, 100_000), (1, 30_000)):
            with open(os.path.join(self.dir, f"{whole}.{i}"), "wb") as f:
                f.write(LAYERS[0][i * 100_000:i * 100_000 + have])
        self.image().download()
        self.assertWhole()
        self.assertEqual(self.registry.sent - len(b'{"token": "secret"}') - len(self.registry.manifest), sum(map(len, LAYERS)) - 130_000)

    def test_the_token_does_not_follow_to_the_storage(self):
        self.image().download()
        self.assertEqual(set(self.registry.tokens_at_storage), {None})

    def test_a_layer_changed_on_the_way_is_refused_and_not_kept(self):
        bad = digest(LAYERS[1])
        self.registry.blobs[bad] = bytes(len(LAYERS[1]))
        with self.assertRaisesRegex(Failure, "SHA-256"):
            self.image().download()
        self.assertFalse([n for n in self.here() if n.startswith(bad.split(":")[1])])
        self.registry.blobs[bad] = LAYERS[1]
        self.image().download()
        self.assertWhole()

    def test_a_refusal_for_good_ends_it_and_what_is_here_stays(self):
        part = os.path.join(self.dir, digest(LAYERS[0]).split(":")[1] + ".0")
        with open(part, "wb") as f:
            f.write(LAYERS[0][:30_000])
        self.registry.refuse = 403
        with self.assertRaisesRegex(Failure, "HTTP 403"):
            self.image().download()
        self.assertEqual(os.path.getsize(part), 30_000)
        self.registry.refuse = None
        self.image().download()
        self.assertWhole()

    def test_a_full_disk_ends_it(self):
        full = mock.Mock(**{"write.side_effect": OSError(errno.ENOSPC, os.strerror(errno.ENOSPC))})
        keep = vm_setup.Image._keep
        with mock.patch.object(vm_setup.Image, "_keep", lambda image, f, block: keep(image, full, block)), self.assertRaisesRegex(Failure, "写不进磁盘"):
            self.image().download()

    def test_another_list_of_layers_is_refused(self):
        with self.assertRaisesRegex(Failure, "清单"):
            self.image("sha256:" + "0" * 64).download()
        self.assertEqual(self.here(), {})

    def test_a_pinned_file_that_does_not_match_is_refused(self):
        source = os.path.join(self.dir, "tool.tar.gz")
        with open(source, "wb") as f:
            f.write(b"something else")
        with mock.patch.object(vm_setup, "DOWNLOADS", os.path.join(self.dir, "downloads")):
            with self.assertRaisesRegex(Failure, "SHA-256"):
                vm_setup.fetch("Tool", {"version": "1", "url": "file://" + source, "sha256": "0" * 64})
            self.assertEqual(os.listdir(vm_setup.DOWNLOADS), [])


# Stands in for `tart`: a machine is its folder, with the process that "runs" it.
TART = """#!/bin/sh
vms="$TART_HOME/vms"
echo "$1" >> "$TART_HOME/calls"
case $1 in
clone) mkdir "$vms/$3" ;;
run) echo $$ > "$vms/$2/pid"; exec sleep 600 ;;
ip) echo 192.0.2.1 ;;
stop) kill "$(cat "$vms/$2/pid")" ;;
delete) rm -r "$vms/$2" ;;
rename) mv "$vms/$2" "$vms/$3" ;;
esac
"""
# The guard, with a lock of the test's own and a machine that is ready as soon as it runs.
GUARD = "import os, sys; sys.path.insert(0, sys.argv[1]); import vm; vm.LOCK = sys.argv[2]; PID = vm.vm_dir(vm.NAME) + '/pid'; vm._desktop = lambda ip: os.path.exists(PID) and os.path.getsize(PID); vm.Machine.ssh = lambda m, *a, **kw: os.kill(int(open(PID).read()), 15); vm.guard(4, 8, 'base', 'someone')"
# Whoever asks for a machine: says it has one, then waits.
# Started from a script's `&`, it would be born deaf to an interrupt.
ASKER = """import signal, subprocess, sys, time
signal.signal(signal.SIGINT, signal.default_int_handler)
p = subprocess.Popen([sys.executable, "-I", "-c", sys.argv[1], *sys.argv[2:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, start_new_session=True)
print(p.stdout.readline(), end="", flush=True)
time.sleep(600)
"""


class Guard(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-e2e-test-")
        self.addCleanup(tmp.cleanup)
        self.home = os.path.join(tmp.name, "mac-vm")
        self.vms = os.path.join(self.home, "tart", "vms")
        self.args = [GUARD, HERE, os.path.join(self.home, "lock")]
        self.env = dict(os.environ, JANUS_E2E_VM_HOME=tmp.name)
        with mock.patch.object(vm_setup, "DATA", self.home):
            os.makedirs(os.path.dirname(vm_setup.tart()))
            with open(vm_setup.tart(), "w") as f:
                f.write(TART)
            os.chmod(vm_setup.tart(), 0o755)
        os.makedirs(self.vms)

    def ask(self):
        """A process that asks for a machine."""
        # Interrupted, it prints where: not part of the test's own output.
        p = subprocess.Popen([sys.executable, "-I", "-c", ASKER, *self.args], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.addCleanup(p.stdout.close)
        self.addCleanup(p.wait)
        self.addCleanup(p.kill)
        return p

    def guard(self):
        p = subprocess.Popen([sys.executable, "-I", "-c", *self.args], env=self.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        for done in (p.stdin.close, p.stdout.close, p.wait, p.kill):
            self.addCleanup(done)
        return p

    def pid(self):
        with open(os.path.join(self.vms, vm.NAME, "pid")) as f:
            return int(f.read())

    def assertGone(self, pid):
        end = time.time() + 20
        while time.time() < end:
            running = subprocess.run(["ps", "-p", str(pid)], capture_output=True).returncode == 0
            if not running and os.listdir(self.vms) == []:
                return
            time.sleep(0.05)
        self.fail(f"left: {os.listdir(self.vms)}, the machine's process {'runs' if running else 'ended'}")

    def test_the_machine_ends_with_whoever_asked_for_it(self):
        for how in (signal.SIGINT, signal.SIGTERM, signal.SIGKILL):
            with self.subTest(how=how):
                p = self.ask()
                self.assertEqual(p.stdout.readline(), "ip 192.0.2.1\n")
                pid = self.pid()
                p.send_signal(how)
                self.assertGone(pid)

    def test_the_machine_ends_with_its_guard(self):
        p = self.guard()
        self.assertEqual(p.stdout.readline(), "ip 192.0.2.1\n")
        pid = self.pid()
        p.terminate()
        self.assertGone(pid)

    def test_only_a_machine_that_times_something_keeps_its_priority(self):
        tells = self.args[0].replace("vm.guard(4, 8, 'base', 'someone')", "vm._lower = lambda: print('lowered', flush=True); vm.guard(4, 8, 'base', 'someone', *sys.argv[3:])")
        for more, want in ((["first"], ["ip 192.0.2.1\n"]), ([], ["lowered\n", "ip 192.0.2.1\n"])):
            with self.subTest(more=more):
                self.args = [tells, *self.args[1:3], *more]
                p = self.guard()
                self.assertEqual([p.stdout.readline() for _ in want], want)
                pid = self.pid()
                p.terminate()
                self.assertGone(pid)

    def test_a_second_machine_waits_for_the_first(self):
        first, second = self.guard(), self.guard()
        said = {}
        for p in (first, second):
            said[p] = p.stdout.readline()
        has = first if said[first].startswith("ip") else second
        waits = second if has is first else first
        self.assertTrue(said[has].startswith("ip "), said)
        self.assertTrue(said[waits].startswith("wait "), said)
        with open(os.path.join(self.home, "tart", "calls")) as f:
            self.assertEqual(f.read().split().count("run"), 1)
        has.stdin.close()
        self.assertEqual(waits.stdout.readline(), "ip 192.0.2.1\n")
        waits.stdin.close()
        self.assertEqual(waits.wait(20), 0)
        self.assertEqual(os.listdir(self.vms), [])

    def test_a_kept_machine_takes_the_place_of_the_earlier_one(self):
        os.makedirs(os.path.join(self.vms, "copy-app"))
        pathlib.Path(self.vms, "copy-app", "old").touch()
        p = self.guard()
        self.assertEqual(p.stdout.readline(), "ip 192.0.2.1\n")
        p.stdin.write("keep copy-app\n")
        p.stdin.close()
        self.assertEqual(p.stdout.read(), "kept\n")
        self.assertEqual(p.wait(20), 0)
        self.assertEqual(os.listdir(self.vms), ["copy-app"])
        self.assertEqual(os.listdir(os.path.join(self.vms, "copy-app")), ["pid"])

    def test_who_uses_the_machine_is_told_to_who_waits(self):
        has = self.guard()
        self.assertEqual(has.stdout.readline(), "ip 192.0.2.1\n")
        self.assertIn("someone", self.guard().stdout.readline())
        with open(os.path.join(self.home, "running.json")) as f:
            self.assertEqual(json.load(f), {"ip": "192.0.2.1", "for": "someone"})
        has.stdin.close()
        self.assertEqual(has.wait(20), 0)
        self.assertFalse(os.path.exists(os.path.join(self.home, "running.json")))

    def test_one_that_waits_leaves_the_running_one_alone(self):
        has = self.guard()
        self.assertEqual(has.stdout.readline(), "ip 192.0.2.1\n")
        waits = self.guard()
        self.assertTrue(waits.stdout.readline().startswith("wait "))
        waits.stdin.close()
        self.assertEqual(waits.wait(20), 0)
        os.kill(self.pid(), 0)
        self.assertEqual(os.listdir(self.vms), [vm.NAME])
        has.stdin.close()
        self.assertEqual(has.wait(20), 0)

    def test_one_that_waits_ends_cleanly_when_stopped(self):
        has = self.guard()
        self.assertEqual(has.stdout.readline(), "ip 192.0.2.1\n")
        waits = self.guard()
        self.assertTrue(waits.stdout.readline().startswith("wait "))
        # Whoever asked is still there: its end of the pipe is open.
        waits.terminate()
        self.assertEqual(waits.wait(20), 0)
        has.stdin.close()
        self.assertEqual(has.wait(20), 0)

    def test_what_a_killed_guard_left_is_cleared_before_the_next(self):
        p = self.guard()
        self.assertEqual(p.stdout.readline(), "ip 192.0.2.1\n")
        left = self.pid()
        p.kill()
        p.wait()
        # Its machine is still there: nothing was left to end it.
        self.assertEqual(os.listdir(self.vms), [vm.NAME])
        p = self.guard()
        self.assertEqual(p.stdout.readline(), "ip 192.0.2.1\n")
        self.assertNotEqual(self.pid(), left)
        self.assertNotEqual(subprocess.run(["ps", "-p", str(left)], capture_output=True).returncode, 0)
        p.stdin.close()
        self.assertEqual(p.wait(20), 0)


class Home(unittest.TestCase):
    """Where the machines are: each script asked, with a home of its own."""
    ASKED = "import sys; sys.path[:0] = sys.argv[1:]; import vm_setup, winvm; print(vm_setup.DATA); print(winvm.HOME)"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-e2e-test-")
        self.addCleanup(tmp.cleanup)
        self.home = tmp.name
        self.config = pathlib.Path(self.home, ".config/janus/vm.json")
        self.config.parent.mkdir(parents=True)

    def ask(self, chosen=""):
        return subprocess.run([sys.executable, "-I", "-c", self.ASKED, HERE, os.path.join(HERE, "windows_vm")], env=dict(os.environ, HOME=self.home, JANUS_E2E_VM_HOME=chosen), capture_output=True, text=True)

    def test_without_a_configuration_they_are_in_the_default_place(self):
        self.assertEqual(self.ask().stdout.split(), [f"{self.home}/.local/share/janus/mac-vm", f"{self.home}/.local/share/janus/windows-vm"])

    def test_the_configuration_places_each(self):
        self.config.write_text(json.dumps({"macos": "/disk/vm/macos", "windows": "~/vm/windows"}))
        self.assertEqual(self.ask().stdout.split(), ["/disk/vm/macos", f"{self.home}/vm/windows"])
        self.config.write_text(json.dumps({"windows": "/disk/vm/windows"}))
        self.assertEqual(self.ask().stdout.split(), [f"{self.home}/.local/share/janus/mac-vm", "/disk/vm/windows"])

    def test_the_environment_goes_before_the_configuration(self):
        self.config.write_text(json.dumps({"macos": "/disk/vm/macos"}))
        self.assertEqual(self.ask("/other").stdout.split(), ["/other/mac-vm", "/other/windows-vm"])

    def test_a_wrong_configuration_is_not_passed_over(self):
        for text in ("{", "[]", '{"mac": "/disk/a"}', '{"macos": 1}', '{"macos": ""}', '{"macos": "vm/macos"}', '{"macos": "/"}', '{"macos": "~"}',
                     '{"macos": "/disk/vm", "windows": "/disk/vm"}', '{"macos": "/disk/vm", "windows": "/disk/vm/windows"}'):
            with self.subTest(text):
                self.config.write_text(text)
                done = self.ask()
                self.assertNotEqual(done.returncode, 0, done.stdout)
                self.assertIn("vm.json", done.stderr)


class Remove(unittest.TestCase):
    def test_what_else_is_in_the_chosen_folder_stays(self):
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as disk:
            pathlib.Path(disk, "photo").touch()
            pathlib.Path(disk, "windows-vm").mkdir()
            pathlib.Path(disk, "mac-vm", "tart").mkdir(parents=True)
            done = subprocess.run([sys.executable, "-I", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import vm_setup; vm_setup.LOCK = sys.argv[2]; vm_setup.remove()", HERE, disk + "/lock"],
                                  env=dict(os.environ, JANUS_E2E_VM_HOME=disk), capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(sorted(os.listdir(disk)), ["lock", "photo", "windows-vm"])


    def test_other_applications_copies_are_not_removed_with_it(self):
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as disk, mock.patch.object(vm_setup, "DATA", disk + "/mac-vm"), \
                mock.patch.object(vm_setup, "TART_HOME", disk + "/mac-vm/tart"), mock.patch.object(vm_setup, "LOCK", disk + "/lock"):
            os.makedirs(disk + "/mac-vm/tart/vms/copy-other")
            with self.assertRaisesRegex(Failure, "other"):
                vm_setup.remove()
            self.assertTrue(os.path.isdir(disk + "/mac-vm/tart/vms/copy-other"))


class OtherApplications(unittest.TestCase):
    """macvm.py, with no machine."""

    def test_it_reaches_the_machine_of_its_own_session_alone(self):
        with mock.patch.object(vm, "running", return_value={"ip": "192.0.2.1", "for": "someone"}):
            for mine in ({}, {"MACVM_IP": "192.0.2.9"}):
                with self.subTest(mine), mock.patch.dict(os.environ, mine, clear=True), self.assertRaisesRegex(Failure, "someone"):
                    macvm.machine()
            with mock.patch.dict(os.environ, {"MACVM_IP": "192.0.2.1"}):
                self.assertEqual(macvm.machine().ip, "192.0.2.1")
        with mock.patch.object(vm, "running", return_value={}), self.assertRaisesRegex(Failure, "没有虚拟机在运行"):
            macvm.machine()

    def session(self, given, code):
        """What a session that is to be kept closes its machine with."""
        m = mock.Mock(ip="192.0.2.1")
        m.ssh.return_value.returncode = 0 if given else 1
        args = types.SimpleNamespace(copy=None, save="app", holder="", command=["sh", "-c", f"exit {code}"])
        with mock.patch.object(vm, "start", return_value=m), mock.patch.object(macvm, "_keep_host_key"), contextlib.redirect_stdout(io.StringIO()):
            try:
                self.assertEqual(macvm.session(args), code)
            finally:
                m.close.assert_called_once()
        return m.close.call_args.args[0]

    def test_a_machine_is_kept_only_when_the_command_succeeded(self):
        self.assertEqual(self.session(given=False, code=0), "copy-app")
        self.assertIsNone(self.session(given=False, code=3))

    def test_one_that_was_given_credentials_is_not_kept(self):
        with self.assertRaisesRegex(Failure, "凭据"):
            self.session(given=True, code=0)


class Report(unittest.TestCase):
    def test_it_names_the_files_where_they_are_here(self):
        there, m = vm.guest_dir("product", "out"), vm.Machine("192.0.2.1")
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as into:
            # A scenario of this Mac's still writes its log there.
            log = pathlib.Path(into, "report", "janus-real.log")
            log.parent.mkdir()
            log.write_text(there)
            pathlib.Path(into, "home").mkdir()

            def pull(step, name, to, given):
                os.makedirs(os.path.join(to, "report", "app"))
                os.makedirs(os.path.join(to, "home"))
                pathlib.Path(to, "report", "report.json").write_text(f'{{"error": "{there}/report/app/a.png"}}')
            with mock.patch.object(m, "run", return_value=1), mock.patch.object(m, "pull", pull):
                self.assertEqual(m.run_test("product", [], {}, into), 1)
            self.assertEqual(pathlib.Path(into, "report", "report.json").read_text(), f'{{"error": "{into}/report/app/a.png"}}')
            self.assertEqual(log.read_text(), there)
            self.assertEqual(sorted(os.listdir(into)), ["home", "home-vm", "report"])


class Push(unittest.TestCase):
    def test_only_what_git_would_take_goes_in(self):
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as tmp:
            root, inner = pathlib.Path(tmp, "root"), pathlib.Path(tmp, "root", "inner")
            for repo in (root, inner):
                repo.mkdir()
                subprocess.run(["git", "init", "-q", repo], check=True)
                pathlib.Path(repo, ".gitignore").write_text(".env\n")
                pathlib.Path(repo, ".env").write_text("secret")
                pathlib.Path(repo, "code").write_text("code")
            built = pathlib.Path(tmp, "built")
            built.write_text("built")
            m = vm.Machine("192.0.2.1")
            with mock.patch.object(vm, "ROOT", str(root)), mock.patch.object(vm, "HOME", tmp + "/guest"), mock.patch.object(m, "_ssh", lambda command: ["/bin/sh", "-c", command]):
                m.push("step", {"bin/janus": str(built)})
            there = pathlib.Path(tmp, "guest", "run", "step")
            got = {str(p.relative_to(there)) for p in there.rglob("*") if p.is_file() and ".git/" not in str(p)}
            self.assertEqual(got, {"bin/janus", "repo/.gitignore", "repo/code"})


class Credentials(unittest.TestCase):
    """What `Given` puts in the machine stays there, whatever the test there does with it. The
    machine is a folder here, its commands run by this Mac's shell."""
    SECRET = 'sk-test-"quoted"-0123456789abcdef'
    IN_JSON = json.dumps(SECRET)[1:-1]

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-e2e-test-")
        self.addCleanup(tmp.cleanup)
        self.into, self.said, self.commands = pathlib.Path(tmp.name, "into"), [], []
        self.into.mkdir()
        self.given = vm.Given({"data/secrets/agents/a.json": json.dumps({"apiKey": self.SECRET}).encode()}, [self.SECRET], ["real-a/home/data/secrets"])
        self.m = vm.Machine("192.0.2.1")

        def ssh(command):
            self.commands.append(command)
            return ["/bin/sh", "-c", command]

        for patch in (mock.patch.object(vm, "HOME", tmp.name + "/guest"), mock.patch.object(self.m, "_ssh", ssh), mock.patch.object(vm, "say", self.said.append)):
            patch.start()
            self.addCleanup(patch.stop)
        self.there = pathlib.Path(vm.guest_dir("product"))

    def run_test(self, wrote, printed=(), ends=0):
        """`run_test` of a test that finds its credentials, writes `wrote` ({path in `out`: bytes}),
        prints `printed` and ends with a code or a failure."""
        def run(step, argv, env, line):
            held = self.there / "given/data/secrets/agents/a.json"
            self.assertIn(self.IN_JSON, held.read_text())
            self.assertEqual((held.stat().st_mode & 0o777, held.parent.stat().st_mode & 0o777), (0o600, 0o700))
            for path, data in wrote.items():
                (self.there / "out" / path).parent.mkdir(parents=True, exist_ok=True)
                (self.there / "out" / path).write_bytes(data)
            for text in printed:
                line(text)
            if isinstance(ends, BaseException):
                raise ends
            return ends
        with mock.patch.object(self.m, "run", run):
            return self.m.run_test("product", [], {}, str(self.into), self.given)

    def back(self):
        return {str(p.relative_to(self.into)): p.read_bytes() for p in self.into.rglob("*") if p.is_file()}

    def assertKept(self):
        """Nothing here has the value, no command had it, and it is no longer where it was put."""
        for form in (self.SECRET, self.IN_JSON):
            for name, data in self.back().items():
                self.assertNotIn(form.encode(), data, name)
            self.assertNotIn(form, "\n".join(self.said + self.commands))
        self.assertFalse((self.there / "given").exists())

    # What a careless test would leave behind.
    SPILT = {"report/janus-real-a.log": f"key={SECRET}\n".encode(), "report/report.json": json.dumps({"error": SECRET}).encode(),
             "real-a/home/data/secrets/agents/a.json": SECRET.encode(), "real-a/home/data/janus.db": b"\0\1" + SECRET.encode() + b"\2", "report/clean.log": b"[secret] is a word"}

    def test_a_careless_test_brings_none_of_it_back(self):
        self.assertEqual(self.run_test(self.SPILT, [f"error: {self.SECRET}", "fine"]), 0)
        self.assertKept()
        back = self.back()
        # The copy its test made stays in the machine; the rest comes back as long as it was.
        self.assertEqual(set(back), set(self.SPILT) - {"real-a/home/data/secrets/agents/a.json"})
        self.assertEqual(len(back["real-a/home/data/janus.db"]), len(self.SPILT["real-a/home/data/janus.db"]))
        self.assertEqual(self.said[1], "fine")
        self.assertEqual(self.given.leaked, ["输出", "real-a/home/data/janus.db", "report/janus-real-a.log", "report/report.json"])

    def test_nor_does_one_that_is_cut_off(self):
        for ends in (Failure("和虚拟机的连接断了"), KeyboardInterrupt()):
            with self.subTest(ends=ends), self.assertRaises(type(ends)):
                self.run_test(self.SPILT, ends=ends)
            self.assertKept()
            self.assertIn("report/janus-real-a.log", self.back())

    def test_a_test_that_keeps_it_to_itself_is_not_blamed(self):
        self.run_test({"report/report.json": b"{}", "report/clean.log": b"[secret]"}, ["fine"])
        self.assertEqual(self.given.leaked, [])

    def test_a_value_across_two_reads_is_found(self):
        secret = self.SECRET.encode()
        for at in range(len(secret) + 1):
            reads = [b"x" * 50 + secret[:at], secret[at:] + b"y" * 50, b""]
            out = io.BytesIO()
            self.given.copy(mock.Mock(**{"read.side_effect": reads}), out)
            self.assertEqual((out.getvalue()[:50], out.getvalue()[-50:], len(out.getvalue())), (b"x" * 50, b"y" * 50, 100 + len(secret)))
            self.assertNotIn(secret, out.getvalue())


class Embedded(unittest.TestCase):
    """A credential inside a longer value is found on its own, and nothing else of that value is."""
    KEY = "sk-test-0123456789abcdef"

    def said(self, value, text):
        """`text` as it is printed, and whether `value`'s credential counts as found in it."""
        given = vm.Given({}, [value])
        line, out = given.line(text), io.BytesIO()
        given.copy(io.BytesIO(text.encode()), out)
        self.assertEqual(out.getvalue().decode(), line)
        self.assertEqual(given.found(line.encode()), bool(given.leaked))
        return line, bool(given.leaked)

    def test_the_credential_alone_is_found(self):
        for value, secret in (
            (f"Authorization: Bearer {self.KEY}", self.KEY),
            (f"authorization:bearer {self.KEY}", self.KEY),
            (f"Bearer {self.KEY}", self.KEY),
            ("Authorization: Basic dXNlcjpwYXNz", "dXNlcjpwYXNz"),
            ("X-Api-Key: only-letters-here", "only-letters-here"),
            (f"X-Gateway: {self.KEY}", self.KEY),
            (f"X-Team: research\r\nAuthorization: Bearer {self.KEY}\r\nX-Other: yes", self.KEY),
            ("X-Team: research\nX-Api-Key: only-letters-here", "only-letters-here"),
            ("Cookie: theme=dark-colors; session=letters-of-it", "letters-of-it"),
            ("https://someone:pass-word-here@proxy.example.com:8080/v1", "pass-word-here"),
            ("https://someone:p%40ss-word-here@proxy.example.com", "p%40ss-word-here"),
            ("https://someone:p%40ss-word-here@proxy.example.com", "p@ss-word-here"),
            (f"https://{self.KEY}@proxy.example.com", self.KEY),
            ("https://gateway.example.com/v1?region=europe-west&key=only-letters-here", "only-letters-here"),
            ("https://gateway.example.com/v1?api_key=only%2Fletters-here#top", "only/letters-here"),
            ("https://gateway.example.com/hooks/T0123/abcdefgh0123456789", "abcdefgh0123456789"),
            ("api-key=only-letters-here,region=europe-west", "only-letters-here"),
            (f"Authorization=Bearer%20{self.KEY}", self.KEY),
            (json.dumps({"headers": {"Authorization": f"Bearer {self.KEY}"}}), self.KEY),
            (json.dumps({"apiKey": "only-letters-here"}), "only-letters-here"),
        ):
            for text in (f"error: <{secret}> refused", json.dumps({"error": secret})):
                with self.subTest(value=value, text=text):
                    line, leaked = self.said(value, text)
                    self.assertTrue(leaked)
                    self.assertNotIn(secret, line)

    def test_the_rest_of_the_value_is_not(self):
        for value, texts in (
            (f"Authorization: Bearer {self.KEY}", ("Authorization: Bearer", "Authorization", "the bearer of it")),
            (f"anthropic-beta: interleaved-thinking-2025-05-14\nX-Api-Key: {self.KEY}\nX-Team: research-and-development\nHost: a0123456789bcdefgh.example.com",
             ("anthropic-beta", "interleaved-thinking-2025-05-14", "X-Api-Key", "research-and-development", "a0123456789bcdefgh.example.com", "example.com")),
            ("https://someone-else:pass-word-here@a0123456789bcdefgh.example.com:8080/v1/messages?region=europe-west&key=only-letters-here",
             ("https://a0123456789bcdefgh.example.com:8080/v1/messages", "someone-else", "europe-west", "messages")),
            ("X-Team: research\nX-Upstream: a0123456789bcdefgh.example.com:8080", ("a0123456789bcdefgh.example.com:8080", "a0123456789bcdefgh.example.com")),
            ("X-Api-Key: short", ("short",)),
            ("Cookie: theme=dark-colors; session=letters-of-it", ("dark-colors",)),
        ):
            for text in texts:
                with self.subTest(value=value, text=text):
                    self.assertEqual(self.said(value, text), (text, False))

    def test_a_long_value_across_two_reads_is_overwritten_whole(self):
        """Its part, complete in the first read, does not keep the rest of it from being found."""
        value = b"https://someone:pass-word-here@proxy.example.com/v1/only/in/the/whole"
        for at in range(len(value) + 1):
            given, out = vm.Given({}, [value.decode()]), io.BytesIO()
            given.copy(mock.Mock(**{"read.side_effect": [b"x" * 200 + value[:at], value[at:] + b"y" * 200, b""]}), out)
            self.assertEqual(out.getvalue(), b"x" * 200 + given.over(value) + b"y" * 200)


class RunThere(unittest.TestCase):
    """What the product scenarios' run in the machine ends with (product.run_there)."""

    def results(self, ends, leaked):
        given = vm.Given({}, [])
        machine, chosen = mock.Mock(), [types.SimpleNamespace(name="real-a", runtimes=set())]

        def run_test(step, argv, env, into, given):
            given.leaked += leaked
            if ends:
                raise ends
        machine.run_test.side_effect = run_test
        ran = product.Checks("real-a")
        with mock.patch.object(product, "read_report", return_value=[ran]), mock.patch.multiple(product, server_files=lambda _: {}, app_files=lambda _: {}):
            args = types.SimpleNamespace(packaged=False, keep=False, real=True)
            return {r.name: r.error for r in product.run_there(machine, chosen, args, 1, ("janus", "Janus", "node"), "/nowhere", given)}

    def test_a_leak_is_a_failure_however_the_run_ends(self):
        for ends in (None, Failure("和虚拟机的连接断了")):
            with self.subTest(ends=ends):
                got = self.results(ends, ["输出", "report/a.log"])
                self.assertIn("输出、report/a.log", got.get("凭据不外露") or "")
                self.assertEqual("启动" in got, bool(ends))

    def test_without_one_there_is_none(self):
        self.assertEqual(set(self.results(None, [])), {"real-a"})
        self.assertEqual(set(self.results(Failure("和虚拟机的连接断了"), [])), {"启动"})


class Interrupted(unittest.TestCase):
    def test_the_connection_ends_with_the_run(self):
        pids = []

        def line(text):
            pids.append(int(text))
            raise KeyboardInterrupt
        with mock.patch.object(vm.Machine, "_ssh", return_value=["sh", "-c", "cat > /dev/null; echo $$; exec sleep 600"]), self.assertRaises(KeyboardInterrupt):
            vm.Machine("192.0.2.1").run("perf", ["true"], line=line)
        with self.assertRaises(ProcessLookupError):
            os.kill(pids[0], 0)


def models_used(fn, given=None, seen=None):
    """The real models `fn` takes, by their files, read off its source: itself and in every function of the
    scenarios that it calls or names. `given`: the arguments it is called with that are written out."""
    from scenarios import real
    fn, given, seen = inspect.unwrap(fn), given or {}, set() if seen is None else seen
    if (fn, repr(given)) in seen:
        return set()
    seen.add((fn, repr(given)))

    def named(node):
        """What `node` names in the module of `fn`: `name` or `module.name`."""
        if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name):
            return getattr(fn.__globals__.get(node.value.id), node.attr, None)
        return fn.__globals__.get(node.id) if isinstance(node, ast.Name) else None

    def written(node):
        """The value of `node`, made of what is written out there or in the call of `fn`."""
        if isinstance(node, (ast.Tuple, ast.List)):
            return tuple(written(x) for x in node.elts)
        if isinstance(node, ast.Name) and node.id in given:
            return given[node.id]
        return ast.literal_eval(node)

    def arguments(call, called):
        """The arguments of `call` that are written out, by the names `called` has for them."""
        names = list(inspect.signature(called).parameters)
        out = {}
        for name, node in [*zip(names, call.args), *((k.arg, k.value) for k in call.keywords)]:
            with contextlib.suppress(ValueError):
                out[name] = written(node)
        return out

    used, tree = set(), ast.parse(textwrap.dedent(inspect.getsource(fn)))
    calls = {id(n.func): n for n in ast.walk(tree) if isinstance(n, ast.Call)}
    for node in ast.walk(tree):
        called = named(node)
        if not inspect.isfunction(called):
            continue
        args = arguments(calls[id(node)], called) if id(node) in calls else {}
        if called is credentials.steward_model:
            used.add("steward")
        elif called in (real.add_agents, credentials.agent):
            which = args.get("kinds" if called is real.add_agents else "kind")
            if which is None:
                raise AssertionError(f"{fn.__name__} takes a model that its source does not say: write it out in the call")
            used |= {which} if isinstance(which, str) else set(which)
        elif called.__module__.startswith("scenarios"):
            used |= models_used(called, args, seen)
    return used


class Models(unittest.TestCase):
    """What the real scenarios run on, and what of it goes along (credentials.py)."""
    CLAUDE = {"auth": "apikey", "env": {"ANTHROPIC_BASE_URL": "https://claude.example.com/api", "ANTHROPIC_AUTH_TOKEN": "claude-token", "ANTHROPIC_MODEL": "some-model"}}
    STEWARD = {"api": "anthropic", "baseUrl": "https://steward.example.com/api/", "model": "some-model", "key": "steward-key"}

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-e2e-test-")
        self.addCleanup(tmp.cleanup)
        self.home = pathlib.Path(tmp.name)
        for patch in (mock.patch.object(credentials, "HOME", tmp.name), mock.patch.dict(os.environ)):
            patch.start()
            self.addCleanup(patch.stop)
        os.environ.pop(vm.GUEST, None)
        self.write("claude", self.CLAUDE)
        self.write("steward", self.STEWARD)

    def write(self, name, value):
        (self.home / f"{name}.json").write_text(value if isinstance(value, str) else json.dumps(value))

    def pack(self, *takes):
        return credentials.pack([types.SimpleNamespace(name=f"real-{i}", takes=t) for i, t in enumerate(takes)])

    def test_only_what_the_chosen_ones_need(self):
        given, refused = self.pack((), ("claude",), ("claude",))
        self.assertEqual((set(given.files), refused), ({"claude.json"}, {}))
        self.assertEqual(json.loads(given.files["claude.json"]), self.CLAUDE)
        self.assertEqual(given.left, [f"real-{i}/home/data/{part}" for i in (1, 2) for part in ("agents", "secrets")])
        self.assertEqual(set(self.pack(("claude", "steward"))[0].files), {"claude.json", "steward.json"})

    def test_nothing_for_one_that_needs_none(self):
        self.assertEqual(self.pack(()), (None, {}))

    def test_a_key_that_comes_back_is_a_leak_and_an_address_is_only_hidden(self):
        given, _ = self.pack(("claude", "steward"))
        for text in ("POST https://steward.example.com/api/v1", "no host claude.example.com", json.dumps({"url": "https://claude.example.com/api"})):
            self.assertNotIn("example.com", given.line(text))
        self.assertEqual((given.line("some-model"), given.leaked), ("some-model", []))
        for key in ("claude-token", "steward-key"):
            given.leaked = []
            self.assertNotIn(key, given.line(f"refused: {key}"))
            self.assertEqual(given.leaked, ["输出"])

    def test_what_is_missing_is_named_and_what_is_there_is_not(self):
        for name, value, said in (
            ("pi", None, "没有 .*pi.json.*baseUrl"),
            ("steward", dict(self.STEWARD, model=" ", api=1), "缺 api、model。"),
            ("claude", {"auth": "apikey", "env": {"ANTHROPIC_AUTH_TOKEN": "claude-token"}}, "缺 env.ANTHROPIC_BASE_URL。"),
            ("claude", dict(self.CLAUDE, auth="account"), "auth 不是 apikey"),
            ("steward", '{"key": "steward-key"', "读不出 .*JSONDecodeError"),
            ("steward", ["steward-key"], "缺 api、baseUrl、model、key。"),
        ):
            with self.subTest(name=name, value=value):
                if value is not None:
                    self.write(name, value)
                given, refused = self.pack((name,))
                self.assertIsNone(given)
                self.assertRegex(refused["real-0"], said)
                self.assertNotRegex(refused["real-0"], "claude-token|steward-key|example.com")

    def test_the_key_of_codex_is_not_in_the_settings_it_is_imported_from(self):
        self.write("codex", {"baseUrl": "https://codex.example.com/v1", "model": 'some-"model"', "effort": "low", "key": "codex-key"})
        agent = credentials.agent("codex", str(self.home))
        said = (self.home / "config.toml").read_text()
        self.assertIn('base_url = "https://codex.example.com/v1"', said)
        self.assertIn(r'model = "some-\"model\""', said)
        self.assertNotIn("codex-key", said)
        self.assertEqual((agent["auth"], agent["envText"]), ("import", 'OPENAI_API_KEY="codex-key"'))

    def test_in_the_machine_they_are_read_where_they_were_put(self):
        os.environ[vm.GUEST] = "1"
        with mock.patch.object(vm, "HOME", str(self.home / "guest")):
            with self.assertRaises(Failure):
                credentials.load("steward")
            there = pathlib.Path(vm.guest_dir("product", vm.GIVEN))
            there.mkdir(parents=True)
            (there / "steward.json").write_text(json.dumps(dict(self.STEWARD, model="there")))
            self.assertEqual(credentials.steward_model()["model"], "there")

    def test_every_scenario_says_what_it_takes(self):
        """One in the machine that uses a model without saying so would find none."""
        from scenarios import SCENARIOS
        for s in SCENARIOS:
            with self.subTest(s.name):
                self.assertEqual(set(s.takes), models_used(s.fn))


class Options(unittest.TestCase):
    def test_a_folder_with_a_space_stays_one_name(self):
        with mock.patch.object(vm_setup, "DATA", "/Volumes/My Disk"):
            said = subprocess.run(["ssh", "-G", *vm_setup.ssh_options(), "host"], capture_output=True, text=True, check=True).stdout
        self.assertIn(f"userknownhostsfile /Volumes/My Disk/ssh/{vm_setup.base_name()}.known_hosts /Volumes/My Disk/ssh/copies.known_hosts\n", said.replace('"', ""))


class Ready(unittest.TestCase):
    def test_what_is_missing_is_named(self):
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as home, mock.patch.object(vm_setup, "DATA", home), mock.patch.object(vm_setup, "TART_HOME", home + "/tart"):
            with self.assertRaisesRegex(Failure, r"还缺：Tart .*、虚拟机的基础镜像。运行 just e2e-vm setup"):
                vm.start()

    def test_a_size_that_is_not_a_number(self):
        with mock.patch.dict(os.environ, {vm.CPUS: "many"}), self.assertRaisesRegex(Failure, vm.CPUS):
            vm.size()


class Verdict(unittest.TestCase):
    PASSED = "◇ Test run started.\n✔ Test scrolls() passed after 1.2 seconds.\n✔ Test run with 2 tests in 1 suite passed after 8.1 seconds."

    def test_all_ran(self):
        self.assertIsNone(verdict(0, self.PASSED))

    def test_a_skipped_test_is_a_failure(self):
        self.assertIn("scrolls()", verdict(0, '➜ Test scrolls() skipped: "The screen is locked"\n' + self.PASSED))

    def test_no_test_ran(self):
        self.assertIsNotNone(verdict(0, "✔ Test run with 0 tests in 0 suites passed after 0.001 seconds."))
        self.assertIsNotNone(verdict(0, ""))

    def test_a_test_failed(self):
        said = "✘ Test scrolls() failed after 1.2 seconds with 1 issue.\n✘ Test run with 2 tests in 1 suite failed after 8.1 seconds with 1 issue."
        self.assertEqual(verdict(1, said), "有测试没通过（1）：scrolls()")
        # It crashed: nothing says which one.
        self.assertEqual(verdict(133, "◇ Test run started."), "有测试没通过（133）")


class Bundles(unittest.TestCase):
    """`just test-mac` with a stand-in for the machine: what each bundle ends with, by name."""
    PASSED, FAILED, NONE = (0, Verdict.PASSED), (1, "✘ Test reads() failed after 0.1 seconds with 1 issue."), (69, "")

    def main(self, ends, *args):
        """Run it; the bundles that ran, and what it failed with (None when it passed)."""
        ran, machine = [], mock.MagicMock()
        machine.__enter__.return_value = machine

        def run(step, command, line):
            name = command[-3].rpartition("/")[2]
            ran.append(name)
            if isinstance(ends[name], Exception):
                raise ends[name]
            code, said = ends[name]
            for text in said.splitlines():
                line(text)
            return code

        machine.run.side_effect = run
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as tmp:
            for name in ends:
                os.makedirs(os.path.join(tmp, "Tests", name))
            with mock.patch.multiple(window_tests, TESTS=os.path.join(tmp, "Tests"), build_app=lambda **_: os.path.join(tmp, "Janus"),
                                     machine_lock=mock.DEFAULT, lower_priority=mock.DEFAULT, say=mock.DEFAULT), \
                    mock.patch.object(vm, "machine", lambda: machine), mock.patch.object(sys, "argv", ["window_tests.py", *args]):
                try:
                    window_tests.main()
                except Failure as e:
                    return ran, str(e)
        return ran, None

    def test_both_pass(self):
        self.assertEqual(self.main({"A": self.PASSED, "B": self.PASSED}), (["A", "B"], None))

    def test_one_that_fails_does_not_keep_the_next_from_running(self):
        self.assertEqual(self.main({"A": self.FAILED, "B": self.PASSED}), (["A", "B"], "A：有测试没通过（1）：reads()"))

    def test_every_one_that_failed_is_named(self):
        ran, wrong = self.main({"A": self.FAILED, "B": (0, "")})
        self.assertEqual(ran, ["A", "B"])
        self.assertIn("A：有测试没通过", wrong)
        self.assertIn("B：一个测试也没有跑到", wrong)

    def test_a_broken_connection_ends_it_at_once(self):
        self.assertEqual(self.main({"A": Failure("连接断了"), "B": self.PASSED}), (["A"], "连接断了"))

    def test_a_filter_can_match_only_one_bundle(self):
        self.assertEqual(self.main({"A": self.NONE, "B": self.PASSED}, "--filter", "x"), (["A", "B"], None))
        self.assertEqual(self.main({"A": self.FAILED, "B": self.NONE}, "--filter", "x"), (["A", "B"], "A：有测试没通过（1）：reads()"))

    def test_a_filter_that_matches_nothing_fails(self):
        self.assertEqual(self.main({"A": self.NONE, "B": self.NONE}, "--filter", "x"), (["A", "B"], "一个测试也没有跑到"))

    def test_an_empty_bundle_without_a_filter_fails(self):
        self.assertIn("A：", self.main({"A": self.NONE, "B": self.PASSED})[1] or "")


if __name__ == "__main__":
    unittest.main()
