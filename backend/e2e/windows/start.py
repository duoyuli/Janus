#!/usr/bin/env python3
"""Start the service built for Windows on a fresh home and ask it what it is: it answers `/api/meta`, says it
runs on Windows and has none of what is macOS's own, it listens to this computer alone, and a second one on the same home is refused.

Usage: python start.py <folder with janus.exe>
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request

WAIT = 60


def free_address():
    with socket.socket() as free:
        free.bind(("127.0.0.1", 0))
        return f"127.0.0.1:{free.getsockname()[1]}"


def main(folder):
    janus = os.path.join(os.path.abspath(folder), "janus.exe")
    addr = free_address()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        # A name with a space and Chinese in it, as a person's folder may have.
        home, host = os.path.join(tmp, "janus home 中文"), os.path.join(tmp, "host")
        os.mkdir(host)
        env = {**os.environ, "JANUS_HOME": home, "JANUS_ADDR": addr, "JANUS_HOST_HOME": host}
        service = subprocess.Popen([janus], env=env)
        try:
            began = time.monotonic()
            meta = ask(service, addr, os.path.join(home, "data", "secrets", "local-token"), began)
            print(f"answered in {time.monotonic() - began:.1f}s: {json.dumps(meta['system'])}")
            assert meta["system"]["os"] == "windows", meta["system"]
            assert not meta["system"]["features"]["appleApps"], meta["system"]
            assert not meta["system"]["features"]["keychain"], meta["system"]
            # Nothing the firewall would ask about, though the choice kept for other devices is on.
            time.sleep(2)
            at = listening(service.pid)
            assert at == {"127.0.0.1", "[::1]"}, at
            print("it listens to this computer alone")
            second = subprocess.run([janus], env={**env, "JANUS_ADDR": "127.0.0.1:0"}, capture_output=True, timeout=WAIT)
            said = second.stderr.decode("utf-8", "replace")
            assert second.returncode != 0 and "另一个 Janus" in said and str(service.pid) in said, said
            print("a second one on the same home is refused, and names the first")
        finally:
            service.kill()
            service.wait()


def listening(pid):
    """The addresses the process takes connections on, as Windows has them."""
    rows = [row.split() for row in subprocess.run(["netstat", "-ano", "-p", "TCP"], capture_output=True, text=True, errors="replace", check=True).stdout.splitlines()
            + subprocess.run(["netstat", "-ano", "-p", "TCPv6"], capture_output=True, text=True, errors="replace", check=True).stdout.splitlines()]
    # A socket that listens is the one with no other end, whatever the language names its state.
    return {row[1].rsplit(":", 1)[0] for row in rows if len(row) == 5 and row[4] == str(pid) and row[2].endswith(":0")}


def ask(service, addr, token_file, began):
    while True:
        assert service.poll() is None, f"the service ended with {service.returncode}"
        try:
            with open(token_file, encoding="utf-8") as f:
                token = f.read().strip()
            request = urllib.request.Request(f"http://{addr}/api/meta", headers={"Authorization": f"Bearer {token}"})
            with urllib.request.urlopen(request, timeout=5) as answer:
                return json.load(answer)
        except OSError:
            assert time.monotonic() - began < WAIT, f"no answer in {WAIT}s"
            time.sleep(0.2)


if __name__ == "__main__":
    main(sys.argv[1])
