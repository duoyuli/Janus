"""What a Windows program is and which libraries it loads as it starts, read from the file itself."""

import mmap
import struct
from pathlib import Path

X64 = 0x8664


class NotAProgram(Exception):
    pass


def _header(data):
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise NotAProgram
    at = struct.unpack_from("<I", data, 0x3C)[0]
    if data[at:at + 4] != b"PE\0\0":
        raise NotAProgram
    return at


def machine(path):
    data = Path(path).read_bytes()
    return struct.unpack_from("<H", data, _header(data) + 4)[0]


def imports(path):
    """The libraries `path` names, in small letters: those it loads as it starts, and those it loads when it first uses them."""
    with open(path, "rb") as f:
        if f.seek(0, 2) == 0:
            raise NotAProgram
        with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
            return _imports(data)


def _imports(data):
    pe = _header(data)
    count, size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    optional = pe + 24
    directories = optional + (112 if struct.unpack_from("<H", data, optional)[0] == 0x20B else 96)
    sections = [struct.unpack_from("<IIII", data, optional + size + 40 * i + 8) for i in range(count)]

    def place(address):
        for virtual, start, raw, at in sections:
            if start <= address < start + max(virtual, raw):
                return address - start + at
        raise NotAProgram

    def name(address):
        at = place(address)
        return data[at:data.find(b"\0", at)].decode("ascii").lower()

    found = set()
    # Which directory, how long an entry of it is, and where in the entry the name is.
    for directory, length, at in ((1, 20, 12), (13, 32, 4)):
        start = struct.unpack_from("<I", data, directories + 8 * directory)[0]
        if not start:
            continue
        entry = place(start)
        while address := struct.unpack_from("<I", data, entry + at)[0]:
            found.add(name(address))
            entry += length
    return found


# The runtimes that are not part of Windows though a developer's machine and GitHub's have them in the system's folder.
NOT_WINDOWS = ("vcruntime", "msvcp", "msvcr", "concrt", "vcomp", "vccorlib", "mfc", "ucrtbased", "hostfxr", "hostpolicy", "coreclr", "microsoft.windowsappruntime")


def missing(folder, system=r"C:\Windows\System32"):
    """What the programs of `folder` load that is neither in it nor Windows' own, a line each."""
    programs = [p for p in Path(folder).rglob("*") if p.suffix.lower() in (".exe", ".dll", ".node")]
    here = {p.name.lower() for p in programs}
    wrong = []
    for program in programs:
        try:
            wants = imports(program)
        except NotAProgram:
            continue
        for lib in sorted(wants - here):
            if lib.startswith(NOT_WINDOWS):
                wrong.append(f"{program.relative_to(folder)} 要用 {lib}，它不是 Windows 自带的")
            elif not lib.startswith(("api-ms-win-", "ext-ms-")) and not (Path(system) / lib).exists():
                wrong.append(f"{program.relative_to(folder)} 要用 {lib}，包里和系统里都没有")
    return wrong
