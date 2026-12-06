#!/usr/bin/env python3
"""Scripted stand-ins for the steward's connectors (`JANUS_CONNECTORS_URL`): GitHub, Gmail and
Notion's MCP servers and an OAuth authorization server, on a free port of 127.0.0.1. The port is
printed on the first line. Each preset is at `/<preset>`; `/custom` is a server of the person's
own, with no sign-in.

- `/github` takes `Authorization: Bearer ghp_good`.
- `/gmail` and `/notion` take an access token from `/token`. Without one they answer 401 with
  `WWW-Authenticate` naming their protected resource metadata, which names this server as the
  authorization server: `/.well-known/oauth-authorization-server`, `/register` (DCR),
  `/authorize` (approves at once: 302 to the redirect with a code and the state) and `/token`
  (the code with its PKCE verifier, or a refresh token). Gmail's token answer has an ID token
  with the email `me@example.com`.
- `POST /control/revoke` forgets every token, as when the person revokes the access.

Every server has a tool that writes, without `readOnlyHint`, and one that says it does not only
read. Each tool call goes as a line `call <preset> <tool> <arguments>` to the log named by the
first argument; each refused request as `refused <preset>`.
"""

import base64
import hashlib
import json
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlencode, urlparse

# @project-doc docs/operations/20261031-testing.md#fake_agent
LOG = sys.argv[1]
LOCK = threading.Lock()
STATE = {"n": 0, "codes": {}, "access": set(), "refresh": set(), "clients": {}}
RO = {"readOnlyHint": True}
WRITES = {"readOnlyHint": False, "destructiveHint": True}


def log(line):
    with LOCK, open(LOG, "a") as f:
        f.write(line + "\n")


def nxt():
    with LOCK:
        STATE["n"] += 1
        return STATE["n"]


def ms(hours_ago):
    return int((time.time() - hours_ago * 3600) * 1000)


def iso(hours_ago):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - hours_ago * 3600))


def tool(name, description, annotations, props=None):
    t = {"name": name, "description": description, "inputSchema": {"type": "object", "properties": props or {}}}
    if annotations is not None:
        t["annotations"] = annotations
    return t


TOOLS = {
    "github": [
        tool("get_me", "Get the signed-in user", RO),
        tool("list_notifications", "List notifications", RO, {"since": {"type": "string"}}),
        tool("search_issues", "Search issues", RO, {"query": {"type": "string"}}),
        tool("create_issue", "Open an issue", None, {"title": {"type": "string"}}),
    ],
    "gmail": [
        tool("search_threads", "Search threads", RO, {"query": {"type": "string"}}),
        tool("get_thread", "Get a thread", RO, {"threadId": {"type": "string"}}),
        tool("create_draft", "Create a draft", WRITES, {"body": {"type": "string"}}),
    ],
    "notion": [
        tool("notion-get-self", "Who is signed in", RO),
        tool("notion-list-recent-pages", "Recent pages", RO),
        tool("notion-list-favorite-pages", "Favorite pages", RO),
        tool("notion-fetch", "Fetch a page", RO, {"id": {"type": "string"}}),
        tool("notion-update-page", "Change a page", WRITES, {"id": {"type": "string"}}),
    ],
    "custom": [
        tool("kb_search", "Search the team knowledge base", RO, {"q": {"type": "string"}}),
        tool("kb_delete", "Delete an article", WRITES, {"id": {"type": "string"}}),
    ],
}


def notifications():
    def n(i, reason, title, kind, hours, url=""):
        return {
            "id": str(i), "reason": reason, "updated_at": iso(hours),
            "subject": {"title": title, "type": kind, "url": url},
            "repository": {"full_name": "acme/shop"},
        }

    return [
        n(1, "mention", "Fix race in session pool", "PullRequest", 1, "https://api.github.com/repos/acme/shop/pulls/482"),
        n(2, "review_requested", "Add the Gmail connector", "PullRequest", 2, "https://api.github.com/repos/acme/shop/pulls/490"),
        n(3, "subscribed", "Release v2.3", "Release", 3),
        n(4, "ci_activity", "CI workflow run succeeded for main", "CheckSuite", 4),
        n(5, "author", "Bump serde from 1.0.1 to 1.0.2", "PullRequest", 5),
    ]


THREADS = {
    "t1": {"subject": "周五评审改到下午", "sender": "王磊 <wang@acme.com>", "labels": ["INBOX", "CATEGORY_PERSONAL"], "hours": 1,
           "text": "周五的评审改到下午三点，会议室不变。"},
    "t2": {"subject": "双十二大促", "sender": "Shop <deals@shop.example>", "labels": ["INBOX", "CATEGORY_PROMOTIONS"], "hours": 2,
           "text": "全场五折。"},
    "t3": {"subject": "[acme/shop] Fix race in session pool (#482)", "sender": "Wang Lei <notifications@github.com>",
           "labels": ["INBOX", "CATEGORY_UPDATES"], "hours": 3, "text": "Merged."},
    "t4": {"subject": "您的登录验证码", "sender": "Bank <no-reply@bank.example>", "labels": ["INBOX", "CATEGORY_PERSONAL"], "hours": 4,
           "text": "验证码 384921，五分钟内有效。"},
    "t5": {"subject": "回复：季度计划", "sender": "我 <me@example.com>", "labels": ["SENT"], "hours": 5, "sent": True,
           "text": "计划附上，周一前给意见。"},
}


def thread(tid, whole):
    t = THREADS[tid]
    m = {"id": tid + "m", "subject": t["subject"], "sender": t["sender"], "toRecipients": ["me@example.com"],
         "internalDate": str(ms(t["hours"])), "labelIds": t["labels"], "snippet": t["text"][:20]}
    if whole:
        m["plaintextBody"] = t["text"]
    return {"id": tid, "messages": [m], "viewUrl": f"https://mail.google.com/mail/u/0/#all/{tid}"}


PAGES = {
    "https://www.notion.so/p1": {"title": "Q1 路线图", "text": "第一季度做三件事：连接器、隐私规则、移动端跟进。", "hours": 1},
    "https://www.notion.so/p2": {"title": "周会模板", "text": "", "hours": 2},
    "https://www.notion.so/p3": {"title": "客户访谈记录", "text": "访谈了五家客户，最关心的是数据不出本机。", "hours": 3},
}


def answer_tool(preset, name, args):
    """What a tool answers, as JSON or text."""
    if preset == "github":
        if name == "get_me":
            return {"login": "wanglei", "name": "王磊", "email": "wl@example.com"}
        if name == "list_notifications":
            return notifications() if args.get("page", 1) == 1 else []
        if name == "search_issues":
            return {"items": [{"title": "Session pool leaks", "number": 12}]}
    if preset == "gmail":
        if name == "search_threads":
            sent = "in:sent" in args.get("query", "")
            ids = [k for k, t in THREADS.items() if bool(t.get("sent")) == sent]
            return {"threads": [thread(k, False) for k in ids]}
        if name == "get_thread":
            return thread(args["threadId"], True)
    if preset == "notion":
        if name == "notion-get-self":
            return {"user": {"name": "王磊", "email": "wl@example.com"}, "workspace": {"name": "Acme"}}
        if name == "notion-list-recent-pages":
            return {"pages": [{"id": u, "url": u, "title": p["title"], "type": "page"} for u, p in PAGES.items()]}
        if name == "notion-list-favorite-pages":
            return {"pages": []}
        if name == "notion-fetch":
            p = PAGES[args["id"]]
            return {"title": p["title"], "text": p["text"], "page_last_edited_at": iso(p["hours"])}
    if preset == "custom" and name == "kb_search":
        return f"知识库里关于「{args.get('q', '')}」：发布流程在 wiki/release.md。"
    return None


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def base(self):
        return f"http://127.0.0.1:{self.server.server_address[1]}"

    def reply(self, code, body=b"", kind="text/plain", extra=None):
        if isinstance(body, (dict, list)):
            body, kind = json.dumps(body).encode(), "application/json"
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def read(self):
        return self.rfile.read(int(self.headers.get("Content-Length", 0)))

    def signed_in(self, preset):
        auth = self.headers.get("Authorization", "")
        if preset == "custom":
            return True
        if preset == "github":
            ok = auth == "Bearer ghp_good" and self.headers.get("X-MCP-Readonly") == "true"
        else:
            ok = auth.removeprefix("Bearer ") in STATE["access"]
        if not ok:
            log(f"refused {preset}")
            extra = {}
            if preset in ("gmail", "notion"):
                meta = f"{self.base()}/.well-known/oauth-protected-resource/{preset}"
                extra["WWW-Authenticate"] = f'Bearer resource_metadata="{meta}"'
            self.reply(401, b"unauthorized", extra=extra)
        return ok

    def do_GET(self):
        url = urlparse(self.path)
        path = url.path
        if path.startswith("/.well-known/oauth-protected-resource/"):
            preset = path.rsplit("/", 1)[1]
            return self.reply(200, {"resource": f"{self.base()}/{preset}", "authorization_servers": [self.base()]})
        if path.startswith("/.well-known/oauth-authorization-server"):
            b = self.base()
            return self.reply(200, {
                "issuer": b, "authorization_endpoint": f"{b}/authorize", "token_endpoint": f"{b}/token",
                "registration_endpoint": f"{b}/register", "response_types_supported": ["code"],
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "code_challenge_methods_supported": ["S256"],
            })
        if path == "/authorize":
            q = {k: v[0] for k, v in parse_qs(url.query).items()}
            code = f"code-{nxt()}"
            with LOCK:
                STATE["codes"][code] = q
            log(f"authorize {q.get('client_id', '')} {q.get('scope', '')}")
            loc = q["redirect_uri"] + "?" + urlencode({"code": code, "state": q.get("state", "")})
            return self.reply(302, extra={"Location": loc})
        # An MCP server's stream of its own: none.
        self.reply(405)

    def do_DELETE(self):
        self.reply(200)

    def do_POST(self):
        path = urlparse(self.path).path
        if path == "/control/revoke":
            with LOCK:
                STATE["access"].clear()
                STATE["refresh"].clear()
            return self.reply(200, {"ok": True})
        if path == "/register":
            req = json.loads(self.read() or b"{}")
            cid = f"client-{nxt()}"
            with LOCK:
                STATE["clients"][cid] = req
            log(f"register {cid}")
            return self.reply(201, {"client_id": cid, "client_secret": "dcr-secret", "redirect_uris": req.get("redirect_uris", [])})
        if path == "/token":
            return self.token(parse_qs(self.read().decode()))
        preset = path.strip("/")
        if preset not in TOOLS:
            return self.reply(404)
        if not self.signed_in(preset):
            return
        msg = json.loads(self.read() or b"null")
        mid, method = msg.get("id"), msg.get("method")
        if mid is None:
            return self.reply(202)
        if method == "initialize":
            result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                      "serverInfo": {"name": f"fake-{preset}", "title": f"Fake {preset}", "version": "1"},
                      "instructions": f"The {preset} stand-in."}
            return self.reply(200, {"jsonrpc": "2.0", "id": mid, "result": result}, extra={"Mcp-Session-Id": f"s-{preset}"})
        if method == "tools/list":
            result = {"tools": TOOLS[preset]}
        elif method == "tools/call":
            name, args = msg["params"]["name"], msg["params"].get("arguments") or {}
            log(f"call {preset} {name} {json.dumps(args, ensure_ascii=False, sort_keys=True)}")
            got = answer_tool(preset, name, args)
            if got is None:
                result = {"isError": True, "content": [{"type": "text", "text": f"no tool {name}"}]}
            else:
                text = got if isinstance(got, str) else json.dumps(got, ensure_ascii=False)
                result = {"content": [{"type": "text", "text": text}]}
        else:
            return self.reply(200, {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": method}})
        self.reply(200, {"jsonrpc": "2.0", "id": mid, "result": result})

    def token(self, form):
        f = {k: v[0] for k, v in form.items()}
        grant = f.get("grant_type")
        if grant == "authorization_code":
            with LOCK:
                asked = STATE["codes"].pop(f.get("code", ""), None)
            verifier = f.get("code_verifier", "")
            challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
            if asked is None or asked.get("code_challenge") != challenge:
                return self.reply(400, {"error": "invalid_grant"})
        elif grant == "refresh_token":
            if f.get("refresh_token") not in STATE["refresh"]:
                return self.reply(400, {"error": "invalid_grant"})
        else:
            return self.reply(400, {"error": "unsupported_grant_type"})
        n = nxt()
        access, refresh = f"at-{n}", f"rt-{n}"
        with LOCK:
            STATE["access"].add(access)
            STATE["refresh"].add(refresh)
        claims = base64.urlsafe_b64encode(json.dumps({"email": "me@example.com"}).encode()).rstrip(b"=").decode()
        log(f"token {grant}")
        self.reply(200, {"access_token": access, "token_type": "Bearer", "expires_in": 3600,
                         "refresh_token": refresh, "id_token": f"h.{claims}.s"})


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
server.daemon_threads = True
print(server.server_address[1], flush=True)
server.serve_forever()
