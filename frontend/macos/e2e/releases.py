"""A stand-in for Janus's GitHub releases and for the installed app that updates from them. The app under test looks for updates,
downloads, unpacks and verifies them for real, over HTTP on this Mac; the swap itself is only noted
(`DriverEffects`), so no Janus.app is ever replaced."""

import json
import os
import plistlib
import shutil
import subprocess
import sys
import tarfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", ".github", "scripts"))
import release_files  # noqa: E402
from release_notes import written  # noqa: E402
from release_page import body  # noqa: E402


def bundle(at, version, notes="", node="n1", size=0):
    """A small signed Janus.app of `version` in folder `at`, laid out as package.sh does, `notes` a section of
    CHANGELOG.md, `size` bytes of padding in it; its path."""
    app = os.path.join(at, "Janus.app")
    shutil.rmtree(app, ignore_errors=True)
    res = os.path.join(app, "Contents", "Resources")
    os.makedirs(os.path.join(app, "Contents", "MacOS"))
    os.makedirs(os.path.join(res, "node"))
    shutil.copy("/usr/bin/true", os.path.join(app, "Contents", "MacOS", "Janus"))
    with open(os.path.join(app, "Contents", "Info.plist"), "wb") as f:
        plistlib.dump({"CFBundleIdentifier": "local.janus.e2e", "CFBundleExecutable": "Janus", "CFBundlePackageType": "APPL",
                       "CFBundleShortVersionString": version}, f)
    with open(os.path.join(res, "update-parts.json"), "w") as f:
        json.dump({"version": version, "node": node}, f)
    if notes:
        with open(os.path.join(res, "release-notes.md"), "w") as f:
            f.write(written(notes) + "\n")
    # Padding that does not compress, so a part is as large as it says.
    with open(os.path.join(res, "padding"), "wb") as f:
        f.write(os.urandom(size))
    with open(os.path.join(res, "node", "node"), "wb") as f:
        f.write(node.encode() + os.urandom(size * 2))
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True, capture_output=True)
    return app


class Releases:
    """GitHub's API for a repository with releases, and the files they carry."""

    def __init__(self, dir_):
        self.dir = dir_
        self.list = []
        self.files = {}
        # The paths asked for, oldest first.
        self.asked = []
        # Files arrive changed on the way: they no longer match their checksums.
        self.broken = False
        # The bytes of files sent so far, and how many may go before the rest waits (None: all).
        self.sent, self.most = 0, None
        self.go = threading.Condition()
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):  # noqa: N802
                outer.answer(self)

            def log_message(self, *a):
                pass

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http.daemon_threads = True
        self.url = f"http://127.0.0.1:{self.http.server_port}"
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def close(self):
        self.allow(None)
        self.http.shutdown()

    def allow(self, most):
        """Lets `most` bytes of files go from now on, then holds the rest back; None lets all go."""
        with self.go:
            self.sent, self.most = 0, most
            self.go.notify_all()

    def publish(self, version, notes, size=400_000):
        """A release of `version`, its app and Node.js parts packed as package.sh packs them; how much they are in all."""
        at = os.path.join(self.dir, version)
        os.makedirs(at)
        app = bundle(at, version, notes, node=f"node of {version}", size=size)
        node = os.path.join(app, "Contents", "Resources", "node")
        called = release_files.names("mac", version)
        for name, src, arc in (("app", app, "Janus.app"), ("node", node, "node")):
            path = os.path.join(at, called[name])
            with tarfile.open(path, "w:gz") as t:
                t.add(src, arc, filter=lambda i: None if name == "app" and i.name.startswith("Janus.app/Contents/Resources/node") else i)
            with open(path, "rb") as f:
                self.files[called[name]] = f.read()
        part = release_files.part("mac", version, "15.0", Path(at), {name: {"content": f"{name} of {version}"} for name in ("app", "node")})
        # One of a platform this app has never heard of is none of its business.
        self.files[f"{version}/list"] = json.dumps({"platforms": {"plan9": {"manifest": "?"}, "mac": part}}).encode()
        assets = [{"name": called[name], "browser_download_url": f"{self.url}/files/{called[name]}"} for name in ("app", "node")]
        assets.append({"name": release_files.MANIFEST, "browser_download_url": f"{self.url}/files/{version}/list"})
        self.list.insert(0, {"tag_name": f"v{version}", "draft": False, "prerelease": "-rc." in version, "assets": assets,
                             "html_url": f"https://github.com/duoyuli/Janus/releases/tag/v{version}",
                             "body": body(version, ["mac"], written(notes))})
        return sum(len(self.files[called[name]]) for name in ("app", "node"))

    def answer(self, req):
        path = req.path.split("?")[0]
        self.asked.append(path)
        if path.startswith("/files/"):
            data = self.files[path[len("/files/"):]]
            # Another last byte, whatever it is: a fixed one would be the file's own now and then, and nothing broken.
            return self.send_file(req, data[:-1] + bytes([data[-1] ^ 1]) if self.broken and path.endswith((".gz", ".nupkg")) else data)
        found = None
        if path == "/releases/latest":
            found = next((r for r in self.list if not r["prerelease"]), None)
        elif path.startswith("/releases/tags/"):
            found = next((r for r in self.list if r["tag_name"] == path.rsplit("/", 1)[1]), None)
        elif path == "/git/matching-refs/tags/v":
            found = [{"ref": f"refs/tags/{r['tag_name']}"} for r in self.list]
        body = json.dumps({"message": "Not Found"} if found is None else found).encode()
        req.send_response(404 if found is None else 200)
        req.send_header("Content-Type", "application/json")
        req.send_header("Content-Length", str(len(body)))
        req.end_headers()
        req.wfile.write(body)

    def send_file(self, req, data):
        req.send_response(200)
        req.send_header("Content-Length", str(len(data)))
        req.end_headers()
        step = 16 << 10
        try:
            for i in range(0, len(data), step):
                chunk = data[i:i + step]
                with self.go:
                    self.go.wait_for(lambda: self.most is None or self.sent + len(chunk) <= self.most)
                    self.sent += len(chunk)
                req.wfile.write(chunk)
        except (BrokenPipeError, ConnectionResetError):
            pass  # the app gave the download up
