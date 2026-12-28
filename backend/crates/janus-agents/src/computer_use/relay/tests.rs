//! The server between a client that stands in for Codex and a script that stands in for OpenAI's program:
//! OpenAI's is never started.

use super::*;
use janus_base::paths::Written;
use janus_base::process::{Start, is_running};
use janus_base::sys::Os;
use janus_base::testkit::scratch;
use std::io::BufRead;
use tokio::sync::mpsc::error::TryRecvError;

/// Answers as OpenAI's program does. It writes down every request, and what was in its environment; asks for each app
/// until a request says it is allowed; ends as over the person's Esc when text to type says so.
const PROGRAM: &str = r#"
import json, os, subprocess, sys
home = os.environ["CODEX_HOME"]
log = open(os.path.join(home, "requests"), "a", encoding="utf-8")
# An app of the person's: open until the test closes it, a minute at most.
EDITOR = """
import os, sys, time
for _ in range(600):
    if os.path.exists(os.path.join(sys.argv[1], "close")): break
    time.sleep(0.1)
"""
def note(what):
    log.write(json.dumps(what) + "\n"); log.flush()
note({"started": sys.argv[1:], "codex": os.environ["CODEX_CLI_PATH"]})
def say(answer):
    sys.stdout.write(json.dumps(answer) + "\n"); sys.stdout.flush()
for line in iter(sys.stdin.readline, ""):
    r = json.loads(line); note(r)
    method, params, meta = r["method"], r["params"], r["meta"]
    app = params.get("app") or params.get("window", {}).get("app")
    if method == "close":
        say({"id": r["id"], "ok": True, "result": None}); break
    if app and meta.get("x-oai-cua-approved-app") != app:
        say({"id": r["id"], "ok": False, "approvalRequest": {"app": app, "displayName": app.title(), "riskLevel": "high"}})
    elif params.get("text") == "esc":
        stop = os.path.join(home, "cache", "computer-use", "interrupts", meta["session_id"])
        os.makedirs(stop, exist_ok=True); open(os.path.join(stop, meta["turn_id"]), "w").close()
        sys.exit(130)
    elif params.get("text") == "esc without a note":
        sys.exit(130)
    elif params.get("text") == "crash":
        sys.stderr.write("it broke"); sys.exit(3)
    elif app == "late" and open(os.path.join(home, "requests")).read().count('"started"') < 3 or app == "never":
        say({"id": r["id"], "ok": False, "error": "accessibility window-opened handler did not become ready"})
    elif method == "launch_app" and app == "editor":
        quiet = subprocess.DEVNULL
        app = subprocess.Popen([sys.executable, "-c", EDITOR, home], stdin=quiet, stdout=quiet, stderr=quiet)
        note({"method": "opened", "pid": app.pid}); say({"id": r["id"], "ok": True, "result": None})
    elif app == "browser":
        say({"id": r["id"], "ok": False, "error": "could not verify whether the current browser URL is allowed"})
    elif method == "get_window_state":
        say({"id": 0, "event": "unasked"})
        say({"id": r["id"], "ok": True, "result": {"window": params["window"], "accessibility": None,
             "screenshots": [{"id": "s0", "width": 3, "url": "data:image/jpeg;base64,QUJD"}]}})
    else:
        say({"id": r["id"], "ok": True, "result": None})
"#;

/// The server at work, and the client's end of it.
struct Client {
    server: Option<Served>,
    /// What comes of the last request.
    said: Option<UnboundedReceiver<Value>>,
    home: PathBuf,
    calls: u64,
    /// How it answers when asked for an app, by what Codex answers.
    answers: Value,
    /// The apps it was asked for.
    asked: Vec<Value>,
    /// Why the program did not start, each time.
    failed: Receiver<String>,
}

impl Client {
    fn new(name: &str) -> Client {
        Client::checked(name, |_| Ok(()))
    }

    fn checked(name: &str, verify: fn(&Path) -> Result<()>) -> Client {
        Client::in_folder(scratch::dir(name), verify)
    }

    fn in_folder(home: PathBuf, verify: fn(&Path) -> Result<()>) -> Client {
        let script = home.join("program.py");
        std::fs::write(&script, PROGRAM).unwrap();
        let first = vec![script.written()];
        let (why, failed) = channel();
        let told = move |said: &str| why.send(said.to_string()).unwrap();
        let setting = Setting::new("python3".into(), home.clone(), home.join("codex"), home.clone(), told).unwrap();
        let server = Some(Served::start(Setting { first, verify, ..setting }));
        let answers = json!({ "action": "accept", "content": {} });
        Client { server, said: None, home, calls: 0, answers, asked: vec![], failed }
    }

    fn say(&mut self, message: Value) {
        if let Some(said) = self.server.as_ref().unwrap().take(message) {
            self.said = Some(said);
        }
    }

    /// What it says next of the last request; `None` when it says no more.
    fn hear(&mut self) -> Option<Value> {
        let said = self.said.as_mut().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            match said.try_recv() {
                Ok(message) => return Some(message),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => assert!(Instant::now() < until, "the server says something"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.calls += 1;
        self.say(json!({ "jsonrpc": "2.0", "id": self.calls, "method": method, "params": params }));
        loop {
            let m = self.hear().unwrap();
            if m["method"] != "elicitation/create" {
                assert_eq!(m["id"], self.calls, "{m}");
                assert!(self.hear().is_none(), "the answer is the last of it");
                return m;
            }
            self.asked.push(m["params"].clone());
            self.say(json!({ "jsonrpc": "2.0", "id": m["id"], "result": self.answers }));
        }
    }

    /// Call `tool` in `turn` of session `s1`: whether it failed, and what it said.
    fn call(&mut self, turn: &str, tool: &str, arguments: Value) -> (bool, String) {
        let about = json!({ "x-codex-turn-metadata": { "session_id": "s1", "turn_id": turn, "model": "m" } });
        let r = self.request("tools/call", json!({ "name": tool, "arguments": arguments, "_meta": about }));
        let r = &r["result"];
        (r["isError"] == true, r["content"][0]["text"].as_str().unwrap().to_string())
    }

    fn type_text(&mut self, turn: &str, text: &str) -> (bool, String) {
        self.call(turn, "type_text", json!({ "window": { "app": "notepad", "id": 1 }, "text": text }))
    }

    /// What reached the program so far, of requests for `method` (`started`: its starts).
    fn reached(&self, method: &str) -> Vec<Value> {
        let log = std::fs::read_to_string(self.home.join("requests")).unwrap_or_default();
        let all = log.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
        all.filter(|r| r["method"] == method || (method == "started" && !r["started"].is_null())).collect()
    }

    /// The session ends, and the server with it.
    fn end(&mut self) {
        drop(self.server.take());
        while self.failed.recv_timeout(Duration::from_secs(20)) != Err(RecvTimeoutError::Disconnected) {}
    }
}

/// A call reaches the program as it is, with the turn it is of; a screenshot comes back as an image; the program ends
/// with the client.
#[test]
fn a_call_goes_to_the_program_and_back() {
    let mut c = Client::new("cu-relay-call");
    let about = c.request("initialize", json!({ "protocolVersion": "2025-06-18" }));
    assert_eq!(about["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(c.request("server/discover", json!({}))["error"]["code"], -32601);
    let tools = c.request("tools/list", json!({}))["result"]["tools"].clone();
    let tool =
        |name: &str| tools.as_array().unwrap().iter().find(|t| t["name"] == name).unwrap()["annotations"].clone();
    assert_eq!(tool("get_window_state")["readOnlyHint"], true);
    assert!(
        tool("click")["readOnlyHint"] == false && tool("click")["destructiveHint"].is_null(),
        "not said to be harmless"
    );
    assert!(c.reached("started").is_empty(), "started only when it is needed");

    assert_eq!(c.call("t1", "list_windows", json!({})), (false, "Done.".into()));
    let window = json!({ "app": "notepad", "id": 7, "title": "记事本" });
    let meta = json!({ "x-codex-turn-metadata": { "session_id": "s1", "turn_id": "t1" } });
    let state = c
        .request("tools/call", json!({ "name": "get_window_state", "arguments": { "window": window }, "_meta": meta }));
    let content = &state["result"]["content"];
    let said: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((&said["window"], &said["screenshots"][0]), (&window, &json!({ "id": "s0", "width": 3 })));
    assert_eq!((&content[1]["data"], &content[1]["mimeType"]), (&json!("QUJD"), &json!("image/jpeg")));

    let started = c.reached("started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["started"], json!(["--parent-pid", std::process::id().to_string()]));
    assert_eq!(started[0]["codex"], json!(c.home.join("codex")));
    let asked = c.reached("get_window_state");
    assert_eq!(asked[0]["params"], json!({ "window": window }));
    assert_eq!((&asked[0]["meta"]["session_id"], &asked[0]["meta"]["turn_id"]), (&json!("s1"), &json!("t1")));
    c.end();
    assert_eq!(c.reached("close").len(), 1);
}

/// Each app the program wants is asked of Codex, in the words Codex's own permission modes know; what is not
/// accepted, whatever else it says, is not done.
#[test]
fn janus_allows_no_app_itself() {
    let mut c = Client::new("cu-relay-approval");
    for no in
        [json!({ "action": "decline" }), json!({ "action": "cancel", "_meta": { "persist": "session" } }), json!({})]
    {
        c.answers = no;
        let (failed, said) = c.type_text("t1", "hello");
        assert!(failed && said.contains("not approved to use Notepad"), "{said}");
    }
    let approved =
        |c: &Client| c.reached("type_text").iter().filter(|r| !r["meta"]["x-oai-cua-approved-app"].is_null()).count();
    assert_eq!((approved(&c), c.asked.len()), (0, 3), "the program was never told that it may");
    let asked = &c.asked[0];
    assert_eq!((&asked["mode"], &asked["requestedSchema"]["properties"]), (&json!("form"), &json!({})));
    let about = &asked["_meta"];
    assert_eq!((&about["codex_approval_kind"], &about["riskLevel"]), (&json!("mcp_tool_call"), &json!("high")));
    assert_eq!((&about["tool_params"]["app"], &about["persist"]), (&json!("notepad"), &json!(["session"])));

    c.answers = json!({ "action": "accept" });
    assert_eq!(c.type_text("t1", "hello"), (false, "Done.".into()));
    assert_eq!((approved(&c), c.asked.len()), (1, 4));
    c.type_text("t1", "again");
    assert_eq!(c.asked.len(), 5, "accepted once is once");

    c.answers = json!({ "action": "accept", "_meta": { "persist": "session" } });
    c.type_text("t1", "from now on");
    c.type_text("t2", "in the next turn too");
    assert_eq!((c.asked.len(), approved(&c)), (6, 4), "allowed for the session is not asked again");
    c.answers = json!({ "action": "decline" });
    let (failed, _) = c.call("t2", "launch_app", json!({ "app": "paint" }));
    assert!(failed && c.asked.len() == 7, "another app is asked for");
    c.end();
}

/// After the person's Esc nothing of that turn reaches the program any more, and it is not started again; the next
/// turn goes on.
#[test]
fn nothing_goes_on_in_a_turn_the_person_stopped() {
    for (name, esc) in [("cu-relay-esc", "esc"), ("cu-relay-esc-code", "esc without a note")] {
        let mut c = Client::new(name);
        assert!(!c.type_text("t1", "hello").0);
        let (failed, said) = c.type_text("t1", esc);
        assert!(failed && said.contains("stopped by the user"), "{said}");
        let before = (c.reached("type_text").len(), c.reached("started").len());
        for _ in 0..2 {
            let (failed, said) = c.type_text("t1", "once more");
            assert!(failed && said.contains("stopped by the user"), "{said}");
            assert!(c.call("t1", "list_windows", json!({})).0, "not even a look");
        }
        assert_eq!((c.reached("type_text").len(), c.reached("started").len()), before);
        assert!(c.reached("list_windows").is_empty());
        assert_eq!(c.type_text("t2", "a new turn"), (false, "Done.".into()));
        c.end();
    }
}

/// The person's Esc holds for the turn the program last worked in, also once it was let go of, and a stop is not
/// forgotten when the program ends another way later.
#[test]
fn a_stop_after_the_turn_was_let_go_of_holds() {
    let turn = |id: &str| Turn { session: "s1".into(), turn: id.into() };
    let mut c = Client::new("cu-relay-esc-idle");
    let script = "import sys\nsys.stdin.readline(); print('{\"id\": 1, \"ok\": true}', flush=True)\nsys.exit(130)";
    std::fs::write(c.home.join("program.py"), script).unwrap();
    let home = c.home.clone();
    let setting = Setting::new("python3".into(), home.clone(), home.join("codex"), home.clone(), |_| {}).unwrap();
    let first = vec![home.join("program.py").written()];
    let (_to, heard) = channel();
    let mut relay = Relay::new(Setting { first, verify: |_| Ok(()), ..setting }, Waiting::default(), heard);
    let look = tools::named("list_windows").unwrap();
    assert!(matches!(relay.ask_program(look, &json!({}), &turn("t1"), None).unwrap(), Answer::Done(_)));
    relay.helper.as_mut().unwrap().turn = None;
    let stopped = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        relay.is_stopped(&turn("t1"))
    });
    assert!(stopped && relay.is_stopped(&turn("t1")) && !relay.is_stopped(&turn("t2")));
    c.end();
}

/// The program's own note of a stop counts as well, also one from before this server was started.
#[test]
fn a_stop_the_program_noted_holds() {
    let mut c = Client::new("cu-relay-note");
    let note = c.home.join("cache/computer-use/interrupts/s1/t_1");
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(note, "").unwrap();
    assert!(c.type_text("t/1", "hello").1.contains("stopped by the user"));
    assert!(c.reached("started").is_empty());
    c.end();
}

/// A call that does not say its turn is turned away: the person's Esc would not hold for it.
#[test]
fn a_call_without_its_turn_is_refused() {
    let mut c = Client::new("cu-relay-turn");
    for about in [
        Value::Null,
        json!({ "x-codex-turn-metadata": { "session_id": "s1" } }),
        json!({ "x-codex-turn-metadata": { "session_id": "s1", "turn_id": " " } }),
        json!({ "x-codex-turn-metadata": { "turn_id": "t1" } }),
    ] {
        let r = c.request("tools/call", json!({ "name": "list_windows", "arguments": {}, "_meta": about }));
        assert_eq!(r["result"]["isError"], true, "{r}");
    }
    assert!(c.reached("started").is_empty());
    c.end();
}

/// The program is told when a turn is over, before the first call of the next.
#[test]
fn a_turn_is_ended_before_the_next() {
    let mut c = Client::new("cu-relay-turns");
    for turn in ["t1", "t1", "t2"] {
        c.call(turn, "list_windows", json!({}));
    }
    let ended = c.reached("end_turn");
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0]["meta"]["turn_id"], "t1");
    assert_eq!(c.reached("started").len(), 1, "one program throughout");
    c.end();
}

/// A program that is not the one Janus knows is not started; it is looked at before every start.
#[test]
fn a_program_that_fails_its_check_is_not_started() {
    let mut c = Client::checked("cu-relay-check", |_| bail!("没有通过核对"));
    let (failed, said) = c.call("t1", "list_windows", json!({}));
    assert!(failed && said.contains("没有通过核对"), "{said}");
    assert!(c.failed.try_recv().unwrap().contains("没有通过核对"), "the settings page is told");
    assert!(c.reached("started").is_empty());
    c.end();
}

/// Without the agent's own folder there is no server: the program would write to the person's own.
#[test]
fn without_the_agents_folder_nothing_starts() {
    let home = scratch::dir("cu-relay-home");
    let with = |codex_home: &Path, codex: &Path| {
        let of = Setting::new(home.join("program"), codex_home.into(), codex.into(), home.clone(), |_| {});
        of.err().map(|err| err.to_string()).unwrap_or_default()
    };
    let codex = home.join("codex");
    assert_eq!(with(&home, &codex), "");
    for none in [Path::new(""), Path::new("codex-home"), &home.join("missing")] {
        assert!(with(none, &codex).contains("CODEX_HOME"), "{none:?}");
    }
    assert!(with(&home, Path::new("codex")).contains("full path"));
}

/// A page the program could not ask ChatGPT about: the model is told what the person can do about it.
#[test]
fn a_web_page_says_that_it_needs_chatgpt() {
    let mut c = Client::new("cu-relay-page");
    let (failed, said) = c.call("t1", "get_window_state", json!({ "window": { "app": "browser", "id": 1 } }));
    assert!(failed && said.contains(PAGE_NOT_ASKED) && said.contains("sign this agent in with ChatGPT"), "{said}");
    c.end();
}

/// A program that says it did not get ready did nothing: another is started for the same call, a few times.
#[test]
fn a_program_that_did_not_get_ready_is_started_anew() {
    let mut c = Client::new("cu-relay-late");
    let (failed, said) = c.call("t1", "launch_app", json!({ "app": "late" }));
    assert!(!failed, "{said}");
    assert_eq!(c.asked.len(), 1, "allowed once, it is not asked about again");
    let (failed, said) = c.call("t1", "launch_app", json!({ "app": "never" }));
    assert!(failed && said.contains(NOT_READY), "{said}");
    assert_eq!(c.reached("launch_app").len(), 4 + 4, "it is not tried for ever");
    c.end();
}

/// A program that breaks says why, and the next call starts another; a call withdrawn while its question is open is
/// not answered and not done.
#[test]
fn a_broken_program_and_a_withdrawn_call_leave_the_server_at_work() {
    let mut c = Client::new("cu-relay-broken");
    let (failed, said) = c.type_text("t1", "crash");
    assert!(failed && said.contains("it broke"), "{said}");
    assert!(!c.type_text("t1", "hello").0);
    assert_eq!(c.reached("started").len(), 2);

    let before = c.reached("launch_app").len();
    let call = |id: u64, tool: &str, arguments: Value| {
        let meta = json!({ "x-codex-turn-metadata": { "session_id": "s1", "turn_id": "t1" } });
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": { "name": tool, "arguments": arguments, "_meta": meta } })
    };
    let cancel =
        |id: u64| json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": id } });
    c.say(call(900, "launch_app", json!({ "app": "paint" })));
    assert_eq!(c.hear().unwrap()["method"], "elicitation/create");
    c.say(cancel(900));
    assert_eq!(c.hear(), None, "the call withdrawn has no answer");
    assert_eq!(c.reached("launch_app").len(), before + 1, "asked for, never allowed");

    // One that waits behind another and is withdrawn meanwhile is not done, nor one whose client went.
    c.say(call(901, "launch_app", json!({ "app": "paint" })));
    let first = c.said.take();
    c.say(call(902, "list_windows", json!({})));
    let second = c.said.take();
    c.say(call(903, "list_windows", json!({})));
    c.said = None;
    c.say(cancel(902));
    drop(first);
    assert_eq!(c.request("ping", json!({}))["result"], json!({}));
    assert!(c.reached("list_windows").is_empty());
    drop(second);
    c.end();
}

/// Set to a folder for `hold_an_app_open`, when a test runs it in a process of its own.
const HOLD: &str = "JANUS_TEST_HOLD_APP";

/// The app the program opened, by its pid.
fn opened(client: &mut Client) -> u32 {
    let (failed, said) = client.call("t1", "launch_app", json!({ "app": "editor" }));
    assert!(!failed, "{said}");
    client.reached("opened")[0]["pid"].as_u64().unwrap() as u32
}

fn ends(pid: u32) -> bool {
    (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        !is_running(pid)
    })
}

/// A Janus in a process of its own, with an agent at work and an app its program opened: says the pids of both
/// and waits to be ended.
#[test]
#[ignore = "a process an_app_it_opened_outlives_janus starts"]
fn hold_an_app_open() {
    let Some(home) = std::env::var_os(HOLD) else { return };
    let mut agent = std::process::Command::new("python3");
    let (agent, _family) = agent.args(["-c", "import time; time.sleep(60)"]).start_family().unwrap();
    let mut client = Client::in_folder(home.into(), |_| Ok(()));
    let app = opened(&mut client);
    println!("\nheld {} {app}", agent.id());
    std::thread::sleep(Duration::from_secs(60));
}

/// What the person has open in it may not be saved: it stays open when the session ends.
#[test]
fn an_app_it_opened_outlives_the_session() {
    let mut client = Client::new("relay_app_session");
    let app = opened(&mut client);
    client.end();
    std::thread::sleep(Duration::from_secs(1));
    assert!(is_running(app), "it is the person's, not the session's");
    std::fs::write(client.home.join("close"), "").unwrap();
    assert!(ends(app));
}

/// It stays open too when Janus is ended by force, which is how the Windows app stops its service as it quits, and
/// what takes the agents along there.
#[test]
fn an_app_it_opened_outlives_janus() {
    let home = scratch::dir("relay_app_janus");
    let mut janus = std::process::Command::new(std::env::current_exe().unwrap());
    janus.args(["--exact", "computer_use::relay::tests::hold_an_app_open", "--ignored", "--nocapture"]);
    let mut janus = janus.env(HOLD, &home).stdout(std::process::Stdio::piped()).start().unwrap();
    let lines = std::io::BufReader::new(janus.stdout.take().unwrap()).lines();
    let held = lines.map_while(Result::ok).find_map(|l| l.strip_prefix("held ").map(str::to_owned)).unwrap();
    let held: Vec<u32> = held.split(' ').map(|p| p.parse().unwrap()).collect();
    let [agent, app] = held[..] else { panic!("{held:?}") };
    janus.kill().unwrap();
    janus.wait().unwrap();
    if Os::HERE == Os::Windows {
        assert!(ends(agent), "the agents end with Janus");
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(is_running(app), "it is the person's, not Janus's");
    std::fs::write(home.join("close"), "").unwrap();
    assert!(ends(app));
}
