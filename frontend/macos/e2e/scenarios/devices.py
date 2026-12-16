"""Pairing a browser or a phone, and phone access over the local network
(docs/operations/20261206-security_network.md#paired_devices)."""

import socket
from urllib.parse import quote

from app import drawn
from lib import ApiError, http, wait
from scenarios import scenario


def browser(ctx, method, path, body=None, cookie=None, addr=None, **kw):
    """A request as a page Janus served makes it: with its `Origin` and `Sec-Fetch-Site`, and the
    device cookie once it has one."""
    addr = addr or ctx.addr
    headers = {"Origin": f"http://{addr}", "Sec-Fetch-Site": "same-origin"}
    if cookie:
        headers["Cookie"] = f"janus_device={cookie}"
    return http(addr, method, path, body, headers=headers, local=False, **kw)


def refused(fn):
    try:
        fn()
    except ApiError as e:
        return e.code
    return 200


def answers(addr):
    """Something takes connections at `addr` (`[host]:port`)."""
    host, port = addr.rsplit(":", 1)
    try:
        socket.create_connection((host.strip("[]"), int(port)), timeout=2).close()
        return True
    except OSError:
        return False


@scenario("devices")
def devices(ctx, c):
    """手机访问：本机应用取配对码，浏览器带配对码配对后拿到设备 cookie，之后带 cookie 读收件箱、和本机应用读到的一样，读不到管家；没有 cookie、伪造的 cookie 都被拒；配对码只能用一次；应用的「设置 › 手机访问」列出配对的设备；打开手机访问后服务在局域网地址上也监听，那里同样要 cookie，自称本机的请求也不放行；取消配对后 cookie 立即失效；关掉后局域网上不再监听"""
    port = int(ctx.addr.rsplit(":", 1)[1])
    pairing = ctx.api("POST", "/api/devices/pairing")
    code = pairing["code"]
    c(len(code) == 10 and pairing["urls"][-1] == f"http://127.0.0.1:{port}/pair/{code}" and pairing["expiresAt"] > 0,
      f"本机应用取到配对码和链接（{pairing['urls'][-1]}）")
    c(refused(lambda: browser(ctx, "POST", "/api/devices/pairing")) == 401, "浏览器不能自己取配对码")
    c(refused(lambda: browser(ctx, "GET", "/api/inbox")) == 401, "没有配对的浏览器读不到收件箱（401）")
    c(refused(lambda: browser(ctx, "GET", "/api/inbox", cookie="0" * 64)) == 401, "伪造的 cookie 被拒")

    status, body, headers = browser(ctx, "POST", "/api/devices/claim", {"code": code, "name": "e2e 手机"}, raw=True)
    cookie = {k.lower(): v for k, v in headers.items()}.get("set-cookie", "")
    token = cookie.split(";")[0].split("=", 1)[1] if cookie.startswith("janus_device=") else ""
    c(status == 200 and token and "HttpOnly" in cookie and "SameSite=Strict" in cookie,
      f"浏览器用配对码配对，拿到 HttpOnly、SameSite=Strict 的设备 cookie（{cookie.split(';', 1)[-1].strip()}）")
    c(refused(lambda: browser(ctx, "POST", "/api/devices/claim", {"code": code, "name": "又一次"})) == 401, "同一个配对码不能再用")
    me = browser(ctx, "GET", "/api/devices/me", cookie=token)
    c(me["name"] == "e2e 手机", "带 cookie 的浏览器知道自己是哪台设备")
    # Other scenarios share the service and add to the inbox between two reads: compare reads
    # that saw the same moment, the local one before and after the browser's agreeing.
    def same_inbox():
        before = ctx.api("GET", "/api/inbox")
        mine = browser(ctx, "GET", "/api/inbox", cookie=token)
        after = ctx.api("GET", "/api/inbox")
        return len(before["pending"]) == len(after["pending"]) and mine.keys() == after.keys() and len(mine["pending"]) == len(after["pending"])
    c(bool(wait(same_inbox, "浏览器和本机读到同一时刻的收件箱", timeout=10)), "带 cookie 的浏览器读到的收件箱和本机应用读到的一样")
    ctx.api("POST", "/api/setup/agents", {"id": "devices-claude", "kind": "claude", "name": "devices claude",
                                                 "auth": "apikey", "envText": "export ANTHROPIC_AUTH_TOKEN=devices-secret"})
    env = "/api/agents/devices-claude/env"
    theirs = browser(ctx, "GET", env, cookie=token)
    c(theirs == ctx.api("GET", env) and theirs["env"].get("ANTHROPIC_AUTH_TOKEN") == "devices-secret",
      "配对的浏览器在 Agent 编辑器里读到的环境变量和本机应用的一样，令牌也在")
    c(refused(lambda: browser(ctx, "GET", env)) == 401, "没有配对的浏览器读不到 Agent 的环境变量")
    c(refused(lambda: browser(ctx, "GET", "/api/host-env", cookie=token)) == 403, "本机环境只给本机应用，配对的浏览器也读不到")
    paths = ("/api/steward", f"/api/steward/wiki/page?name={quote('我')}")
    steward = [refused(lambda p=p: browser(ctx, "GET", p, cookie=token)) for p in paths]
    mine = [refused(lambda p=p: ctx.api("GET", p)) for p in paths[:1]]
    c(steward == [403, 403] and mine == [200], f"管家只给本机应用：本机应用读得到，配对的浏览器读不到管家和它的 Wiki（{steward}）")
    # A program on this Mac without the local token (an agent's curl) is not the app.
    bare = [refused(lambda p=p: http(ctx.addr, "GET", p, local=False)) for p in ("/api/setup", "/api/steward", "/api/host-env")]
    wrong = refused(lambda: http(ctx.addr, "GET", "/api/setup", local=False, headers={"Authorization": "Bearer " + "0" * 64}))
    c(bare == [401, 401, 401] and wrong == 401, f"本机程序不带本机令牌或带错的，读不到设置、管家和本机环境（{bare}，{wrong}）")
    c(refused(lambda: http(ctx.addr, "POST", "/api/inbox/marks", {"key": "x/y"},
                           headers={"Origin": "https://evil.example", "Cookie": f"janus_device={token}"})) == 403,
      "别的网站借浏览器的 cookie 发来的修改被拒")

    if ctx.app:
        st = ctx.app.until(lambda s: any(d["name"] == "e2e 手机" for d in s.get("devices") or []),
                           "应用的手机访问页列出配对的设备", "open settings:phoneAccess", "shot devices-paired")
        c(st["phoneAccess"]["enabled"] is False and st["phoneAccess"]["listening"] is False, "手机访问默认关")
        c(drawn(ctx.app.picture("devices-paired")), "应用：手机访问页画出来了（devices-paired.png）")

    on = ctx.api("PUT", "/api/phone-access", {"enabled": True})
    c(on["enabled"] and on["listening"] and on["urls"][-1] == f"http://127.0.0.1:{port}", f"打开手机访问，服务在局域网上监听（{on['urls']}）")
    nets = [link["network"] for link in on["links"]]
    c(nets[-1] == "local" and all(n in ("tailscale", "lan") for n in nets[:-1]) and nets[:-1] == sorted(nets[:-1], key=lambda n: n != "tailscale"),
      f"链接标明网络，tailnet 的在前，本机的最后（{nets}）")
    paired_on = ctx.api("POST", "/api/devices/pairing")
    c([link["network"] for link in paired_on["links"]] == nets and all(link["url"].endswith(f"/pair/{paired_on['code']}") for link in paired_on["links"]),
      "配对链接覆盖同样的网络")
    c(refused(lambda: browser(ctx, "PUT", "/api/phone-access", {"enabled": False}, cookie=token)) == 403, "配对的设备不能拨开关")
    # The server under test listens for phones on [::1] (`JANUS_LAN_HOST`, set by `lib.Server`):
    # on every interface, each new build would wait on the macOS firewall's question. What arrives
    # there goes through the network's rules, as a phone's request does.
    net = f"[::1]:{port}"
    code_lan = refused(lambda: http(net, "GET", "/api/inbox", headers={"Host": f"127.0.0.1:{port}"}, timeout=5))
    c(code_lan == 401, f"网络一侧自称本机的请求也要 cookie（{net}，{code_lan}）")
    got = browser(ctx, "GET", "/api/inbox", cookie=token, addr=net, timeout=5)
    c("pending" in got, "手机带 cookie 从网络一侧读到收件箱")
    if ctx.app:
        st = ctx.app.until(lambda s: (s.get("phoneAccess") or {}).get("listening") is True,
                           "应用的手机访问页跟着打开，显示配对二维码", "open settings:phoneAccess", "shot devices-lan")
        c(drawn(ctx.app.picture("devices-lan")), "应用：打开手机访问后的二维码画出来了（devices-lan.png）")

    ctx.api("DELETE", f"/api/devices/{me['id']}")
    c(refused(lambda: browser(ctx, "GET", "/api/inbox", cookie=token)) == 401
      and refused(lambda: browser(ctx, "GET", env, cookie=token)) == 401, "取消配对后 cookie 立即失效，也读不到凭据")
    off = ctx.api("PUT", "/api/phone-access", {"enabled": False})
    c(not off["enabled"] and not off["listening"], "关掉手机访问")
    c(wait(lambda: not answers(net), "网络一侧不再监听", 5), "关掉后网络一侧不再接受连接")
    if ctx.app:
        ctx.app.until(lambda s: not any(d["name"] == "e2e 手机" for d in s.get("devices") or []) and not (s.get("phoneAccess") or {}).get("enabled"),
                      "应用的手机访问页跟着变：设备没了，开关关了", "open settings:phoneAccess")
        c(True, "应用跟着全局事件流的 devices 通知更新")
