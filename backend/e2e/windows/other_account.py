#!/usr/bin/env python3
"""What another ordinary account of the machine can read of Janus home: nothing, not the local token nor any
other file, also where the folder home is in lets everybody read, and also what an older home had open.

It makes an account, signs in as it and opens the files as it, and takes it away again: only on a machine that
is thrown away, as an administrator.

Usage: python other_account.py <folder with janus.exe>
"""
# @project-doc docs/operations/20261228-windows_vm.md#tests

import contextlib
import ctypes
import os
import secrets
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

from start import ask, free_address

NAME = "janus-check"


@contextlib.contextmanager
def account():
    """An ordinary account, for as long as it is needed; what signs in as it."""
    password = f"Aa1!{secrets.token_hex(5)}"
    subprocess.run(["net", "user", NAME, password, "/add"], check=True, stdout=subprocess.DEVNULL)
    try:
        yield lambda: signed_in(password)
    finally:
        subprocess.run(["net", "user", NAME, "/delete"], check=True, stdout=subprocess.DEVNULL)


@contextlib.contextmanager
def signed_in(password):
    """This thread does what it does as that account."""
    advapi, kernel = ctypes.WinDLL("advapi32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
    token = wintypes.HANDLE()
    interactive, default = 2, 0
    if not advapi.LogonUserW(NAME, ".", password, interactive, default, ctypes.byref(token)):
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        if not advapi.ImpersonateLoggedOnUser(token):
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            yield
        finally:
            if not advapi.RevertToSelf():
                os._exit(1)
    finally:
        kernel.CloseHandle(token)


def readable(path):
    """Whether this thread can read a file or list a folder; any error but a refusal is not an answer."""
    try:
        if os.path.isdir(path):
            os.listdir(path)
        else:
            with open(path, "rb") as f:
                f.read(1)
        return True
    except PermissionError:
        return False


def main(folder):
    janus = os.path.join(os.path.abspath(folder), "janus.exe")
    # At the top of the disk, where every account may read what is made.
    with tempfile.TemporaryDirectory(dir=os.environ["SYSTEMDRIVE"] + "\\", ignore_cleanup_errors=True) as tmp, \
            account() as signed_in_as:
        # Python keeps its own temporary folders to itself.
        subprocess.run(["icacls", tmp, "/inheritance:e", "/grant", "*S-1-5-32-545:(OI)(CI)(RX)"], check=True,
                       stdout=subprocess.DEVNULL)
        home, host, plain = os.path.join(tmp, "janus home"), os.path.join(tmp, "host"), os.path.join(tmp, "plain")
        old = os.path.join(home, "data", "secrets", "agents", "copied.json")
        os.makedirs(os.path.dirname(old))
        os.mkdir(host)
        for at in (old, plain):
            with open(at, "w", encoding="utf-8") as f:
                f.write("{}")
        with signed_in_as():
            assert readable(plain) and readable(old), "the account can read what is open: else this checks nothing"
        addr = free_address()
        env = {**os.environ, "JANUS_HOME": home, "JANUS_ADDR": addr, "JANUS_HOST_HOME": host,
               "JANUS_OTHER_DEVICES_HOST": "::1"}
        service = subprocess.Popen([janus], env=env)
        try:
            token = os.path.join(home, "data", "secrets", "local-token")
            ask(service, addr, token, time.monotonic())
            everything = [home] + [os.path.join(at, n) for at, dirs, files in os.walk(home) for n in dirs + files]
            assert token in everything and old in everything, everything
            with signed_in_as():
                assert readable(plain)
                read = [at for at in everything if readable(at)]
            assert not read, "another account reads:\n" + "\n".join(read)
            assert readable(token), "and this one still does"
            print(f"another account reads none of the {len(everything)} files and folders of Janus home")
        finally:
            service.kill()
            service.wait()


if __name__ == "__main__":
    main(sys.argv[1])
