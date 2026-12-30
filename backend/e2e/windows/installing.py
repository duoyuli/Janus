"""The commands that pack the Windows app and try the packages on this machine: install, open, update, uninstall."""
# @project-doc docs/operations/20261227-windows.md#install_check

# The version that is installed, and the one after it that it is updated to: later than any date.
PACKED, NEXT = "2000.01.02", "2999.01.01"


def packing(python, keys, to):
    """Three packages under `to`: one with the public key people's have, and two versions with keys made for this alone. The first two are of the same
    version, so that the service is built once for both."""
    pack = [python, "frontend/windows/scripts/package.py", "--version"]
    return [[python, "frontend/windows/scripts/update_signing.py", "trial", keys],
            [*pack, PACKED, "--trial", keys, "--out", f"{to}/trial"], [*pack, PACKED, "--out", f"{to}/official"],
            [*pack, NEXT, "--trial", keys, "--previous", f"{to}/trial", "--out", f"{to}/next"]]


def trying(python, packed, out):
    """Both are installed and removed. That leaves the person's data, and the second is to find a computer without any."""
    def one(which, *more):
        return [python, "frontend/windows/e2e/install.py", "--package", f"{packed}/{which}", "--version", PACKED, "--next", f"{packed}/next", "--next-version", NEXT,
                "--out", f"{out}/install-{which}", *more]
    return [one("trial"), ["cmd", "/c", "rmdir /s /q %USERPROFILE%\\.janus"], one("official", "--official")]
