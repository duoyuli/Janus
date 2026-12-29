#!/usr/bin/env python3
"""Scripted stand-ins for the steward's connectors: GitHub and Notion's MCP servers and an OAuth
authorization server (`JANUS_CONNECTORS_URL`), and Gmail's IMAP server (`JANUS_MAIL_URL`), on
free ports of 127.0.0.1. The first line printed is the HTTP port and the IMAP port. Each MCP
preset is at `/<preset>`; `/custom` is a server of the person's own, with no sign-in.

- `/github` and `/notion` take an access token from `/token`. Without one they answer 401 with
  `WWW-Authenticate` naming their protected resource metadata, which names this server as the
  authorization server: `/.well-known/oauth-authorization-server`, `/register` (DCR),
  `/authorize` (approves at once: 302 to the redirect with a code and the state) and `/token`
  (the code with its PKCE verifier, or a refresh token). `/github` also wants `X-MCP-Readonly`.
- The IMAP server takes `me@example.com` with the app password `abcdefghijklmnop`; it lets the
  mail be looked at only (`EXAMINE`, `UID SEARCH X-GM-RAW`, `UID FETCH`), and answers any other
  command `BAD`, logged as `imap refused <command>`.
- `POST /control/revoke` forgets every token and the app password, as when the person revokes the
  access.
- `POST /control/down` with `{"down": true}` makes every MCP server answer 503 until it is posted
  again with `false`; signing in and tokens go on working.

Every MCP server has a tool that writes, without `readOnlyHint`, and one that says it does not
only read. Each tool call goes as a line `call <preset> <tool> <arguments>` to the log named by
the first argument; each refused request as `refused <preset>`; what the mail server is asked as
`imap <command> <uids or query>`.
"""

import base64
import hashlib
import json
import re
import socketserver
import sys
import threading
import time
from email.header import Header
from email.utils import format_datetime, formataddr
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler
from urllib.parse import parse_qs, urlencode, urlparse

sys.dont_write_bytecode = True
from local_http import LocalServer  # noqa: E402

LOG = sys.argv[1]
LOCK = threading.Lock()
STATE = {"n": 0, "codes": {}, "access": set(), "refresh": set(), "clients": {}, "password": "abcdefghijklmnop",
         "down": False}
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
            "id": str(8_100_000_000 + i), "reason": reason, "updated_at": iso(hours),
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
    if preset == "notion":
        if name == "notion-get-self":
            return {"user": {"name": "王磊", "email": "wl@example.com"}, "workspace": {"name": "Acme"}}
        if name == "notion-list-recent-pages":
            return {"pages": [{"id": u, "url": u, "title": p["title"], "type": "page"} for u, p in PAGES.items()]}
        if name == "notion-list-favorite-pages":
            return {"pages": []}
        if name == "notion-fetch":
            p = PAGES[args["id"]]
            return {"url": args["id"], "title": p["title"], "text": p["text"], "page_last_edited_at": iso(p["hours"])}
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
        ok = auth.removeprefix("Bearer ") in STATE["access"]
        if preset == "github":
            ok = ok and self.headers.get("X-MCP-Readonly") == "true"
        if not ok:
            log(f"refused {preset}")
            meta = f"{self.base()}/.well-known/oauth-protected-resource/{preset}"
            self.reply(401, b"unauthorized", extra={"WWW-Authenticate": f'Bearer resource_metadata="{meta}"'})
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
                STATE["password"] = None
            return self.reply(200, {"ok": True})
        if path == "/control/down":
            with LOCK:
                STATE["down"] = bool(json.loads(self.read() or b"{}").get("down"))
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
        # Read whatever the answer: what is left of it would be taken for the connection's next request.
        body = self.read()
        preset = path.strip("/")
        if preset not in TOOLS:
            return self.reply(404)
        if STATE["down"]:
            return self.reply(503, b"down")
        if not self.signed_in(preset):
            return
        msg = json.loads(body or b"null")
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
        log(f"token {grant} {f.get('client_id', '')} secret={'yes' if f.get('client_secret') else 'no'}")
        self.reply(200, {"access_token": access, "token_type": "Bearer", "expires_in": 3600, "refresh_token": refresh})


def mail(uid, hours, sender, subject, text, kind, reply_to=None):
    """One message: its UID, when, from whom, and where it lies (an inbox category, or `sent`)."""
    when = datetime.fromtimestamp(time.time() - hours * 3600, timezone.utc)
    name, addr = sender
    head = [
        f"Message-ID: <m{uid}@example.com>",
        f"Date: {format_datetime(when)}",
        f"From: {formataddr((str(Header(name, 'utf-8')), addr)) if name else addr}",
        "To: me@example.com",
        f"Subject: {Header(subject, 'utf-8').encode()}",
        "MIME-Version: 1.0",
        "Content-Type: text/plain; charset=utf-8",
        "Content-Transfer-Encoding: 8bit",
    ]
    if reply_to:
        head += [f"In-Reply-To: <m{reply_to}@example.com>", f"References: <m{reply_to}@example.com>"]
    header = ("\r\n".join(head) + "\r\n\r\n").encode()
    return {"uid": uid, "when": when, "kind": kind, "header": header, "raw": header + text.encode() + b"\r\n"}


MAIL = [
    mail(1, 6, ("王磊", "wang@acme.com"), "周五评审改到下午", "周五的评审改到下午三点，会议室不变。", "primary"),
    mail(2, 2, ("Shop", "deals@shop.example"), "双十二大促", "全场五折。", "promotions"),
    mail(3, 3, ("Wang Lei", "notifications@github.com"), "[acme/shop] Fix race in session pool (#482)", "Merged.", "updates"),
    mail(5, 5, ("我", "me@example.com"), "回复：季度计划", "计划附上，周一前给意见。", "sent"),
    mail(6, 1, ("我", "me@example.com"), "Re: 周五评审改到下午", "好的，三点见。", "sent", reply_to=1),
]


def imap_date(when):
    return when.strftime('"%d-%b-%Y %H:%M:%S +0000"')


class Imap(socketserver.StreamRequestHandler):
    """The commands Janus's mail tools send, as Gmail answers them."""

    def send(self, line):
        self.wfile.write(line if isinstance(line, bytes) else (line + "\r\n").encode())

    def handle(self):
        self.send("* OK [CAPABILITY IMAP4rev1 X-GM-EXT-1] fake Gmail ready")
        while True:
            raw = self.rfile.readline()
            if not raw:
                return
            line = raw.decode().rstrip("\r\n")
            tag, _, rest = line.partition(" ")
            cmd = rest.split(" ", 1)[0].upper()
            words = rest.split(" ")
            if cmd == "CAPABILITY":
                self.send("* CAPABILITY IMAP4rev1 X-GM-EXT-1")
                self.send(f"{tag} OK done")
            elif cmd == "LOGIN":
                user, password = re.findall(r'"((?:[^"\\]|\\.)*)"', rest)[:2]
                ok = user == "me@example.com" and password == STATE["password"]
                log(f"imap login {'ok' if ok else 'refused'}")
                self.send(f"{tag} OK LOGIN completed" if ok else f"{tag} NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)")
            elif cmd == "LIST":
                self.send('* LIST (\\HasNoChildren) "/" "INBOX"')
                self.send('* LIST (\\All \\HasNoChildren) "/" "[Gmail]/All Mail"')
                self.send('* LIST (\\HasNoChildren \\Sent) "/" "[Gmail]/Sent Mail"')
                self.send(f"{tag} OK LIST completed")
            elif cmd == "EXAMINE":
                log(f"imap examine {rest.split(' ', 1)[1]}")
                self.send("* FLAGS (\\Answered \\Flagged \\Draft \\Deleted \\Seen)")
                self.send(f"* {len(MAIL)} EXISTS")
                self.send("* OK [UIDVALIDITY 1] UIDs valid")
                self.send(f"{tag} OK [READ-ONLY] EXAMINE completed")
            elif cmd == "UID" and words[1].upper() == "SEARCH":
                # The words of Gmail's search this server knows: `in:sent`, `category:<name>`,
                # `after:<seconds>` and `newer_than:<n>d`; any other word is let through.
                query = re.search(r'X-GM-RAW "([^"]*)"', rest).group(1)
                after = re.search(r"after:(\d+)", query)
                newer = re.search(r"newer_than:(\d+)d", query)
                since = int(after.group(1)) if after else time.time() - int(newer.group(1)) * 86400 if newer else 0
                kind = re.search(r"category:(\w+)", query)
                want = "sent" if "in:sent" in query else kind.group(1) if kind else None
                uids = [m["uid"] for m in MAIL if want in (None, m["kind"]) and m["when"].timestamp() > since]
                log(f"imap search {query}")
                self.send("* SEARCH" + "".join(f" {u}" for u in uids))
                self.send(f"{tag} OK SEARCH completed")
            elif cmd == "UID" and words[1].upper() == "FETCH":
                uids = [int(u) for u in words[2].split(",")]
                whole = "BODY.PEEK[]" in rest
                log(f"imap fetch {'body' if whole else 'header'} {','.join(map(str, sorted(uids)))}")
                for m in MAIL:
                    if m["uid"] not in uids:
                        continue
                    if whole:
                        part, data = "BODY[]<0>", m["raw"]
                    else:
                        part, data = "BODY[HEADER]", m["header"]
                    date = f" INTERNALDATE {imap_date(m['when'])}" if not whole else ""
                    self.send(f"* {m['uid']} FETCH (UID {m['uid']}{date} {part} {{{len(data)}}}\r\n".encode() + data + b")\r\n")
                self.send(f"{tag} OK FETCH completed")
            elif cmd == "LOGOUT":
                self.send("* BYE bye")
                self.send(f"{tag} OK LOGOUT completed")
                return
            else:
                log(f"imap refused {cmd}")
                self.send(f"{tag} BAD only looking here")


class ImapServer(socketserver.ThreadingTCPServer):
    daemon_threads = True
    allow_reuse_address = True


server = LocalServer(("127.0.0.1", 0), Handler)
server.daemon_threads = True
imap = ImapServer(("127.0.0.1", 0), Imap)
threading.Thread(target=imap.serve_forever, daemon=True).start()
print(server.server_address[1], imap.server_address[1], flush=True)
server.serve_forever()
