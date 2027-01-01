"""How the stand-in agent (fake_acp.py) does not go back into a session: as each kind says that it has none, or as the
`fail-load` file in FAKE_DIR asks."""
import json
import os
import time


def no_such_session(here, sid):
    """How each kind says it has no session `sid`."""
    if here.PI is not None:
        return here.Error(-32602, "Invalid params", f"Unknown sessionId: {sid}")
    if here.OPENCODE:
        return here.Error(-32602, f"Invalid params: session not found: {sid}", {"sessionId": sid})
    if here.GROK:
        return here.Error(-32603, "Path not found.", {"detail": "No such file or directory (os error 2)", "code": "FS_NOT_FOUND"})
    if here.ANTIGRAVITY:
        return here.Error(-32002, f"Session not found: {sid}")
    return here.Error(-32002, "Resource not found", {"sessionId": sid})


def fail_load(here, sid, method):
    """What FAKE_DIR/fail-load asks of going back into `sid` (see fake_acp.py); true to replay nothing."""
    path = os.path.join(here.DIR, "fail-load")
    if not os.path.exists(path):
        return False
    said = open(path).read()
    here.log(f"refused {method}")
    if said == "forgets":
        return True
    if said == "hang":
        time.sleep(3600)
    if not said:
        if here.ANTIGRAVITY and method == "session/resume":
            raise here.Error(-32603, f"Failed to read session {sid}; retry, or load it with session/load")
        raise no_such_session(here, sid)
    error = json.loads(said)
    if error.get("times"):
        error["times"] -= 1
        if error["times"]:
            with open(path, "w") as f:
                f.write(json.dumps(error))
        else:
            os.remove(path)
    raise here.Error(error["code"], error["message"], error.get("data"))
