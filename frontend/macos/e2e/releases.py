"""A stand-in for Janus's GitHub releases and for the installed app that updates from them
(docs/operations/20261213-e2e_scenarios.md#writing_scenarios). The app under test looks for updates,
downloads, unpacks and verifies them for real, over HTTP on this Mac; the swap itself is only noted
(`DriverEffects`), so no Janus.app is ever replaced."""

import hashlib
import json
import os
import plistlib
import shutil
import subprocess
import tarfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

INSTALL = ("下载 Janus-{v}.dmg，打开后把 Janus 拖进「应用程序」。安装包没有用 Apple 开发者证书签名。\n\n"
           "Download Janus-{v}.dmg, open it and drag Janus into Applications. The package is not signed with an Apple developer certificate.")


def bundle(at, version, notes="", node="n1", size=0):
    """A small signed Janus.app of `version` in folder `at`, laid out as package.sh does, `size` bytes
    of padding in it; its path."""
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
            f.write(notes + "\n")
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
        parts = []
        for name, src, arc in (("app", app, "Janus.app"), ("node", node, "node")):
            file = f"Janus-{version}-{name}.tar.gz"
            path = os.path.join(at, file)
            with tarfile.open(path, "w:gz") as t:
                t.add(src, arc, filter=lambda i: None if name == "app" and i.name.startswith("Janus.app/Contents/Resources/node") else i)
            data = open(path, "rb").read()
            parts.append({"name": name, "file": file, "sha256": hashlib.sha256(data).hexdigest(), "size": len(data), "content": f"{name} of {version}"})
            self.files[file] = data
        self.files[f"{version}/update.json"] = json.dumps({"version": version, "build": 1, "minimumSystemVersion": "15.0", "parts": parts}).encode()
        assets = [{"name": p["file"], "browser_download_url": f"{self.url}/files/{p['file']}"} for p in parts]
        assets.append({"name": "update.json", "browser_download_url": f"{self.url}/files/{version}/update.json"})
        self.list.insert(0, {"tag_name": f"v{version}", "draft": False, "prerelease": "-rc." in version, "assets": assets,
                             "html_url": f"https://github.com/duoyuli/Janus/releases/tag/v{version}",
                             "body": f"{notes}\n\n---\n\n{INSTALL.format(v=version)}"})
        return sum(p["size"] for p in parts)

    def answer(self, req):
        path = req.path.split("?")[0]
        self.asked.append(path)
        if path.startswith("/files/"):
            data = self.files[path[len("/files/"):]]
            return self.send_file(req, data[:-1] + b"?" if self.broken and path.endswith(".gz") else data)
        found = None
        if path == "/releases/latest":
            found = next((r for r in self.list if not r["prerelease"]), None)
        elif path == "/releases":
            found = self.list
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
