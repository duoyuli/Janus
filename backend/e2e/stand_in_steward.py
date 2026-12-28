"""The scripted steward (`backend/testdata/fake_pi.py`) in the place of its sidecar, for the end-to-end tests of both apps."""

import hashlib
import json
import os

from lib import ROOT

FAKE_PI = os.path.join(ROOT, "backend", "testdata", "fake_pi.py")
SIDECAR = os.path.join(ROOT, "backend", "crates", "janus-assets", "sidecar")


def stand_in_sidecar(home, python, lines=None):
    """The sidecar as Janus finds it installed (`cache/steward/<version>/`, its marker written):
    a script for Janus's Node that hands stdio to fake_pi.py, so no npm install runs; Python writes
    no bytecode, which would land under the Janus home the sidecar runs in. The version is
    computed as `steward::sidecar::version` does. `lines` is a lines file for fake_pi.py."""
    h = hashlib.sha256()
    for name in ("sidecar.mjs", "context.mjs", "package.json", "package-lock.json"):
        with open(os.path.join(SIDECAR, name), "rb") as f:
            h.update(f.read())
        h.update(b"\0")
    d = os.path.join(home, "cache", "steward", h.hexdigest()[:12])
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "sidecar.mjs"), "w") as f:
        f.write("// Stand-in steward sidecar for Janus's end-to-end test.\n"
                "import { spawnSync } from 'node:child_process';\n"
                f"const r = spawnSync({json.dumps(python)}, {json.dumps(['-B', FAKE_PI] + ([lines] if lines else []))}, {{ stdio: 'inherit' }});\n"
                "process.exit(r.status === null ? 1 : r.status);\n")
    with open(os.path.join(d, ".janus-sidecar.json"), "w") as f:
        f.write("{}")
