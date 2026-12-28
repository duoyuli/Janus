"""Setting Janus up from a terminal: the `janus` command the person's own agent runs, on a Janus
of its own (it adds agents and binds the default digital employees)."""

import json
import os
import subprocess

import system
from app import drawn
from lib import Fake
from scenarios import scenario

KEY = "sk-cli-e2e-key-5b20"
TOKEN = "sk-cli-e2e-token-91c7"
STEWARD_KEY = "sk-cli-e2e-steward-03de"


@scenario("cli", own=True)
def cli(ctx, c):
    """用命令行配置：应用的开始页和设置里「让 Agent 来配置」给出的那段话、说明、状态、接入 Agent 并通过检查、给数字员工绑定 Agent、管家的模型；凭据不出现在输出里，没有本机令牌的命令被拒"""
    with ctx.private("cli") as p:
        def janus(*args, stdin=None, env=None, home=None):
            """`janus <args>` as the person's agent runs it: the server's own program, this Janus home."""
            e = dict(os.environ, JANUS_HOME=home or p.home, JANUS_ADDR=p.addr, **(env or {}))
            r = subprocess.run([p.server_bin, *args], input=stdin, capture_output=True, text=True, env=e, timeout=300)
            try:
                out = json.loads(r.stdout)
            except ValueError:
                out = r.stdout
            return r.returncode, out, r.stdout + r.stderr

        # Where the person learns of it: the line the app copies names this server's command.
        line = p.api("GET", "/api/setup?lang=zh")["byAgent"]["prompt"]
        c(system.WINDOWS or p.server_bin in line, f"服务端给出要复制的那段话，带着 janus 命令的路径：{line}")
        if p.app:
            for place in ("home", "settings"):
                p.app.do("open start" if place == "home" else "open settings:agents")
                st = p.app.do(f"agent-setup {place}", f"shot cli-agent-setup-{place}")
                c(st["agentSetup"] == {"open": place, "prompt": line} and drawn(p.app.picture(f"cli-agent-setup-{place}")),
                  f"「让 Agent 来配置」在{'开始页' if place == 'home' else '设置 › Agent'}打开，显示的就是这段话，截在 cli-agent-setup-{place}.png")
            p.app.do("agent-setup")

        code, guide, _ = janus("guide")
        c(code == 0 and guide.startswith("# 用命令行配置 Janus") and "用户确认之前不要改任何设置" in guide,
          "janus guide 给出说明，按应用的语言，要求先出方案、用户确认后再改")
        pasted = system.in_every_shell(line.split("`")[1], dict(os.environ, JANUS_HOME=p.home, JANUS_ADDR=p.addr))
        c(all(said.strip() == guide.strip() for said in pasted.values()),
          f"那条命令照原样粘贴，在每种终端里都给出同一份说明（{ {shell: said[:60] for shell, said in pasted.items()} }）")
        kinds = [k["id"] for k in p.api("GET", "/api/setup-status")["kinds"]]
        c(len(kinds) == 6 and all(f"`{k}`：" in guide for k in kinds) and f"<{'|'.join(kinds)}>" in guide,
          f"说明写了每种 Agent 能用的登录方式：{'、'.join(kinds)}")
        code, status, _ = janus("status")
        left = " / ".join(status["left"])
        c(code == 0 and "还没有通过检查的 Agent" in left and "管家还没有配模型" in left and "招聘顾问" in left,
          f"janus status 列出还差的事：{left[:160]}")

        # Two agents, their credentials from a variable and from stdin, each checked before it returns.
        fake = Fake(p.path("cli", "fake"))
        code, codex, said = janus("agent", "add", "codex", "--id", "cli-codex", "--auth", "apikey", "--api-key-env", "CLI_KEY",
                                  "--env-stdin", stdin=f"FAKE_DIR={fake.dir}\n", env={"CLI_KEY": KEY})
        c(code == 0 and codex["phase"] == "ok", f"janus agent add 保存 Codex 并等到检查通过（{code}，{said[-200:] if code else codex['phase']}）")
        c(KEY not in said, "命令的输出里没有 API Key")
        claude_env = f"FAKE_DIR={fake.dir}\nexport ANTHROPIC_BASE_URL=https://gateway.example.com\nexport ANTHROPIC_AUTH_TOKEN={TOKEN}\n"
        code, claude, said = janus("agent", "add", "claude", "--id", "cli-claude", "--auth", "apikey", "--env-stdin", stdin=claude_env)
        c(code == 0 and claude["phase"] == "ok" and TOKEN not in said and "ANTHROPIC_AUTH_TOKEN" in claude["envText"],
          "Claude Code 的自定义 API 从标准输入读环境变量，检查通过，输出里只有令牌的名字")
        c(bool(claude["permissions"]) and claude["canLead"], f"检查通过后列出权限选项，Claude Code 能当负责人：{[x['id'] for x in claude['permissions']]}")
        c(p.api("GET", "/api/agents/cli-claude/env")["env"]["ANTHROPIC_AUTH_TOKEN"] == TOKEN,
          "令牌存进了 Janus，应用的编辑器读得到")

        # The default digital employees on them: the lead and the recruiter.
        permission = claude["permissions"][0]
        allowed = permission["options"][-1]["value"]
        bind = ["--control", f"{permission['id']}={allowed}"]
        code, lead, said = janus("employee", "bind", "zhang-yiming", "--agent", "cli-claude", "--lead", *bind)
        c(code == 0 and lead["agent"] == "cli-claude" and lead["lead"] and lead["session"].get(permission["id"]) == allowed
          and not lead["unavailable"], f"janus employee bind 把负责人绑到 Claude Code，权限是 {allowed}（{said[-160:] if code else lead['setupLine']}）")
        code, recruiter, said = janus("employee", "bind", "recruiter", "--agent", "cli-codex")
        c(code == 0 and recruiter["agent"] == "cli-codex", "招聘顾问绑到 Codex")
        code, _, said = janus("employee", "bind", "nobody", "--agent", "cli-codex")
        c(code == 1 and "没有数字员工「nobody」" in said, "没有的数字员工说清楚，退出码 1")

        # The steward's model, its key piped in; only the person consents.
        code, shown, said = janus("steward", "set", "--api", "anthropic", "--base-url", "https://api.example.com",
                                  "--model", "claude-x", "--api-key-stdin", stdin=STEWARD_KEY + "\n")
        c(code == 0 and shown["steward"]["keySet"] and shown["steward"]["step"] == "consent" and STEWARD_KEY not in said,
          "janus steward set 保存管家的模型和密钥，同意留给用户")
        c(any("隐私说明" in x for x in shown["left"]), "还差的事里写着请用户在应用里同意")

        code, status, said = janus("status")
        left = " / ".join(status["left"])
        c("还没有通过检查的 Agent" not in left and "张一鸣" not in left and "招聘顾问" not in left
          and "还没有能当负责人" not in left, f"配好之后 status 不再列出这几项：{left[:200]}")
        c(all(s not in said for s in (KEY, TOKEN, STEWARD_KEY)), "status 里没有任何凭据的值")

        # A command without this Janus home's local token: what an agent in Janus would run in its
        # own home, where there is no ~/.janus.
        code, _, said = janus("status", home=p.path("cli", "agent-home"))
        c(code == 1 and "本机令牌" in said, f"在没有本机令牌的 Janus home 里运行，命令说明原因（{said.strip()[:80]}）")
        code, _, said = janus("agent", "add", "codex")
        c(code == 2 and "--auth" in said, "命令写错时说明用法，退出码 2")
        code, _, said = janus("agent", "add", "--auth", "apikey")
        c(code == 2 and all(k in said.splitlines()[0] for k in kinds), f"没写是哪种 Agent 时列出全部：{said.splitlines()[0]}")

        # A ChatGPT sign-in: the command starts it and comes back with its link, or with how it
        # ended. The stand-in's is told nothing to do (no FAKE_DIR), so here it ends at once and says so.
        code, _, said = janus("agent", "add", "codex", "--id", "cli-gpt", "--auth", "chatgpt", "--no-check")
        c(code == 0, f"用 ChatGPT 登录的 Codex 先保存不检查（{said.strip()[-120:]}）")
        code, gpt, said = janus("agent", "login", "cli-gpt")
        c(code == 0 and gpt["login"] and gpt["login"]["state"] != "running",
          f"janus agent login 在给出链接或登录结束时返回（{gpt['login'] if code == 0 else said.strip()[-120:]}）")
        code, _, said = janus("agent", "login", "cli-codex")
        c(code == 1 and "不需要登录" in said, "不用账号登录的 Agent，login 说明原因")
        # Antigravity's account is the whole Mac's: without `--confirmed` nothing starts.
        code, _, said = janus("agent", "add", "antigravity", "--id", "cli-agy", "--auth", "account", "--no-check")
        c(code == 0, f"用 Google 账号登录的 Antigravity 先保存不检查（{said.strip()[-120:]}）")
        code, _, said = janus("agent", "login", "cli-agy")
        c(code == 1 and "所有 Antigravity Agent 一起变" in said and "确认" in said,
          f"全机共用的账号，没有 --confirmed 时 login 说明会改变什么（{said.strip()[:120]}）")
