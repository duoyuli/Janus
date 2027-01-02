"""A stand-in for Feishu's open platform on the loopback (`JANUS_FEISHU_URL`), for the end-to-end tests of both apps:
its API over HTTP, and its long connection, a WebSocket of protobuf frames (`pbbp2.Frame`), on the same port."""

import base64
import hashlib
import json
import struct
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from stand_in_form import form_of

SECRET = "feishu-e2e-app-secret"
TICKET = "feishu-e2e-ticket"


class Feishu:
    """A stand-in Feishu: what a scan comes to (`registers`), who is connected, and what it was sent."""

    def __init__(self):
        self.lock = threading.Lock()
        self.registers, self.sent, self.edited, self.acks, self.reactions = [], [], [], [], []
        self.off = None  # what the long connection is refused with
        self.refusals = []  # what the next messages sent are refused with
        self.held, self.given = {}, []  # the files a message of the person's carries, by key, and those put on the platform
        self.barred = False  # the app may put no file there
        self.opened = 0
        self.conn = None
        stand_in = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def answer(self, body, status=200):
                data = json.dumps(body).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                if self.headers.get("Upgrade") == "websocket":
                    return stand_in.listen(self)
                if self.path.endswith("/open-apis/bot/v3/info"):
                    return self.answer({"code": 0, "bot": {"app_name": "Janus 管家"}})
                content = stand_in.held.get(self.path.split("?")[0].split("/resources/")[-1])
                if content is not None:
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(content)))
                    self.end_headers()
                    return self.wfile.write(content)
                self.answer({"code": 234003}, 400)

            def do_POST(self):
                body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                path = self.path.split("?")[0].removeprefix("/lark")
                if path == "/oauth/v1/app/registration":
                    if b"action=begin" in body:
                        page = f"{stand_in.url}/page/launcher?user_code=JANUS-E2E"
                        return self.answer({"device_code": "dev-e2e", "verification_uri_complete": page, "interval": 1, "expires_in": 600})
                    with stand_in.lock:
                        nxt = stand_in.registers.pop(0) if stand_in.registers else {"error": "authorization_pending"}
                    return self.answer(nxt, 400 if "error" in nxt else 200)
                fields, files = form_of(self.headers, body)
                if files is not None:
                    with stand_in.lock:
                        if stand_in.barred:
                            return self.answer({"code": 99991672, "msg": "Access denied"}, 400)
                        (name, content), key = next(iter(files.values())), f"key_{len(stand_in.given)}"
                        stand_in.given.append((fields.get("file_name"), content))
                        return self.answer({"code": 0, "data": {"file_key" if path.endswith("/files") else "image_key": key}})
                body = json.loads(body or b"{}")
                if path == "/open-apis/auth/v3/tenant_access_token/internal":
                    good = body.get("app_secret") == SECRET
                    return self.answer({"code": 0, "tenant_access_token": "t-e2e", "expire": 7200} if good else {"code": 10014}, 200 if good else 400)
                if path == "/callback/ws/endpoint":
                    if stand_in.off:
                        return self.answer({"code": stand_in.off})
                    url = f"{stand_in.url.replace('http', 'ws', 1)}/ws?service_id=7&ticket={TICKET}"
                    return self.answer({"code": 0, "data": {"URL": url, "ClientConfig": {"PingInterval": 60, "ReconnectInterval": 1, "ReconnectNonce": 0}}})
                if self.headers.get("Authorization") != "Bearer t-e2e":
                    return self.answer({"code": 99991663}, 400)
                with stand_in.lock:
                    if path == "/open-apis/im/v1/messages":
                        if stand_in.refusals:
                            return self.answer({"code": stand_in.refusals.pop(0)}, 400)
                        stand_in.sent.append(body)
                        return self.answer({"code": 0, "data": {"message_id": f"om_sent_{len(stand_in.sent)}"}})
                    if path.endswith("/reactions"):
                        stand_in.reactions.append(path)
                        return self.answer({"code": 0, "data": {"reaction_id": "re_1"}})
                self.answer({"code": 1}, 404)

            def do_DELETE(self):
                with stand_in.lock:
                    stand_in.reactions.append("off")
                self.answer({"code": 0})

            def do_PATCH(self):
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
                with stand_in.lock:
                    stand_in.edited.append((self.path.rsplit("/", 1)[1], json.loads(body["content"])))
                self.answer({"code": 0})

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.daemon_threads = True
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def listen(self, h):
        """One long connection: shaken hands, then every frame read until it closes."""
        accept = hashlib.sha1((h.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        h.send_response(101)
        for k, v in [("Upgrade", "websocket"), ("Connection", "Upgrade"), ("Sec-WebSocket-Accept", base64.b64encode(accept).decode())]:
            h.send_header(k, v)
        h.end_headers()
        h.close_connection = True
        with self.lock:
            self.conn, self.opened = h.connection, self.opened + 1
        try:
            while True:
                op, data = read_frame(h.rfile)
                if op == 8:
                    break
                if op != 2:
                    continue
                f = decode(data)
                if f["method"] == 0:
                    self.write(h.connection, frame({"type": "pong"}, b"", method=0))
                else:
                    with self.lock:
                        self.acks.append((f["headers"]["message_id"], json.loads(f["payload"])))
        except (OSError, EOFError):
            pass
        with self.lock:
            if self.conn is h.connection:
                self.conn = None

    def write(self, conn, data):
        size = len(data)
        head = (bytes([0x82, size]) if size < 126 else bytes([0x82, 126]) + struct.pack(">H", size) if size < 65536
                else bytes([0x82, 127]) + struct.pack(">Q", size))
        conn.sendall(head + data)

    def hand(self, key, event):
        """Hand an event over the long connection, under `key`."""
        self.write(self.conn, frame({"type": "event", "message_id": key, "sum": "1", "seq": "0"}, json.dumps(event).encode()))

    def cut(self):
        """The long connection is gone, without a goodbye."""
        import socket
        self.conn.shutdown(socket.SHUT_RDWR)

    def words(self, n):
        """The words of message `n` sent."""
        return words(self.sent[n])


def words(m):
    """What a message sent says; nothing of a file."""
    content = json.loads(m["content"])
    if m["msg_type"] in ("file", "image"):
        return ""
    if m["msg_type"] == "interactive":
        return card_words(content)
    return content["zh_cn"]["content"][0][0]["text"] if m["msg_type"] == "post" else content["text"]


def card_words(card):
    first = card["body"]["elements"][0]
    return first["content"] if first["tag"] == "markdown" else first["text"]["content"]


def buttons(card):
    """The buttons of `card`: what each says, and what pressing it gives back."""
    return [(e["text"]["content"], e["behaviors"][0]["value"]["press"]) for e in card["body"]["elements"] if e["tag"] == "button"]


def made(person="ou_me", brand="feishu"):
    """A scan that made an app, by `person`."""
    return {"client_id": "cli_e2e", "client_secret": SECRET, "user_info": {"open_id": person, "tenant_brand": brand}}


def message(mid, sender, text, chat="p2p", kind="text", content=None):
    return {
        "schema": "2.0",
        "header": {"event_id": f"ev-{mid}", "event_type": "im.message.receive_v1", "app_id": "cli_e2e"},
        "event": {
            "sender": {"sender_id": {"open_id": sender}, "sender_type": "user"},
            "message": {"message_id": mid, "create_time": str(int(time.time() * 1000)), "chat_id": "oc_1", "chat_type": chat,
                        "message_type": kind, "content": json.dumps(content or {"text": text})},
        },
    }


def pressed(key, sender, mid, press):
    """`sender` pressed the button of message `mid` that gives back `press`."""
    return {
        "schema": "2.0",
        "header": {"event_id": key, "event_type": "card.action.trigger", "app_id": "cli_e2e"},
        "event": {
            "operator": {"open_id": sender},
            "action": {"tag": "button", "value": {"press": press}},
            "context": {"open_message_id": mid, "open_chat_id": "oc_1"},
        },
    }


def read(f, n):
    data = f.read(n)
    if len(data) < n:
        raise EOFError
    return data


def read_frame(f):
    """One WebSocket frame from a client: its kind, and what is in it."""
    a, b = read(f, 2)
    size = b & 127
    if size > 125:
        size = struct.unpack(">H" if size == 126 else ">Q", read(f, 2 if size == 126 else 8))[0]
    mask = read(f, 4)
    return a & 15, bytes(c ^ mask[i % 4] for i, c in enumerate(read(f, size)))


def varint(n):
    out = b""
    while n > 127:
        out, n = out + bytes([n & 127 | 128]), n >> 7
    return out + bytes([n])


def field(n, data):
    return varint(n << 3 | 2) + varint(len(data)) + data


def frame(headers, payload, method=1):
    out = b"".join(varint(n << 3) + varint(v) for n, v in [(1, 1), (2, 1), (3, 7), (4, method)])
    for k, v in headers.items():
        out += field(5, field(1, k.encode()) + field(2, v.encode()))
    return out + (field(8, payload) if payload else b"")


def fields(data):
    i = 0
    def number():
        nonlocal i
        n = shift = 0
        while True:
            b = data[i]
            i, n, shift = i + 1, n | (b & 127) << shift, shift + 7
            if b < 128:
                return n
    while i < len(data):
        tag = number()
        v = number()
        if tag & 7 == 2:
            i, v = i + v, data[i:i + v]
        yield tag >> 3, v


def decode(data):
    out = {"headers": {}, "method": 0, "payload": b""}
    for n, v in fields(data):
        if n == 4:
            out["method"] = v
        elif n == 5:
            h = dict(fields(v))
            out["headers"][h[1].decode()] = h[2].decode()
        elif n == 8:
            out["payload"] = v
    return out
