# @project-doc docs/decisions/20261223-e2e_in_vm.md#real_agents
"""The models of the scenarios that use real ones (`--real`): one file each in `HOME`, the person's
own for these tests alone. Nothing is read of the Janus home they use, and nothing falls back on it.
Into the virtual machine go the files of the chosen scenarios (`scenario(takes=…)`), as `vm.Given`;
there the scenarios read them where they were put."""

import json
import os
from urllib.parse import urlsplit

from lib import Failure
import vm

HOME = "~/.config/janus/e2e"
MODEL = "api（接口格式）、baseUrl（接口地址）、model（模型名）和 key"
# What each file must hold, texts that are not empty, and how that is said to whoever has to write it.
FILES = {
    "claude": (("auth", "env.ANTHROPIC_BASE_URL", "env.ANTHROPIC_AUTH_TOKEN"),
               "auth（只能是 apikey）和 env（Claude Code 的环境变量，要有 ANTHROPIC_BASE_URL 和 ANTHROPIC_AUTH_TOKEN）"),
    "codex": (("baseUrl", "model", "effort", "key"), "baseUrl（Responses 接口的地址，带 /v1）、model（模型名）、effort（思考级别）和 key"),
    "pi": (("api", "baseUrl", "model", "key"), MODEL),
    "steward": (("api", "baseUrl", "model", "key"), MODEL),
}


def load(name):
    """What the file of `name` (of `FILES`) holds; a Failure saying what is missing, never what is
    there."""
    fields, said = FILES[name]
    in_guest = vm.GUEST in os.environ
    path = vm.guest_dir("product", vm.GIVEN, f"{name}.json") if in_guest else os.path.expanduser(f"{HOME}/{name}.json")
    want = f"真实模型的测试从 {HOME}/{name}.json 读配置，这个文件是一个 JSON 对象，字段有 {said}，都是不为空的文字"
    try:
        with open(path) as f:
            held = json.load(f)
    except FileNotFoundError:
        raise Failure(f"没有 {HOME}/{name}.json。{want}") from None
    except (OSError, ValueError) as e:
        # Not the parser's own words: they may quote the key.
        raise Failure(f"读不出 {HOME}/{name}.json（{type(e).__name__}）。{want}") from None

    def at(dotted):
        value = held
        for part in dotted.split("."):
            value = value.get(part) if isinstance(value, dict) else None
        return value
    missing = [k for k in fields if not (isinstance(at(k), str) and at(k).strip())]
    if missing:
        raise Failure(f"{HOME}/{name}.json 里缺 {'、'.join(missing)}。{want}")
    # A signed-in account would be one of this Mac's: its token is replaced when it is used.
    if name == "claude" and held["auth"] != "apikey":
        raise Failure(f"{HOME}/{name}.json 里的 auth 不是 apikey。{want}")
    return held


def agent(kind, folder):
    """The agent `kind` (claude, codex or pi) of the tests, as the settings route takes it. A custom
    API of Codex's has no field for the model, which its trial prompt would then choose: its
    settings are imported from a `config.toml` written into `folder`, the key not in it."""
    held = load(kind)
    auth = "apikey"
    if kind == "claude":
        own = {"envText": "\n".join(f'{k}="{v}"' for k, v in held["env"].items())}
    elif kind == "codex":
        text = json.dumps  # a JSON text is one of TOML's
        with open(os.path.join(folder, "config.toml"), "w") as f:
            f.write(f'model = {text(held["model"])}\nmodel_reasoning_effort = {text(held["effort"])}\nmodel_provider = "e2e"\n\n'
                    f'[model_providers.e2e]\nname = "e2e"\nbase_url = {text(held["baseUrl"])}\nenv_key = "OPENAI_API_KEY"\nwire_api = "responses"\n')
        auth, own = "import", {"source": folder, "envText": f'OPENAI_API_KEY="{held["key"]}"'}
    else:
        own = {"api": held["api"], "baseUrl": held["baseUrl"], "model": held["model"], "apiKey": held["key"]}
    return {"id": f"e2e-{kind}", "kind": kind, "name": f"e2e {kind}", "auth": auth, **own}


def steward_model():
    """The steward's model of the tests, as the settings route takes it."""
    return {**{k: v for k, v in load("steward").items() if k in FILES["steward"][0]}, "thinking": "high", "briefOn": False}


def pack(chosen):
    """(what the scenarios `chosen` take into the machine, None when that is nothing; {scenario: why
    it cannot run})."""
    held, refused, left = {}, {}, []
    for s in chosen:
        try:
            for name in s.takes:
                if name not in held:
                    held[name] = load(name)
        except Failure as e:
            refused[s.name] = str(e)
        else:
            if s.takes:
                left += [f"{s.name}/home/data/{part}" for part in ("agents", "secrets")]
    if not held:
        return None, refused
    secrets, private = [], []
    for name, text in (pair for value in held.values() for pair in vm.fields(value)):
        if vm.NAMED.search(name):
            secrets.append(text)
        elif "://" in text:
            # An address is no credential, but the person's own.
            secrets += vm.embedded(text)
            private += [text.rstrip("/"), urlsplit(text).hostname or text]
    return vm.Given({f"{name}.json": json.dumps(value).encode() for name, value in held.items()}, secrets, left, private), refused
