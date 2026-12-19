"""The environment a terminal gives a command, for the commands the test scripts run
(docs/operations/20261031-testing.md#shell_env).

`python3` on a Mac without its own Python is /usr/bin/python3, which xcrun starts after adding
the Command Line Tools' build settings to the environment: `SDKROOT` when it is not set, and
`/usr/local/include` and `/usr/local/lib` at the end of `CPATH` and `LIBRARY_PATH`. Every
process a script starts inherits them. Cargo records `CPATH` and `SDKROOT` for the crates that
compile C (SQLite, QuickJS), so a `cargo` run from a script and one typed in a terminal see
different values, and each compiles those crates and Janus again after the other: about 0.9 GiB
written and half a minute after every edit. Only the standard library: the scripts run with
`python3 -I`.
"""

import os
import sys

# What xcrun adds: a path at the end of a list, or a value of its own.
ADDED = {"CPATH": "/usr/local/include", "LIBRARY_PATH": "/usr/local/lib"}


def started_by_xcrun():
    """Whether this Python is the developer tools' one, which /usr/bin/python3 starts through xcrun."""
    return sys.executable.startswith(("/Library/Developer/CommandLineTools/", "/Applications/Xcode")) or "/Contents/Developer/" in sys.executable


def undo_xcrun(env):
    """Take out of `env` (changed in place) what xcrun put in: the paths it added at the end of
    `CPATH` and `LIBRARY_PATH` (a variable left empty goes), and `SDKROOT` when it names an SDK
    of these developer tools, which xcrun sets when nothing is set (one set to the same SDK in the
    terminal goes too)."""
    if not started_by_xcrun():
        return env
    for name, added in ADDED.items():
        value = env.get(name)
        if value is None:
            continue
        if value == added:
            del env[name]
        elif value.endswith(":" + added):
            env[name] = value[: -len(added) - 1]
    if env.get("SDKROOT", "").startswith(sys.executable.split("/usr/bin/")[0] + "/"):
        del env["SDKROOT"]
    return env
