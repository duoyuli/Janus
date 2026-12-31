"""winvm.py 里不用启动虚拟机就能测的部分：不启动、不改动真的那台。

    python3 -I backend/e2e/windows_vm/test_winvm.py
"""

import argparse
import contextlib
import fcntl
import io
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
import warnings
from pathlib import Path
from unittest import mock
from xml.etree import ElementTree

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import winvm  # noqa: E402


class WinVm(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        for name, value in {"HOME": self.home, "CLEAN": self.home / "clean", "RUN": self.home / "run", "WORK": self.home / "work",
                            "GIVEN": self.home / "work/given.json", "COPIES": self.home / "copies", "COPY": None, "SAVED": None}.items():
            patch = mock.patch.object(winvm, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        winvm.RUN.mkdir()
        winvm.WORK.mkdir()

    def a_copy(self, name="other"):
        """干净快照上一份真的副本，磁盘是空的。"""
        if not winvm.CLEAN.exists():
            (winvm.CLEAN / "tpm").mkdir(parents=True)
            (winvm.CLEAN / "vars.fd").write_text("clean")
            self.image("create", "-f", "qcow2", winvm.CLEAN / "disk.qcow2", "4M")
        winvm.choose(name)
        with contextlib.redirect_stdout(io.StringIO()):
            winvm.new(None)

    def image(self, *arguments):
        return subprocess.run(["qemu-img", *map(str, arguments)], check=True, capture_output=True, text=True).stdout

    def running(self, copy):
        return mock.patch.object(winvm, "running", return_value={"copy": copy, "for": "someone"})

    def test_a_copys_name_stays_inside_the_folder(self):
        for name in ("../clean", "a/b", "", "A", "-x", "."):
            with self.subTest(name), self.assertRaises(SystemExit):
                winvm.choose(name)

    def test_a_machine_that_cannot_be_used_is_not_left_running(self):
        winvm.CLEAN.mkdir()
        args = argparse.Namespace(memory=8, cpus=4, holder="")
        for broken, error in (("wait_ssh", SystemExit), ("close_welcome", KeyboardInterrupt)):
            with self.subTest(broken), mock.patch.multiple(winvm, launch=mock.DEFAULT, wait_ssh=mock.DEFAULT, close_welcome=mock.DEFAULT, halt=mock.DEFAULT) as did:
                did[broken].side_effect = error
                with self.assertRaises(error):
                    winvm.start(args)
                did["halt"].assert_called_once_with(force=True)
        with mock.patch.object(winvm, "halt") as halt, self.running("other"), contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            winvm.start(args)
        halt.assert_not_called()

    def test_what_someone_else_runs_is_not_stopped_or_used(self):
        winvm.choose("mine")
        with self.running("other"), mock.patch.object(winvm, "take_lock"), mock.patch.object(winvm, "halt") as halted, \
                mock.patch.object(winvm, "ssh") as reached:
            for command in (["stop"], ["stop", "--force"], ["ssh", "dir"], ["give", __file__], ["put", __file__], ["shot", "x"]):
                for chosen in ([], ["--copy", "mine"]):
                    with self.subTest(command=command, chosen=chosen), mock.patch.object(sys, "argv", ["winvm.py", *chosen, *command]), \
                            mock.patch.object(winvm, "COPY", None), self.assertRaisesRegex(SystemExit, "正在运行的是副本 other"):
                        winvm.main()
        halted.assert_not_called()
        reached.assert_not_called()

    def held(self):
        """别人占着的锁：关掉它就放开了。"""
        lock = open(self.home / "lock", "w")
        self.addCleanup(lock.close)
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return lock

    def stop(self):
        with mock.patch.object(sys, "argv", ["winvm.py", "stop", "--force"]), mock.patch.object(winvm, "running", return_value=None), \
                mock.patch.object(winvm, "halt") as halted, contextlib.redirect_stdout(io.StringIO()), \
                warnings.catch_warnings(action="ignore", category=ResourceWarning):  # 锁开着到进程结束。
            try:
                winvm.main()
            finally:
                self.halted = halted.called

    def test_a_stop_outlasts_someone_in_the_queue_taking_a_look(self):
        threading.Timer(0.3, self.held().close).start()
        self.stop()
        self.assertTrue(self.halted)

    def test_a_stop_gives_up_when_someone_is_really_at_it(self):
        self.held()
        with mock.patch.object(winvm, "LOCK_SECONDS", 0.3), self.assertRaisesRegex(SystemExit, "正在启动、停止或改动"):
            self.stop()
        self.assertFalse(self.halted)

    @unittest.skipUnless(shutil.which("qemu-img"), "要有 qemu-img")
    def test_a_copy_goes_back_to_what_was_saved_and_leaves_the_rest_alone(self):
        def write(folder, text):
            subprocess.run(["qemu-io", "-c", f"write -P {ord(text)} 0 64k", str(folder / "disk.qcow2")], check=True, capture_output=True)

        def holds(folder, text):
            return "Pattern verification failed" not in subprocess.run(["qemu-io", "-r", "-c", f"read -P {ord(text)} 0 64k", str(folder / "disk.qcow2")],
                                                                       check=False, capture_output=True, text=True).stdout
        with contextlib.redirect_stdout(io.StringIO()):
            self.a_copy()
            clean = (winvm.CLEAN / "disk.qcow2").read_bytes()
            for text in "ab":
                write(winvm.WORK, text)
                winvm.save(None)
                write(winvm.WORK, "x")
                self.assertTrue(holds(winvm.WORK, "x"))
                winvm.reset(None)
                self.assertTrue(holds(winvm.WORK, text), text)
            with self.running("someone-else"), mock.patch.object(winvm, "halt") as halted:
                winvm.reset(None)
            halted.assert_not_called()
            self.assertEqual((winvm.CLEAN / "disk.qcow2").read_bytes(), clean)
            with self.assertRaisesRegex(SystemExit, "已经有了"):
                winvm.new(None)
            with mock.patch.object(winvm, "COPY", None), self.assertRaisesRegex(SystemExit, "还有别人的副本：other"):
                winvm.remove(argparse.Namespace(keep_downloads=False))
            winvm.remove(None)
        self.assertEqual((winvm.copies(), winvm.CLEAN.exists()), ([], True))

    @unittest.skipUnless(shutil.which("qemu-img"), "要有 qemu-img")
    def test_a_copy_that_was_given_credentials_is_not_saved(self):
        self.a_copy()
        winvm.GIVEN.write_text('["given/key"]')
        with self.assertRaisesRegex(SystemExit, "given/key"):
            winvm.save(None)
        self.assertFalse(winvm.SAVED.exists())

    def test_a_reused_pid_is_not_ours(self):
        (winvm.RUN / "qemu.pid").write_text(str(os.getpid()))
        self.assertIsNone(winvm.alive("qemu"))

    def test_does_not_start_when_memory_is_short(self):
        with mock.patch.object(winvm, "available_gb", return_value=winvm.MEMORY_GB + winvm.SPARE_GB - 0.1), \
                mock.patch.object(winvm, "leftovers", return_value=[]), \
                mock.patch.object(subprocess, "Popen") as started, self.assertRaisesRegex(SystemExit, "可用内存"):
            winvm.launch(winvm.WORK)
        started.assert_not_called()

    def test_files_are_given_only_inside_the_users_folder(self):
        source = self.home / "file"
        source.write_text("x")
        for folder in ("../vmadmin", "a/../../b", "C:/Windows", "a\\..\\..\\b"):
            with self.subTest(folder), mock.patch.object(winvm, "powershell") as ran, self.assertRaises(SystemExit):
                winvm.give(argparse.Namespace(path=source, to=folder))
            ran.assert_not_called()
        self.assertEqual(winvm.given_paths(), [])

    def test_a_file_that_stays_is_reported_and_kept_on_the_list(self):
        winvm.GIVEN.write_text('["given/key"]')
        with mock.patch.object(winvm, "powershell", return_value="True"), self.assertRaisesRegex(SystemExit, "没删掉"):
            winvm.take_back(None)
        self.assertEqual(winvm.given_paths(), ["given/key"])

    def test_the_changes_name_the_snapshot_wherever_the_folder_is(self):
        (winvm.CLEAN / "tpm").mkdir(parents=True)
        (winvm.CLEAN / "vars.fd").touch()
        with mock.patch.object(subprocess, "run") as ran:
            winvm.renew()
        command = ran.call_args.args[0]
        self.assertEqual(command[command.index("-b") + 1], "../clean/disk.qcow2")

    def test_the_network_ports_listen_on_this_mac_only(self):
        source = Path(winvm.__file__).read_text()
        self.assertIn("hostfwd=tcp:127.0.0.1:", source)
        self.assertIn('f"127.0.0.1:{VNC_PORT - 5900},password=on"', source)

    def test_the_answer_file_has_no_product_key(self):
        tree = ElementTree.parse(winvm.HERE / "autounattend.xml")
        keys = [node for node in tree.iter() if node.tag.endswith("}ProductKey")]
        self.assertEqual([[child.text for child in key if child.tag.endswith("}Key")] for key in keys], [[None]])


if __name__ == "__main__":
    unittest.main()
