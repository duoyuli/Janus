"""Where this Mac keeps the virtual machines for development: one folder, with one in it for each of them.
Only the standard library.
"""

import os


def vm_home(name):
    """The folder of the virtual machine `name`, outside the repository and any Janus home.
    `JANUS_E2E_VM_HOME` takes the place of `~/.local/share/janus`, to have them on another disk. Always a
    folder of the machine's own: removing it deletes all of that folder, and nothing beside it."""
    return os.path.join(os.path.expanduser(os.environ.get("JANUS_E2E_VM_HOME") or "~/.local/share/janus"), name)
