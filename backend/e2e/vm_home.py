"""Where this Mac keeps the virtual machines for development: a folder for each of them.
Only the standard library.
"""

import json
import os

# Each machine's folder in the default place.
FOLDERS = {"macos": "mac-vm", "windows": "windows-vm"}
CONFIG = "~/.config/janus/vm.json"


def vm_home(name):
    """The folder of the virtual machine `name` (`macos` or `windows`), outside the repository and any
    Janus home: what `CONFIG` says, {"macos": folder, "windows": folder}, each may be left out, else one in
    `~/.local/share/janus`. `JANUS_E2E_VM_HOME` takes the place of that and of `CONFIG`, for one command.
    Always a folder of the machine's own: removing it deletes all of that folder, and nothing beside it."""
    base = os.environ.get("JANUS_E2E_VM_HOME")
    chosen = {} if base else configured()
    return chosen.get(name) or os.path.join(os.path.expanduser(base or "~/.local/share/janus"), FOLDERS[name])


def configured():
    """What `CONFIG` says. One that is wrong ends the script: the machines are not looked for, made or
    removed in another place than the one meant."""
    path = os.path.expanduser(CONFIG)
    try:
        with open(path, encoding="utf-8") as f:
            said = json.load(f)
    except FileNotFoundError:
        return {}
    except (OSError, ValueError) as e:
        raise SystemExit(f"读不了虚拟机的位置 {CONFIG}：{e}") from e
    if not isinstance(said, dict) or set(said) - set(FOLDERS) or not all(isinstance(v, str) for v in said.values()):
        raise SystemExit(f"{CONFIG} 要写成 {{\"macos\": \"目录\", \"windows\": \"目录\"}}，不用的可以省略")
    folders = {name: os.path.normpath(os.path.expanduser(folder)) for name, folder in said.items()}
    for name, folder in folders.items():
        if not os.path.isabs(folder):
            raise SystemExit(f"{CONFIG} 里 {name} 的目录要写完整路径")
        # Removing one machine deletes its whole folder.
        if any(os.path.commonpath([folder, other]) == folder for n, other in folders.items() if n != name) or folder in ("/", os.path.expanduser("~")):
            raise SystemExit(f"{CONFIG} 里 {name} 的目录要只给它自己用")
    return folders
