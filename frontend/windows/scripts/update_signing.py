#!/usr/bin/env python3
"""The signature an installed Janus asks of a release before it updates: over `releases.win.json`, which names every file with its SHA-256.
The app is packed with two public keys (frontend/windows/update-keys.json): the one in use, and a spare for when that one is damaged or is to be replaced.

    update_signing.py make             once, by the maintainer on their Mac: makes both, in ~/.config/janus/signing/
    update_signing.py sign DIR TAG     in the release: holds what was packed to what it says of itself, and signs it, with the key in
                                       WINDOWS_UPDATE_KEY (the workflow's, never written to a file) or else the one on that Mac
    update_signing.py check DIR TAG    whether what is in DIR is a release of ours: signed, and as it was signed
    update_signing.py ready            whether the public keys are there, without which no release can be packed
    update_signing.py trial DIR        keys for a test: thrown away after, never a release's

No private key is ever printed, given to a program as an argument, or put into the repository.
"""
# @project-doc docs/operations/20261213-security_sources.md#windows_updates

import base64
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

KEPT = Path.home() / ".config" / "janus" / "signing"
KEYS = Path(__file__).resolve().parents[1] / "update-keys.json"
MANIFEST = "releases.win.json"
SIGNATURE = MANIFEST + ".sig"
NAMES = ("inUse", "spare")
# What comes before the point of every P-256 public key.
P256 = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")


def openssl(*args, given=None, may_fail=False):
    """What it says goes nowhere: a log of a release is public, and an error names the folder of whoever runs it."""
    at = shutil.which("openssl")
    if not at and shutil.which("git"):  # Git for Windows brings one.
        at = next((str(p / "usr" / "bin" / "openssl.exe") for p in Path(shutil.which("git")).resolve().parents if (p / "usr" / "bin" / "openssl.exe").exists()), None)
    if not at:
        raise SystemExit("找不到 openssl")
    done = subprocess.run([at, *map(str, args)], input=given, capture_output=True)
    if done.returncode and not may_fail:
        raise SystemExit(f"openssl {args[0]} 没有成功")
    return done.stdout


def valid(key):
    try:
        read = base64.b64decode(key, validate=True)
    except ValueError:
        return False
    return len(read) == 91 and read.startswith(P256)


def public_keys(at=None):
    """The two public keys, in base64. A release without both is not packed: nothing could ever be signed for it."""
    said = json.loads(Path(at or KEYS).read_text(encoding="utf-8"))
    keys = [said[name] for name in NAMES]
    if not all(keys):
        raise SystemExit("还没有更新签名的公钥，不能打正式版：先由维护者运行 update_signing.py make（docs/operations/20261228-release_flow.md#windows_keys）")
    if not all(map(valid, keys)) or keys[0] == keys[1]:
        raise SystemExit("更新签名的公钥不对：要两把不同的 P-256 公钥")
    return keys


def public_of(private):
    """Of a private key in a file, or of one given as it is."""
    given = isinstance(private, bytes)
    return base64.b64encode(openssl("pkey", *([] if given else ["-in", private]), "-pubout", "-outform", "DER", given=private if given else None)).decode()


def make_key(at):
    """A new private key in the file `at`, for its owner alone from the first byte."""
    os.close(os.open(at, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600))
    openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-pkeyopt", "ec_param_enc:named_curve", "-out", at)
    return public_of(at)


def write_keys(at, keys):
    Path(at).write_text(json.dumps(dict(zip(NAMES, keys, strict=True)), indent=1) + "\n", encoding="utf-8", newline="\n")


def signature(private, said):
    if not isinstance(private, bytes):
        return openssl("dgst", "-sha256", "-sign", private, given=said)
    # The key goes in where what is signed goes otherwise: that is public, and may be in a file.
    with tempfile.TemporaryDirectory(prefix="janus-signature-") as tmp:
        (Path(tmp) / "said").write_bytes(said)
        return openssl("dgst", "-sha256", "-sign", "/dev/stdin", Path(tmp) / "said", given=private)


def signed_by(keys, said, signed):
    """The one of `keys` whose signature of `said` this is; None for none."""
    with tempfile.TemporaryDirectory(prefix="janus-signature-") as tmp:
        public, sig = Path(tmp) / "public.pem", Path(tmp) / "sig"
        sig.write_bytes(signed)
        for key in keys:
            public.write_text(f"-----BEGIN PUBLIC KEY-----\n{key}\n-----END PUBLIC KEY-----\n", encoding="ascii")
            if b"Verified OK" in openssl("dgst", "-sha256", "-verify", public, "-signature", sig, given=said, may_fail=True):
                return key
    return None


def listed(folder, tag, every=True):
    """The files the list in `folder` names, all of them of version `tag` and as it says; without `every`, one that is not there is left out."""
    from package import package_version

    packed = package_version(tag.removeprefix("v"))
    files = json.loads((folder / MANIFEST).read_text(encoding="utf-8"))["Assets"]
    if sorted(f["Type"] for f in files) not in (["Full"], ["Delta", "Full"]):
        raise SystemExit("更新清单里的文件不对：要一个整包，至多再加一个差分")
    for file in files:
        name = file["FileName"]
        if file["PackageId"] != "Janus" or file["Version"] != packed or not re.fullmatch(r"Janus-[0-9A-Za-z.\-]+\.nupkg", name):
            raise SystemExit(f"更新清单里的 {name} 不是 {tag} 的")
        if every or (folder / name).exists():
            data = (folder / name).read_bytes()
            if len(data) != file["Size"] or hashlib.sha256(data).hexdigest() != file["SHA256"].lower():
                raise SystemExit(f"{name} 和更新清单说的不一样")
    return files


def for_release(folder, files, keys):
    """Stop unless nothing but `files` would go out, and the app in them asks for these keys: one packed for a test asks for others."""
    if {p.name for p in folder.glob("*.nupkg")} != {f["FileName"] for f in files}:
        raise SystemExit("有更新清单里没有的更新文件")
    [full] = [f["FileName"] for f in files if f["Type"] == "Full"]
    with zipfile.ZipFile(folder / full) as z:
        [app] = [n for n in z.namelist() if n.endswith("/Janus.dll")]
        said = z.read(app)
    if not all(key.encode() in said for key in keys):
        raise SystemExit("包里的应用带的不是正式版的公钥，不能发布")


def make():
    """Both keys, by the maintainer, once: an installed Janus takes nothing signed with others."""
    KEPT.mkdir(parents=True, exist_ok=True)
    KEPT.chmod(0o700)
    kept = [KEPT / name for name in ("windows-update.pem", "windows-update-spare.pem")]
    there = [p.name for p in kept if p.exists()]
    if there or any(json.loads(KEYS.read_text(encoding="utf-8")).values()):
        raise SystemExit(f"已经有更新签名的钥匙了（{'、'.join(there) or KEYS.name}），不覆盖：换掉它们，已经装上的应用会拒绝之后的更新")
    keys = [make_key(p) for p in kept]
    for private, key in zip(kept, keys, strict=True):
        if signed_by([key], b"janus", signature(private, b"janus")) != key:
            raise SystemExit(f"{private.name} 签的名验不过，没有写下公钥")
    write_keys(KEYS, keys)
    print(f"""做好了，两把私钥在 ~/.config/janus/signing/：
  {kept[0].name}  在用的
  {kept[1].name}  备用的
公钥写进了 frontend/windows/update-keys.json，提交它：
  在用  {keys[0]}
  备用  {keys[1]}
在用的私钥存进 GitHub 的 release 环境，备用的只留在这里：
  gh secret set WINDOWS_UPDATE_KEY --env release < ~/.config/janus/signing/{kept[0].name}
两把都丢了，已经装上的 Windows 应用就再也收不到更新。""")


def sign(folder, tag, private):
    keys = public_keys()
    if isinstance(private, bytes):
        pass
    elif not private.is_file():
        raise SystemExit(f"没有签名用的私钥：{private.name}")
    elif os.name == "posix" and stat.S_IMODE(private.stat().st_mode) & 0o077:
        raise SystemExit(f"{private.name} 别的用户也能读，先 chmod 600")
    if public_of(private) not in keys:
        raise SystemExit("私钥和 update-keys.json 里的公钥对不上，签了应用也不认")
    for_release(folder, listed(folder, tag), keys)
    said = (folder / MANIFEST).read_bytes()
    (folder / SIGNATURE).write_bytes(signature(private, said))
    check(folder, tag)


def check(folder, tag):
    keys = public_keys()
    if not (folder / SIGNATURE).is_file() or not signed_by(keys, (folder / MANIFEST).read_bytes(), (folder / SIGNATURE).read_bytes()):
        raise SystemExit(f"{tag} 的更新清单没有签名，或者签名不对")
    listed(folder, tag, every=False)
    print(f"{tag} 的更新清单签名正确")


def trial(folder):
    """A pair as a release has, and a stranger's."""
    folder.mkdir(parents=True, exist_ok=True)
    write_keys(folder / "keys.json", [make_key(folder / "in-use.pem"), make_key(folder / "spare.pem")])
    make_key(folder / "stranger.pem")


def main(argv):
    # Out of the environment first: nothing started here is given it that way.
    given = os.environ.pop("WINDOWS_UPDATE_KEY", "").strip()
    match argv:
        case ["make"]: make()
        case ["sign", folder, tag]: sign(Path(folder), tag, (given + "\n").encode() if given else KEPT / "windows-update.pem")
        case ["check", folder, tag]: check(Path(folder), tag)
        case ["ready"]: public_keys()
        case ["trial", folder]: trial(Path(folder))
        case _: raise SystemExit(__doc__)


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    main(sys.argv[1:])
