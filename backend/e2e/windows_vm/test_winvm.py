"""winvm.py 里不用启动虚拟机就能测的部分：不启动、不改动真的那台。

    python3 -I backend/e2e/windows_vm/test_winvm.py
"""

import argparse
import os
import subprocess
import sys
import tempfile
import unittest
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
                            "GIVEN": self.home / "work/given.json"}.items():
            patch = mock.patch.object(winvm, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        winvm.RUN.mkdir()
        winvm.WORK.mkdir()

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

    def test_it_has_a_folder_of_its_own_in_the_one_chosen(self):
        asked = "import sys; sys.path.insert(0, sys.argv[1]); import winvm; print(winvm.HOME)"
        for chosen, home in ((str(self.home), self.home / "windows-vm"), ("", Path.home() / ".local/share/janus/windows-vm")):
            with self.subTest(chosen):
                done = subprocess.run([sys.executable, "-I", "-c", asked, str(winvm.HERE)], env=dict(os.environ, JANUS_E2E_VM_HOME=chosen),
                                      capture_output=True, text=True, check=True)
                self.assertEqual(done.stdout.strip(), str(home))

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
