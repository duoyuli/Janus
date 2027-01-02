"""本机环境: agents' HOME is linked to the person's home folder, but for a list of paths."""

import os

import system
from app import drawn
from scenarios import scenario


@scenario("host-env")
def host_env(ctx, c):
    """本机环境：你用户目录里的登录、钥匙串和工具配置链接给 Agent，列出的路径不带：默认正好是 Agent 自己的配置（Mac 上 8 项，Windows 上装不了 Grok，少它一项），路径按这台电脑的写法显示，云服务凭据照常带；一种 Agent 自己的登录和会话不链接给它，别的 Agent 照常链接；只有本机应用能读写；权限页按来由分组，默认的收起，没有「敏感数据」一组；Janus 自己的数据总不带；每次打开这一页重新看本机有哪些；在应用里加一个路径，正在用的会话的用户目录里立刻没有它，移除后又有，本机的文件不动；同一条命令在本机和 Agent 环境里各跑一次，结果一致；恢复默认"""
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
    setups = {".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".pi"} | (set() if system.WINDOWS else {".grok"})
    c(set(hidden) == setups and hidden[".claude.json"]["here"] and not hidden.get(".grok", {}).get("here"),
      f"默认清单正好是能装的 Agent 的 {len(setups)} 项，不管本机有没有（{sorted(hidden)}）")
    said = lambda rel: os.path.join(host, *rel.split("/")) if system.WINDOWS else f"~/{rel}"
    c(all(system.same_path(h["said"], said(p)) if system.WINDOWS else h["said"] == said(p) for p, h in hidden.items()) and not (system.WINDOWS and "/" in "".join(h["said"] for h in v["hidden"])),
      f"路径按这台电脑的写法显示（{hidden['.config/opencode']['said']}）")
    c(v["janus"] == [".janus"], f"Janus home 在别处，默认位置 ~/.janus 照样不带（{v['janus']}）")
    c(v["defaults"] and hidden[".codex"]["here"] and {h["why"] for h in v["hidden"]} == {"agent"},
      "默认的都是 Agent 自己的配置，没有别的来由")

    # A session opened now: its home folder is the person's, but what is hidden.
    t = ctx.team("hostenv", members=("m1",))
    chat = ctx.open_chat(t.member("m1"), what="会话打开").id
    home = os.path.join(ctx.home, "data", "agents", t.member_agent["id"], "home")

    def same(rel):
        p = os.path.join(home, rel)
        return system.leads_to(p, os.path.join(host, rel))

    c(same(".aws") and same(".config/gh") and same(".lark-cli") and same("Library/Application Support/lark-cli") and same("Library/Keychains")
      and same(".zshrc") and not os.path.lexists(os.path.join(home, ".codex")) and not os.path.lexists(os.path.join(home, ".agents"))
      and not any(os.path.lexists(os.path.join(home, p)) for p in (".claude.json", ".janus")),
      "会话的用户目录里，登录、钥匙串、~/.aws 和配置都链接到本机的同一份，Agent 的配置和 ~/.janus 不在")

    # OpenCode's own sign-in, as an earlier version had linked it with this path off the list.
    data = ".local/share/opencode"
    c(same(data), "别的 Agent 的用户目录里照常有 OpenCode 的登录和会话")
    oc = ctx.team("hostenvoc", members=("m1",), member_kind="opencode")
    oc_home = os.path.join(ctx.home, "data", "agents", oc.member_agent["id"], "home")
    own = os.path.join(oc_home, data)
    os.makedirs(own + ".janus-own")
    with open(os.path.join(own + ".janus-own", "auth.json"), "w") as f:
        f.write("own")
    system.link_folder(os.path.join(host, data), own)
    ctx.open_chat(oc.member("m1"), what="OpenCode 的会话打开")
    with open(os.path.join(own, "auth.json")) as f, open(os.path.join(host, data, "auth.json")) as g:
        c(not system.is_link(own) and f.read() == "own" and g.read() == "{}" and not os.path.lexists(own + ".janus-own"),
          "OpenCode 自己的用户目录里收回了指向本机登录的链接，放回它自己的，本机的文件不动")

    if ctx.app:
        st = ctx.app.until(lambda s: ".config/gh" in ((s.get("hostEnv") or {}).get("hidden") or []),
                           "应用里加上 ~/.config/gh", "open settings:host-env", "host-hide .config/gh on")
        c(st["hostEnv"]["defaults"] is False, "改过之后不再是默认列表")
        added, codex = "从清单移除 .config/gh", "从清单移除 .codex"
        st = ctx.app.until(lambda s: added in s["clickable"], "应用里「你加的」展开着，列出 ~/.config/gh")
        c("Agent 自己的配置" in st["clickable"] and "敏感数据" not in st["clickable"] and codex not in st["clickable"],
          "Janus 默认放的一组收起，只写有几项，没有「敏感数据」")
        st = ctx.app.until(lambda s: codex in s["clickable"], "点开「Agent 自己的配置」，能看到并移除 ~/.codex", "click Agent 自己的配置")
        grok = "从清单移除 .grok"
        c(grok not in st["clickable"], "本机没有的 ~/.grok 不列出")
        os.makedirs(os.path.join(host, ".grok"))
        ctx.app.do("open settings:general")
        ctx.app.until(lambda s: "Agent 自己的配置" in s["clickable"], "再打开权限页", "open settings:permissions")
        ctx.app.until(lambda s: grok in s["clickable"], "本机刚有的 ~/.grok，再打开这一页就列出来", "click Agent 自己的配置")
    else:
        ctx.api("PUT", "/api/host-env", {"paths": [h for h in hidden] + [".config/gh"]})
    c(not os.path.lexists(os.path.join(home, ".config/gh")) and os.path.exists(os.path.join(host, ".config/gh/hosts.yml")),
      "加上后，正在用的会话的用户目录里立刻没有它，本机的文件不动")

    tried = ctx.api("POST", "/api/host-env/try", {"command": system.one_after_another("cat ~/.zshrc", "cat ~/.aws/credentials", "cat ~/.codex/config.toml")})
    c(tried["host"]["code"] == 0 and "secret" in tried["agent"]["output"] and tried["agent"]["code"] != 0,
      f"同一条命令，Agent 环境里读得到 ~/.aws，读不到 ~/.codex（{tried['host']['code']} / {tried['agent']['code']}）")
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
