"""What `app.py` needs of the Mac: how the app is built, where its settings are, and how it is ended.
`host_windows.py` is the same for Windows; whatever drives the app and looks at it is in `app.py`, once."""

import os
import subprocess

from lib import ROOT, run


def build(tests, skip_build, **kw):
    """The app built from this checkout (debug), and its test bundles with `tests`: its binary."""
    mac = os.path.join(ROOT, "frontend", "macos")
    flags = []
    if tests and not skip_build:
        # What the tests need on a machine without Xcode, including the CI runner.
        flags = ["--build-tests"] + subprocess.run([os.path.join(mac, "scripts", "swift-test-flags.sh")], capture_output=True, text=True,
                                                   check=True).stdout.split()
    if not skip_build:
        run(["swift", "build", "-q"] + flags, cwd=mac, **kw)
    bins = subprocess.run(["swift", "build", "--show-bin-path"], cwd=mac, capture_output=True, text=True, check=True).stdout.strip()
    return os.path.join(bins, "Janus")


def files(binary):
    built = os.path.dirname(binary)
    return {f"app/{name}": os.path.join(built, name) for name in ["Janus", "janus-apple"] + [n for n in os.listdir(built) if n.endswith(".bundle")]}


def write_settings(home, suite, settings):
    """The local settings an app of `suite` starts with."""
    for key, value in settings.items():
        subprocess.run(["defaults", "write", suite, key, value], check=True)


def drop_settings(home, suite):
    subprocess.run(["defaults", "delete", suite], capture_output=True)


def end(proc):
    """Ask the app to end."""
    proc.terminate()
