#!/usr/bin/env python3
"""Tests of which windows `windows/shown.py` lets pass as the taskbar's own. They run anywhere.
Run: `python3 -I backend/e2e/test_shown.py`.
"""

import os
import sys
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "windows"))
import shown  # noqa: E402

# As the virtual machine said them.
TIP = {"class": "Xaml_WindowedPopupClass", "title": "主机弹出窗口", "program": r"C:\Windows\explorer.exe", "of": "Shell_TrayWnd"}
FOLDER = {"class": "CabinetWClass", "title": "文件资源管理器", "program": r"C:\Windows\explorer.exe", "of": ""}
CONSOLE = {"class": "PseudoConsoleWindow", "title": "", "program": r"C:\Program Files\WindowsApps\OpenConsole.exe", "of": "CASCADIA_HOSTING_WINDOW_CLASS"}


class TaskbarTest(unittest.TestCase):
    def own(self, window):
        with mock.patch.dict(os.environ, {"SystemRoot": r"C:\WINDOWS"}):
            return shown.of_taskbar(window)

    def test_the_name_of_what_the_pointer_rests_on_is_the_taskbars(self):
        self.assertTrue(self.own(TIP))

    def test_every_other_window_counts(self):
        for window in (FOLDER, CONSOLE, {**TIP, "of": ""}, {**TIP, "of": "Chrome_WidgetWin_1"}, {**TIP, "program": ""},
                       {**TIP, "program": r"C:\janus\janus.exe"}, {**TIP, "program": r"C:\janus\explorer.exe"}):
            self.assertFalse(self.own(window), window)


if __name__ == "__main__":
    unittest.main()
