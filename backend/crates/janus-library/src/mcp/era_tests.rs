//! Telling servers apart by how they speak MCP, against a stand-in that speaks it either way, both,
//! or badly (`testdata/fake_mcp_eras.py`), over stdio and Streamable HTTP: found out once, spoken to
//! that way from then on, and found out again when it no longer fits.

use super::client::{Backend, LIST_FRESH, TurnedAway};
use super::era::Era;
use super::open::Opening;
use super::web::Refused;
use crate::{McpServer, McpValues, Warm};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Over {
    Stdio,
    Http,
}

/// The stand-in, over stdio or HTTP; what it speaks can be changed at any time (`becomes`).
struct Stand {
    /// Which it was made as, for what a test says.
    what: String,
    dir: PathBuf,
    server: McpServer,
    /// The HTTP server, stopped with this.
    child: Option<std::process::Child>,
}

impl Drop for Stand {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Stand {
    fn new(over: Over, kind: &str) -> Stand {
        // Several tests stand up the same kind at once.
        static STOOD: AtomicUsize = AtomicUsize::new(0);
        let nth = STOOD.fetch_add(1, Ordering::Relaxed);
        let dir = janus_base::testkit::scratch::dir(&format!("eras-{over:?}-{kind}-{nth}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kind"), kind).unwrap();
        let script = janus_base::testkit::testdata("fake_mcp_eras.py");
        let what = format!("{over:?} {kind}");
        let (log, kind) = (dir.join("log"), dir.join("kind"));
        let (server, child) = match over {
            Over::Stdio => {
                let args = vec![script.written(), "stdio".into(), log.written(), kind.written()];
                (McpServer::Stdio { command: "python3".into(), args, env_keys: vec![] }, None)
            }
            Over::Http => {
                use std::io::BufRead;
                let mut child = std::process::Command::new("python3")
                    .arg(script)
                    .arg("http")
                    .args([log, kind])
                    .stdout(std::process::Stdio::piped())
                    .start()
                    .unwrap();
                let mut port = String::new();
                std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut port).unwrap();
                let url = format!("http://127.0.0.1:{}/mcp", port.trim());
                (McpServer::Http { url, header_keys: vec![] }, Some(child))
            }
        };
        Stand { what, dir, server, child }
    }

    fn becomes(&self, kind: &str) {
        std::fs::write(self.dir.join("kind"), kind).unwrap();
    }

    /// Start it, `known` to speak a way or not, within `wait` seconds.
    async fn open_within(&self, known: Option<Era>, wait: u64) -> Result<Arc<Backend>> {
        let sandbox = janus_base::layout::Sandbox::new(self.dir.join("home"), self.dir.join("tmp"));
        let err = self.dir.join("stderr");
        Backend::start(Opening {
            server: &self.server,
            values: &McpValues::default(),
            sandbox: &sandbox,
            cwd: &self.dir,
            log: &|| janus_base::util::open_log(&err),
            known,
            wait: Duration::from_secs(wait),
            lang: Lang::Zh,
        })
        .await
    }

    async fn open(&self, known: Option<Era>) -> Result<Arc<Backend>> {
        self.open_within(known, 60).await
    }

    /// Why it does not open.
    async fn refuses(&self, known: Option<Era>) -> anyhow::Error {
        self.open(known).await.err().expect("it does not open")
    }

    /// What it logged since this was last asked.
    fn logged(&self) -> Vec<String> {
        let path = self.dir.join("log");
        let lines = std::fs::read_to_string(&path).unwrap_or_default().lines().map(str::to_owned).collect();
        let _ = std::fs::write(&path, "");
        lines
    }
}

fn times(log: &[String], line: &str) -> usize {
    log.iter().filter(|l| *l == line).count()
}

async fn call(b: &Backend, tool: &str, args: Value) -> Result<String> {
    let r = b.call_tool(tool, args, Duration::from_secs(20), std::future::pending()).await?;
    Ok(r["content"][0]["text"].as_str().unwrap_or_default().to_string())
}

/// Found out as `era`, its tools listed and called; started again as what it turned out to be, it is
/// not asked again and starts once.
async fn settles(s: Stand, era: Era) {
    let what = &s.what;
    let b = s.open(None).await.unwrap_or_else(|e| panic!("{what}: {e:#}"));
    assert_eq!(b.era(), Some(era), "{what}");
    let tools = b.tools(Duration::from_secs(20)).await.unwrap();
    assert!(tools.iter().any(|t| t["name"] == "echo"), "{what}: {tools:?}");
    assert_eq!(call(&b, "echo", json!({ "text": "hi" })).await.unwrap(), "hi", "{what}");
    assert_eq!(times(&s.logged(), "ran echo"), 1, "{what}");
    b.stop();

    let b = s.open(b.era()).await.unwrap();
    assert_eq!(b.era(), Some(era), "{what}");
    assert_eq!(call(&b, "echo", json!({ "text": "again" })).await.unwrap(), "again", "{what}");
    let log = s.logged();
    assert_eq!(times(&log, "server/discover"), 0, "not asked again: {what} {log:?}");
    assert_eq!(times(&log, "initialize"), usize::from(era == Era::Legacy), "{what} {log:?}");
    assert_eq!(times(&log, "start"), usize::from(s.child.is_none()), "{what} {log:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_is_asked_once_how_it_speaks() {
    for over in [Over::Stdio, Over::Http] {
        settles(Stand::new(over, "modern"), Era::Modern).await;
        settles(Stand::new(over, "legacy"), Era::Legacy).await;
        settles(Stand::new(over, "both"), Era::Modern).await;
        // At a request it does not know it ends, answers nonsense, or talks of the new version.
        settles(Stand::new(over, "quits"), Era::Legacy).await;
        settles(Stand::new(over, "odd"), Era::Legacy).await;
        settles(Stand::new(over, "wordy"), Era::Legacy).await;
    }
}

/// `npx` and what else npm installs is a batch file on Windows, which only a terminal finds by its name.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_starts_by_the_name_a_terminal_knows() {
    let mut s = Stand::new(Over::Stdio, "modern");
    let dir = s.dir.join("node js");
    std::fs::create_dir_all(&dir).unwrap();
    janus_base::testkit::system::start_script(&dir, "npx", &janus_base::testkit::testdata("fake_mcp_eras.py"));
    let McpServer::Stdio { command, args, .. } = &mut s.server else { unreachable!() };
    *command = dir.join("npx").written();
    args.remove(0);
    let b = s.open(None).await.unwrap();
    let said = r#"C:\a b & "c" 100% ^d"#;
    assert_eq!(call(&b, "echo", json!({ "text": said })).await.unwrap(), said);
    b.stop();
}

/// No answer tells nothing: a legacy server that gives none is still found to be one, a modern one
/// that takes its time (a package being downloaded) or failed once is not taken for a legacy one.
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_is_not_taken_for_one() {
    // All stand before one is opened: standing up one over HTTP holds this task until its Python runs, which took GitHub's Intel Mac most
    // of a minute, and the time another has to answer went by with nobody listening.
    let [silent, silent_web, slow, ailing] =
        [(Over::Stdio, "silent"), (Over::Http, "silent"), (Over::Stdio, "slow"), (Over::Http, "ailing")]
            .map(|(over, kind)| Stand::new(over, kind));
    tokio::join!(
        settles(silent, Era::Legacy),
        settles(silent_web, Era::Legacy),
        settles(slow, Era::Modern),
        settles(ailing, Era::Modern),
    );
}

/// `npx` or a remote server brought another version, the definition as it was: the start that
/// finds out works all the same, and says what the server is now.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_changed_is_found_out_again() {
    for over in [Over::Stdio, Over::Http] {
        for (was, now, is) in [
            (Era::Legacy, "modern", Era::Modern),
            (Era::Modern, "legacy", Era::Legacy),
            (Era::Modern, "quits", Era::Legacy),
        ] {
            // Over HTTP a dropped connection is a server that is down, not one that changed.
            if (over, now) == (Over::Http, "quits") {
                continue;
            }
            let s = Stand::new(over, now);
            let b = s.open(Some(was)).await.unwrap_or_else(|e| panic!("{over:?} {was:?} {now}: {e:#}"));
            assert_eq!(b.era(), Some(is), "{over:?} {was:?} {now}");
            assert_eq!(call(&b, "echo", json!({ "text": "hi" })).await.unwrap(), "hi");
            let log = s.logged();
            assert_eq!(times(&log, "server/discover"), 1, "{over:?} {was:?} {now} {log:?}");
            assert_eq!(times(&log, "ran echo"), 1, "{over:?} {was:?} {now} {log:?}");
        }
    }
    // Half the time it has is spent on what it was, the rest finds out.
    let s = Stand::new(Over::Stdio, "silent");
    let b = s.open_within(Some(Era::Modern), 24).await.unwrap();
    assert_eq!(b.era(), Some(Era::Legacy));
}

/// A server of both kinds known as a legacy one goes on as one: nothing makes it fail.
#[tokio::test(flavor = "multi_thread")]
async fn a_legacy_server_that_learned_the_new_way_still_works() {
    for over in [Over::Stdio, Over::Http] {
        let s = Stand::new(over, "both");
        let b = s.open(Some(Era::Legacy)).await.unwrap();
        assert_eq!(b.era(), Some(Era::Legacy));
        assert_eq!(call(&b, "echo", json!({ "text": "hi" })).await.unwrap(), "hi");
    }
}

/// A login that is due, a server that is down and a command that is not there say nothing of how
/// it speaks: said as they are, nothing asked again.
#[tokio::test(flavor = "multi_thread")]
async fn other_failures_are_said_as_they_are() {
    for known in [Era::Legacy, Era::Modern] {
        let first = if known == Era::Modern { "tools/list" } else { "initialize" };
        for (kind, status) in [("login", 401), ("down", 503)] {
            let s = Stand::new(Over::Http, kind);
            let e = s.refuses(Some(known)).await;
            assert_eq!(e.downcast_ref::<Refused>().map(|r| r.status), Some(status), "{e:#}");
            assert!(e.to_string().ends_with(&status.to_string()), "no colon with nothing after it: {e}");
            assert_eq!(s.logged(), ["start", first], "{kind}: asked once, in the way it was known to speak");
        }
    }
    let s = Stand::new(Over::Http, "login");
    let e = s.refuses(None).await;
    let refused = e.downcast_ref::<Refused>().unwrap();
    assert_eq!((refused.status, refused.challenge.as_deref()), (401, Some("Bearer")), "the login is told of");
    assert_eq!(s.logged(), ["start", "server/discover"]);

    let mut s = Stand::new(Over::Stdio, "modern");
    s.server = McpServer::Stdio { command: "janus-no-such-command".into(), args: vec![], env_keys: vec![] };
    for known in [None, Some(Era::Modern)] {
        assert!(format!("{:#}", s.refuses(known).await).contains("janus-no-such-command"));
    }
}

/// A server that shares no version with Janus says which it wants.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_of_versions_janus_does_not_speak_says_which() {
    for over in [Over::Stdio, Over::Http] {
        let s = Stand::new(over, "next");
        for known in [None, Some(Era::Modern), Some(Era::Legacy)] {
            let e = format!("{:#}", s.refuses(known).await);
            assert!(e.contains("2027-03-30") && e.contains("2026-07-28"), "{over:?} {known:?}: {e}");
        }
    }
}

/// What a modern call takes besides the call: arguments repeated in headers, the working directory
/// for a server that asks for it, words for the agent when it asks for the person, and an end to
/// the work when the call is given up.
#[tokio::test(flavor = "multi_thread")]
async fn modern_calls_give_the_server_what_it_needs() {
    for over in [Over::Stdio, Over::Http] {
        let s = Stand::new(over, "modern");
        let b = s.open(None).await.unwrap();
        let tools = b.tools(Duration::from_secs(20)).await.unwrap();
        let marked = tools.iter().any(|t| t["name"] == "badly_marked");
        assert_eq!(marked, over == Over::Stdio, "a tool MCP says to leave out over HTTP: {tools:?}");
        for text in ["plain", " 发布 ", "=?base64?x?="] {
            assert_eq!(call(&b, "region", json!({ "text": text })).await.unwrap(), text, "{over:?}");
        }
        assert_eq!(call(&b, "roots", json!({})).await.unwrap(), janus_base::paths::file_url(&s.dir), "{over:?}");
        let asks = call(&b, "login", json!({})).await.unwrap_err().to_string();
        assert!(asks.contains("Your user name?") && asks.contains("告诉用户"), "{over:?}: {asks}");
        s.logged();
        let hung = b.call_tool("hang", json!({}), Duration::from_secs(1), std::future::pending()).await;
        assert!(hung.unwrap_err().to_string().contains("没有回应"));
        let log = s.dir.join("log");
        until("the server is told", || std::fs::read_to_string(&log).unwrap_or_default().contains("cancelled")).await;
        assert_eq!(call(&b, "echo", json!({ "text": "hi" })).await.unwrap(), "hi", "{over:?}: it goes on");
    }
}

/// An HTTP server upgraded or put back while in use turns the call away before it runs: the call
/// says so, was not run, and leaves the backend to be started again.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_turned_away_by_a_changed_server_did_not_run() {
    for (was, now, is) in [("legacy", "modern", Era::Modern), ("modern", "legacy", Era::Legacy)] {
        let s = Stand::new(Over::Http, was);
        let b = s.open(None).await.unwrap();
        s.becomes(now);
        s.logged();
        let e = call(&b, "echo", json!({ "text": "hi" })).await.unwrap_err();
        assert!(e.is::<TurnedAway>(), "{was} to {now}: {e:#}");
        assert!(!b.usable(), "{was} to {now}");
        assert_eq!(s.logged(), ["tools/call"], "{was} to {now}: asked once, not run");
        let again = s.open(b.era()).await.unwrap();
        assert_eq!(again.era(), Some(is));

        // Turned away as its tools are asked, it says so too. A modern one listed them as it
        // started, and what it just listed is not asked again.
        s.becomes(was);
        if is == Era::Modern {
            tokio::time::sleep(LIST_FRESH).await;
        }
        let e = again.tools_anew(Duration::from_secs(20)).await.unwrap_err();
        assert!(e.is::<TurnedAway>() && !again.usable(), "{now} to {was}: {e:#}");
    }
}

/// The server goes down with a call under way: not made again, and not said to be out of reach, for
/// it may have run; a call made while it is down says that it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_cut_off_is_not_said_to_have_missed_the_server() {
    for kind in ["legacy", "modern"] {
        let mut s = Stand::new(Over::Http, kind);
        let b = s.open(None).await.unwrap();
        s.logged();
        let calling = tokio::spawn({
            let b = b.clone();
            async move { call(&b, "hang", json!({})).await }
        });
        let log = s.dir.join("log");
        until("the call is there", || std::fs::read_to_string(&log).unwrap_or_default().contains("tools/call")).await;
        let mut child = s.child.take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        let cut = format!("{:#}", calling.await.unwrap().unwrap_err());
        assert!(!cut.contains("连不上服务器"), "{kind}: {cut}");
        assert!(cut.contains("连接"), "{kind}: {cut}");
        assert_eq!(s.logged(), ["tools/call"], "{kind}: asked once");
        let down = format!("{:#}", call(&b, "echo", json!({ "text": "hi" })).await.unwrap_err());
        assert!(down.contains("连不上服务器"), "{kind}: {down}");
    }
}

/// The connection drops once the answer began, as it does on Windows when the server is killed: said
/// as it is when no answer began, at once and not when the wait is over, and the call is not made
/// again. The older SSE transport says it too when its stream drops.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_cut_off_in_its_answer_may_have_run() {
    let cut = async |s: &Stand, how: &str| {
        let b = s.open(None).await.unwrap();
        s.logged();
        let e = call(&b, "cut", json!({ "how": how })).await.unwrap_err();
        assert_eq!(e.to_string(), "连接断了，没有收到服务器的回应，它可能已经执行了请求", "{how}: {e:#}");
        assert_eq!(s.logged(), ["tools/call"], "{how}: asked once");
        b
    };
    for kind in ["legacy", "modern"] {
        for how in ["json", "sse", "end"] {
            let b = cut(&Stand::new(Over::Http, kind), how).await;
            assert!(b.usable(), "{kind} {how}: only this call was cut off");
        }
    }
    let mut s = Stand::new(Over::Http, "legacy");
    let McpServer::Http { url, .. } = &s.server else { unreachable!() };
    s.server = McpServer::Sse { url: url.replace("/mcp", "/sse"), header_keys: vec![] };
    let b = cut(&s, "stream").await;
    assert!(!b.usable(), "the next use opens a stream again");
}

/// Added, a server is found out and its card keeps it; changed, it is a revision without a card,
/// found out anew.
#[tokio::test(flavor = "multi_thread")]
async fn the_card_keeps_how_a_server_speaks_for_its_revision() {
    let (old, new) = (Stand::new(Over::Http, "legacy"), Stand::new(Over::Http, "modern"));
    let url = |s: &Stand| match &s.server {
        McpServer::Http { url, .. } => url.clone(),
        other => panic!("{other:?}"),
    };
    let home = old.dir.join("janus");
    let library = crate::testkit::library(&home);
    let save = |at: &Stand| json!({ "name": "eras", "transport": "http", "url": url(at) });
    let warmed = async |id: &str| {
        library.warm_mcp(id);
        let item = library.item(id).unwrap();
        until("it is prepared", || matches!(library.warm_at(id, &item.revision), Some(Warm::Ready { .. }))).await;
        library.card(&item).unwrap()
    };
    let item = library.save_mcp(None, &save(&old)).await.unwrap();
    assert_eq!(warmed(&item.id).await.era, Some(Era::Legacy));

    let moved = library.save_mcp(Some(&item.id), &save(&new)).await.unwrap();
    assert!(library.card(&moved).is_none(), "nothing is known of the new address");
    let card = warmed(&item.id).await;
    assert_eq!((card.era, card.said.title.as_str()), (Some(Era::Modern), "Eras"));
    assert_eq!(times(&new.logged(), "initialize"), 0);

    // A card written before this was kept reads as not found out, and is filled in.
    let mut stored = serde_json::to_value(&card).unwrap();
    stored.as_object_mut().unwrap().remove("era");
    library.remember_card(&moved, &serde_json::from_value(stored).unwrap());
    assert_eq!(library.card(&moved).unwrap().era, None);
    library.note_era(&moved, Some(Era::Modern));
    let filled = library.card(&moved).unwrap();
    assert_eq!((filled.era, filled.tools.len()), (Some(Era::Modern), card.tools.len()));
}
