"""本机环境: agents' HOME is linked to the person's home folder, but for a list of paths
(docs/operations/20261031-security.md#host_env)."""

import os

from app import drawn
from scenarios import scenario


@scenario("host-env")
def host_env(ctx, c):
    """本机环境：你用户目录里的登录、钥匙串和工具配置链接给 Agent，列出的路径不带：默认是常见 Agent 的配置和敏感数据；只有本机应用能读写；权限页按来由分组，默认的收起；Janus 自己的数据总不带；每次打开这一页重新看本机有哪些；在应用里加一个路径，正在用的会话的用户目录里立刻没有它，移除后又有，本机的文件不动；同一条命令在本机和 Agent 环境里各跑一次，结果一致；恢复默认"""
    host = ctx.host_home
    files = {".config/gh/hosts.yml": "github.com:\n  user: e2e\n", ".lark-cli/config.json": "{}",
             "Library/Application Support/lark-cli/user.enc": "token", "Library/Keychains/login.keychain-db": "",
             ".codex/config.toml": "", ".agents/skills/x/SKILL.md": "", ".aws/credentials": "secret", ".zshrc": "",
             ".claude.json": "{}", ".local/share/opencode/auth.json": "{}", ".janus/config.toml": ""}
    for rel, text in files.items():
        os.makedirs(os.path.dirname(os.path.join(host, rel)), exist_ok=True)
        with open(os.path.join(host, rel), "w") as f:
            f.write(text)

    for method, path, body in (("GET", "/api/host-env", None), ("PUT", "/api/host-env", {"paths": []}),
                               ("POST", "/api/host-env/try", {"command": "true"})):
        code, _ = ctx.api_error(method, path, body, headers={"Origin": "https://evil.example"})
        c(code in (401, 403), f"网页发来的 {method} {path} 被拒绝，只给本机的应用（{code}）")
    v = ctx.api("GET", "/api/host-env")
    hidden = {h["path"]: h for h in v["hidden"]}
    own = (".codex", ".claude", ".claude.json", ".pi", ".config/opencode", ".local/share/opencode", ".gemini", ".grok")
    c(all(p in hidden for p in own) and hidden[".claude.json"]["here"] and not hidden[".grok"]["here"],
      "6 种 Agent 自己的目录都在默认清单里，不管本机有没有")
    c(v["janus"] == [".janus"], f"Janus home 在别处，默认位置 ~/.janus 照样不带（{v['janus']}）")
    c(v["defaults"] and hidden[".codex"]["why"] == "agent" and hidden[".codex"]["here"] and hidden[".agents"]["why"] == "agent"
      and hidden[".aws"]["why"] == "sensitive" and ".ssh" not in hidden,
      "清单默认是常见 Agent 的配置和敏感数据，没有 ~/.ssh")

    # A session opened now: its home folder is the person's, but what is hidden.
    t = ctx.team("hostenv", members=("m1",))
    chat = ctx.open_chat(t.member("m1"), what="会话打开").id
    home = os.path.join(ctx.home, "data", "agents", t.member_agent["id"], "home")

    def same(rel):
        p = os.path.join(home, rel)
        return os.path.islink(p) and os.path.realpath(p) == os.path.realpath(os.path.join(host, rel))

    c(same(".config/gh") and same(".lark-cli") and same("Library/Application Support/lark-cli") and same("Library/Keychains")
      and same(".zshrc") and not os.path.lexists(os.path.join(home, ".codex")) and not os.path.lexists(os.path.join(home, ".agents"))
      and not any(os.path.lexists(os.path.join(home, p)) for p in (".aws", ".claude.json", ".local/share/opencode", ".janus")),
      "会话的用户目录里，登录、钥匙串和配置都链接到本机的同一份，Agent 的配置、~/.aws 和 ~/.janus 不在")

    if ctx.app:
        st = ctx.app.until(lambda s: ".config/gh" in ((s.get("hostEnv") or {}).get("hidden") or []),
                           "应用里加上 ~/.config/gh", "open settings:host-env", "host-hide .config/gh on")
        c(st["hostEnv"]["defaults"] is False, "改过之后不再是默认列表")
        added, codex = "从清单移除 .config/gh", "从清单移除 .codex"
        st = ctx.app.until(lambda s: added in s["clickable"], "应用里「你加的」展开着，列出 ~/.config/gh")
        c("Agent 自己的配置" in st["clickable"] and "敏感数据" in st["clickable"] and codex not in st["clickable"],
          "Janus 默认放的两组收起，只写有几项")
        st = ctx.app.until(lambda s: codex in s["clickable"], "点开「Agent 自己的配置」，能看到并移除 ~/.codex", "click Agent 自己的配置")
        grok = "从清单移除 .grok"
        c(grok not in st["clickable"], "本机没有的 ~/.grok 不列出")
        os.makedirs(os.path.join(host, ".grok"))
        ctx.app.do("open settings:about")
        ctx.app.until(lambda s: "Agent 自己的配置" in s["clickable"], "再打开权限页", "open settings:permissions")
        ctx.app.until(lambda s: grok in s["clickable"], "本机刚有的 ~/.grok，再打开这一页就列出来", "click Agent 自己的配置")
    else:
        ctx.api("PUT", "/api/host-env", {"paths": [h for h in hidden] + [".config/gh"]})
    c(not os.path.lexists(os.path.join(home, ".config/gh")) and os.path.exists(os.path.join(host, ".config/gh/hosts.yml")),
      "加上后，正在用的会话的用户目录里立刻没有它，本机的文件不动")

    tried = ctx.api("POST", "/api/host-env/try", {"command": "cat ~/.zshrc && cat ~/.aws/credentials"})
    c(tried["host"]["code"] == 0 and "secret" in tried["host"]["output"] and tried["agent"]["code"] != 0,
      f"同一条命令本机能读 ~/.aws，Agent 环境里读不到（{tried['host']['code']} / {tried['agent']['code']}）")
    if ctx.app:
        st = ctx.app.until(lambda s: (s.get("hostTry") or {}).get("agent", {}).get("code") == 0, "应用里试一条命令，两边都成功",
                           "host-try cat ~/.lark-cli/config.json")
        ctx.app.do("shot host-env")
        c(st["hostTry"]["host"]["code"] == 0 and drawn(ctx.app.picture("host-env")), "应用：本机环境页和试命令的结果画出来了（host-env.png）")
        ctx.app.until(lambda s: ".config/gh" not in ((s.get("hostEnv") or {}).get("hidden") or []), "应用里移除 ~/.config/gh", "host-hide .config/gh off")
    else:
        ctx.api("PUT", "/api/host-env", {"paths": [h for h in hidden]})
    c(same(".config/gh"), "移除后，会话的用户目录里又有 ~/.config/gh")
    code, why = ctx.api_error("PUT", "/api/host-env", {"paths": [".config", ".config/gh"]})
    c(code == 400 and "里面" in why, f"一个路径在另一个里面时被拒绝（{code}）")
    v = ctx.api("PUT", "/api/host-env", {"paths": None})
    c(v["defaults"] and {h["path"] for h in v["hidden"]} == set(hidden), "恢复默认")
