"""A stand-in for Tencent's iLink on the loopback (`JANUS_WECHAT_URL`), for the end-to-end tests of both apps."""

import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class ILink:
    """A stand-in iLink: what it answers next (`statuses`, `updates`) and what it was sent."""

    def __init__(self):
        self.lock = threading.Lock()
        self.statuses, self.updates, self.polls, self.sent, self.notices = [], [], [], [], []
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
                with stand_in.lock:
                    stand_in.polls.append(self.path)
                    nxt = stand_in.statuses.pop(0) if stand_in.statuses else None
                if nxt is None:
                    time.sleep(0.3)
                self.answer(nxt or {"status": "wait"})

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
                path = self.path.split("?")[0]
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

    def then(self, **kw):
        with self.lock:
            for k, v in kw.items():
                getattr(self, k).extend(v)


def message(mid, sender, text, context):
    return {"message_id": mid, "from_user_id": sender, "to_user_id": "bot-e2e", "message_type": 1, "message_state": 2,
            "create_time_ms": int(time.time() * 1000), "context_token": context,
            "item_list": [{"type": 1, "text_item": {"text": text}}]}
