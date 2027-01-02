"""A stand-in for Telegram's Bot API on the loopback (`JANUS_TELEGRAM_URL`), for the end-to-end tests of both apps.
It keeps what Janus leans on (an update stays until a later `offset` is asked for) as the API documents it."""

import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from stand_in_form import form_of

TOKEN = "123456789:AAE2eStandInOfTelegram_0123456789abc"
SECRET = TOKEN.split(":")[1]
ME, STRANGER = 42, 666


class Telegram:
    """One bot: what was sent to it (`said`, `press`), each message it sent as it stands now (`sent`, by its number),
    every call (`calls`), and whether its token was `revoked`. The files it holds for Janus to fetch are `held`, those it was
    given `given`; while `stalled`, one it is given is read and not answered for."""

    def __init__(self):
        self.lock = threading.Lock()
        self.updates, self.calls, self.sent, self.last, self.revoked = [], [], {}, 0, False
        self.held, self.given, self.stalled = {}, [], False
        stand_in = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                _, _, bot, path = self.path.split("/", 3)
                with stand_in.lock:
                    content = stand_in.held.get(path) if bot == "bot" + TOKEN else None
                self.reply(404 if content is None else 200, content or b"", "application/octet-stream")

            def do_POST(self):
                body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                _, bot, method = self.path.split("/", 2)
                fields, files = form_of(self.headers, body)
                while files and stand_in.stalled:
                    time.sleep(0.1)
                code, answer = stand_in.answer(bot, method, json.loads(body or b"{}") if fields is None else fields, files)
                self.reply(code, json.dumps(answer).encode(), "application/json")

            def reply(self, code, data, kind):
                try:
                    self.send_response(code)
                    self.send_header("Content-Type", kind)
                    self.send_header("Content-Length", str(len(data)))
                    self.end_headers()
                    self.wfile.write(data)
                except (BrokenPipeError, ConnectionResetError):
                    pass  # Janus stopped while it waited

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def answer(self, bot, method, body, files=None):
        with self.lock:
            self.calls.append((method, body))
            if self.revoked or bot != "bot" + TOKEN:
                return 401, {"ok": False, "error_code": 401, "description": "Unauthorized"}
            if method == "getUpdates":
                self.updates = [u for u in self.updates if u["update_id"] >= body.get("offset", 0)]
        if method == "getUpdates" and not self.updates and body.get("timeout"):
            time.sleep(0.3)
        with self.lock:
            result = True
            if method == "getMe":
                result = {"id": 123456789, "is_bot": True, "first_name": "管家", "username": "my_janus_bot"}
            elif method == "getWebhookInfo":
                result = {"url": ""}
            elif method == "getUpdates":
                result = list(self.updates)
            elif method == "sendMessage":
                result = {"message_id": self.number()}
                self.sent[result["message_id"]] = body
            elif method == "editMessageText":
                self.sent[body["message_id"]] = body
            elif method == "getFile":
                result = {"file_id": body["file_id"], "file_path": body["file_id"]}
            elif method == "sendDocument":
                self.given.append((body["chat_id"], *files["document"]))
                result = {"message_id": self.number()}
            return 200, {"ok": True, "result": result}

    def number(self):
        self.last += 1
        return self.last

    def update(self, **what):
        self.updates.append({"update_id": self.number(), **what})

    def says(self, text, user=ME, forwarded=False, file=None):
        """`user` writes `text` to the bot, in their own chat with it, or passes on what somebody else wrote; with `file`, its
        name and content, if there is one."""
        who = {"id": user, "is_bot": False, "first_name": "小明" if user == ME else "别人", "username": "ming" if user == ME else "stranger"}
        with self.lock:
            words = {"text": text}
            if file:
                id_ = f"documents/file_{self.number()}"
                self.held[id_] = file[1]
                words = {"caption": text, "document": {"file_id": id_, "file_unique_id": id_, "file_name": file[0], "file_size": len(file[1])}}
            self.update(message={"message_id": self.number(), "from": who, "chat": {"id": user, "type": "private"}, "date": int(time.time()), **words,
                                 **({"forward_origin": {"type": "hidden_user", "sender_user_name": "别人", "date": 0}} if forwarded else {})})

    def press(self, message, data, user=ME):
        """`user` presses the button that gives back `data` under `message`."""
        with self.lock:
            self.update(callback_query={"id": f"q{self.number()}", "data": data, "from": {"id": user, "is_bot": False, "first_name": "小明"},
                                        "message": {"message_id": message, "chat": {"id": ME, "type": "private"}}})

    def texts(self):
        with self.lock:
            return [m["text"] for m in self.sent.values()]

    def message(self, text):
        """The number of the message that holds `text`, its words and its buttons by what they say; none while there is none."""
        with self.lock:
            for n, m in self.sent.items():
                if text in m["text"]:
                    rows = (m.get("reply_markup") or {}).get("inline_keyboard", [])
                    return n, m["text"], {b["text"]: b["callback_data"] for row in rows for b in row}
        return None
