"""A stand-in for Tencent's iLink on the loopback (`JANUS_WECHAT_URL`), for the end-to-end tests of both apps, and for the
CDN its files go through, sealed."""

import base64
import json
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class ILink:
    """A stand-in iLink: what it answers next (`statuses`, `updates`), what it was sent, and what its CDN `held`."""

    def __init__(self):
        self.lock = threading.Lock()
        self.statuses, self.updates, self.polls, self.sent, self.notices = [], [], [], [], []
        self.held, self.asked_up = {}, []
        stand_in = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def answer(self, body):
                data = json.dumps(body).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                if self.path.startswith("/c2c/download?"):
                    with stand_in.lock:
                        content = stand_in.held[self.path.split("encrypted_query_param=")[1]]
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(content)))
                    self.end_headers()
                    return self.wfile.write(content)
                with stand_in.lock:
                    stand_in.polls.append(self.path)
                    nxt = stand_in.statuses.pop(0) if stand_in.statuses else None
                if nxt is None:
                    time.sleep(0.3)
                self.answer(nxt or {"status": "wait"})

            def do_POST(self):
                body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                path = self.path.split("?")[0]
                if path == "/c2c/upload":
                    self.send_response(200)
                    self.send_header("x-encrypted-param", stand_in.hold(body))
                    self.send_header("Content-Length", "0")
                    return self.end_headers()
                body = json.loads(body or b"{}")
                if path.endswith("/getuploadurl"):
                    with stand_in.lock:
                        stand_in.asked_up.append(body)
                    return self.answer({"ret": 0, "upload_full_url": f"{stand_in.url}/c2c/upload?encrypted_query_param=up"})
                if path.endswith("/get_bot_qrcode"):
                    return self.answer({"qrcode": "q1", "qrcode_img_content": "https://liteapp.weixin.qq.com/q/janus-e2e"})
                if path.endswith("/getupdates"):
                    with stand_in.lock:
                        nxt = stand_in.updates.pop(0) if stand_in.updates else None
                    if nxt is None:
                        time.sleep(0.3)
                    return self.answer(nxt or {"ret": 0, "msgs": [], "get_updates_buf": ""})
                if path.endswith("/sendmessage"):
                    with stand_in.lock:
                        stand_in.sent.append(body["msg"])
                    return self.answer({"ret": 0})
                if path.endswith("/getconfig"):
                    return self.answer({"ret": 0, "typing_ticket": "tk"})
                if path.endswith("/notifystart") or path.endswith("/notifystop"):
                    with stand_in.lock:
                        stand_in.notices.append(path.rsplit("/", 1)[1])
                return self.answer({"ret": 0})

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def hold(self, content):
        """The CDN has `content`, asked for by what this gives."""
        with self.lock:
            self.held[str(len(self.held))] = content
            return str(len(self.held) - 1)

    def file(self, name, content, key=b"0123456789abcdef"):
        """The item of a message that carries a file, held sealed with `key`."""
        at = self.hold(sealed(content, key.hex()))
        media = {"full_url": f"{self.url}/c2c/download?encrypted_query_param={at}", "aes_key": base64.b64encode(key.hex().encode()).decode()}
        return {"type": 4, "file_item": {"media": media, "file_name": name, "len": str(len(content))}}

    def given(self):
        """The files it was sent: each one's name, none of a picture, and its content, opened with the key that went with it."""
        with self.lock:
            items = [i for m in self.sent for i in m["item_list"] if i["type"] in (2, 4)]
            files = [i.get("file_item") or i["image_item"] for i in items]
            return [(f.get("file_name"), opened(self.held[f["media"]["encrypt_query_param"]], base64.b64decode(f["media"]["aes_key"]).decode())) for f in files]

    def then(self, **kw):
        with self.lock:
            for k, v in kw.items():
                getattr(self, k).extend(v)


def sealed(content, key):
    return subprocess.run(["openssl", "enc", "-aes-128-ecb", "-K", key], input=content, capture_output=True, check=True).stdout


def opened(content, key):
    return subprocess.run(["openssl", "enc", "-d", "-aes-128-ecb", "-K", key], input=content, capture_output=True, check=True).stdout


def message(mid, sender, text, context, *files):
    return {"message_id": mid, "from_user_id": sender, "to_user_id": "bot-e2e", "message_type": 1, "message_state": 2,
            "create_time_ms": int(time.time() * 1000), "context_token": context,
            "item_list": [{"type": 1, "text_item": {"text": text}}, *files]}
