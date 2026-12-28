//! The helper as the service starts it: the program `janus-code-mode` this package builds, given a
//! script and its limits on stdin, asking for each tool call on stdout and answered on stdin.
//! Being an integration test, it also has `cargo test` build `target/debug/janus-code-mode`, which
//! the tests of other packages that run a script end to end use (`janus_code_mode::testkit`).

use anyhow::anyhow;
use janus_base::process::Start;
use janus_base::sys::RealPath;
use janus_code_mode::{Limits, Script, run};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const HELPER: &str = env!("CARGO_BIN_EXE_janus-code-mode");

/// The wire protocol line by line.
#[test]
fn the_helper_asks_for_each_call_and_says_what_the_script_came_to() {
    let mut child = Command::new(HELPER).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).start().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let start = r#"{"script":{"code":"const r = await tools.echo({x: 1}); return r.x + 1;","args":null,"tools":["echo"],"skills":[]},"limits":{"calls":100,"at_once":8,"max":40000,"heap":536870912,"wait":5000}}"#;
    writeln!(stdin, "{start}").unwrap();
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let said: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(said, json!({ "call": { "id": 1, "name": "echo", "args": { "x": 1 } } }));
    writeln!(stdin, r#"{{"id":1,"res":{{"content":[{{"type":"text","text":"{{\"x\": 1}}"}}]}}}}"#).unwrap();
    line.clear();
    out.read_line(&mut line).unwrap();
    let said: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(said, json!({ "done": { "content": [{ "type": "text", "text": "2" }], "isError": false } }));
    assert!(child.wait().unwrap().success());
}

/// A helper given no script says why on stderr and exits with 2.
#[test]
fn a_helper_given_no_script_exits_with_2() {
    let mut child = Command::new(HELPER)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .start()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "not json").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("janus-code-mode: "), "{out:?}");
}

/// `run` end to end: the real helper, its calls run here, at most `at_once` at a time.
#[tokio::test]
async fn runs_a_script_in_the_helper() {
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let (r, m) = (running.clone(), most.clone());
    let script = Script {
        code: "const rs = await Promise.all([1, 2, 3, 4, 5].map((n) => tools.math__double({n}))); console.log('sum'); return rs.reduce((a, b) => a + Number(b), 0);".into(),
        args: None,
        tools: vec!["math__double".into()],
        skills: vec![],
    };
    let limits = Limits { at_once: 2, ..Limits::DEFAULT };
    let res = run(Path::new(HELPER), script, limits, move |name, args| {
        let (r, m) = (r.clone(), m.clone());
        async move {
            assert_eq!(name, "math__double");
            let now = r.fetch_add(1, Ordering::SeqCst) + 1;
            m.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(20)).await;
            r.fetch_sub(1, Ordering::SeqCst);
            Ok(json!({ "content": [{ "type": "text", "text": (args["n"].as_i64().unwrap() * 2).to_string() }] }))
        }
    })
    .await;
    assert_eq!(res["isError"], false, "{res}");
    assert_eq!(res["content"][0]["text"], "sum\n30");
    assert_eq!(most.load(Ordering::SeqCst), 2, "at most at_once calls at a time");

    // An unknown tool's error is the script's to catch.
    let script = Script { code: "await tools.nope();".into(), args: None, tools: vec![], skills: vec![] };
    let res =
        run(
            Path::new(HELPER),
            script,
            Limits::DEFAULT,
            |name, _| async move { Err(anyhow!("no tool is called {name}")) },
        )
        .await;
    assert!(res["content"][0]["text"].as_str().unwrap().contains("no tool is called nope"), "{res}");
}

/// `testkit::helper` finds the same program from a test binary.
#[test]
fn the_testkit_finds_the_helper() {
    assert_eq!(janus_code_mode::testkit::helper().real_path().unwrap(), Path::new(HELPER).real_path().unwrap());
}
