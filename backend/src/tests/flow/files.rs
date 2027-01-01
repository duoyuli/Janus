//! What a client reads about a run's conversations and files through the service: the
//! conversation in turns with what sits beside it, the run's diff and documents, the images
//! pasted into it, and the live previews on its event stream. A client without this Mac's disk
//! reads the same, and nothing outside what the run names.

use super::*;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_view::Layout;

pub(super) fn q(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A finished subtask's conversation comes in turns with its plan, commands and edits; its diff
/// reads file by file; and only the run's own files are served.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_serves_its_conversations_and_only_its_files() {
    let h = harness("files", &[("lead", false), ("m1", true)], json!({ "T1": ["rich"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    wait_until(&h.app, &run, "T1's diff", |e| e.iter().any(|e| e.kind == "output.created")).await;

    let view = h.app.pages.record_view(&run, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    let s = &view.sessions["subtask:T1"];
    assert_eq!(s.plan.len(), 2);
    assert!(s.commands.iter().any(|c| c.name == "review" && c.hint == "要审查什么"), "{:?}", s.commands);
    let v = serde_json::to_value(&view).unwrap();
    let rows = v["sessions"]["subtask:T1"]["rows"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["kind"] == "head"), "{rows:?}");
    let edits = rows.iter().find(|r| r["kind"] == "edits").expect("the turn's edits");
    let change = &edits["files"][0]["changes"][0];
    let lines = &v["diffs"][change["seq"].to_string()][change["index"].as_u64().unwrap() as usize]["lines"];
    assert!(lines.as_array().unwrap().iter().any(|l| l["mark"] == "+" && l["text"] == "sdk()"), "{lines}");

    // The suggestions for a draft come from the same conversation.
    let (code, body) = get(&h.app, &format!("/api/runs/{run}/suggest?key=subtask:T1&draft={}", q("/rev"))).await;
    assert_eq!(code, 200, "{body}");
    let s: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(s["rows"][0]["completion"], "/review ");

    let diff = view.state.outputs.iter().find(|a| a.kind.is_diff()).expect("a diff").path.clone();
    let (code, body) = get(&h.app, &format!("/api/runs/{run}/diff?path={}", q(&diff))).await;
    assert_eq!(code, 200, "{body}");
    let files: Value = serde_json::from_str(&body).unwrap();
    assert!(files["files"].as_array().unwrap().iter().any(|f| f["path"] == "pay.js"), "{files}");
    assert!(files["total"] == files["matched"] && files["files"][0]["hunks"].is_array(), "{files}");
    // A diff too long to list whole is searched by path, and its files read one at a time.
    let (_, body) = get(&h.app, &format!("/api/runs/{run}/diff?path={}&q=PAY", q(&diff))).await;
    let found: Value = serde_json::from_str(&body).unwrap();
    assert!(found["matched"] == 1 && found["files"][0]["path"] == "pay.js", "{found}");
    let (_, body) = get(&h.app, &format!("/api/runs/{run}/diff?path={}&q=nothing-like-it", q(&diff))).await;
    let none: Value = serde_json::from_str(&body).unwrap();
    assert!(none["matched"] == 0 && none["total"] == files["total"], "{none}");
    let pay = found["files"][0]["id"].as_u64().unwrap();
    let (code, body) = get(&h.app, &format!("/api/runs/{run}/diff?path={}&file={pay}", q(&diff))).await;
    let one: Value = serde_json::from_str(&body).unwrap();
    assert!(code == 200 && one["file"]["hunks"] == found["files"][0]["hunks"], "{body}");
    let (code, _) = get(&h.app, &format!("/api/runs/{run}/diff?path={}&file=9999", q(&diff))).await;
    assert_eq!(code, 404, "a file the diff does not have");
    let (code, body) = get(&h.app, &format!("/api/runs/{run}/doc?path={}", q(&diff))).await;
    assert_eq!(code, 200, "an output reads as a document: {body}");

    // Nothing else: a file of the working directory no event names, the database, a file elsewhere, and
    // a run's file asked for as another run's.
    let db = h.app.k.cfg.layout.db().written();
    let readme = h.repo.join("README.md").written();
    let elsewhere = std::env::current_exe().unwrap().written();
    for path in [&readme, &db, &elsewhere] {
        let (code, _) = get(&h.app, &format!("/api/runs/{run}/doc?path={}", q(path))).await;
        assert_eq!(code, 403, "{path}");
        let (code, _) = get(&h.app, &format!("/api/runs/{run}/image?path={}", q(path))).await;
        assert_eq!(code, 403, "{path}");
        let (code, _) = get(&h.app, &format!("/api/runs/{run}/diff?path={}", q(path))).await;
        assert_eq!(code, 403, "{path}");
    }
    let (code, _) = get(&h.app, &format!("/api/runs/nope/diff?path={}", q(&diff))).await;
    assert_eq!(code, 404);
    let (code, _) = get(&h.app, "/api/runtimes/..%2F..%2Fjanus/log").await;
    assert_eq!(code, 404, "a runtime Janus does not run has no log");

    // A document someone mentions is the run's to read, and so is what it links to; nothing else.
    // In the run's own working copy, as a goal on a Git repository works.
    let work = PathBuf::from(&view.state.run.workdir).real_path().unwrap();
    std::fs::write(work.join("notes.md"), "# 笔记\n\n![截图](shot.png)\n\n见 [另一份](other%20doc.md#细节)\n").unwrap();
    std::fs::write(work.join("shot.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();
    std::fs::write(work.join("other doc.md"), "另一份").unwrap();
    let notes = work.join("notes.md").written();
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": format!("看看 {notes}") }));
    wait_until(&h.app, &run, "the message", |e| has(e, "user.message")).await;
    let view = h.app.pages.record_view(&run, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    assert!(view.docs.iter().any(|d| d.path == notes), "{:?}", view.docs);
    let (code, body) = get(&h.app, &format!("/api/runs/{run}/doc?path={}", q(&notes))).await;
    assert!(code == 200 && body.starts_with("# 笔记"), "{code} {body}");
    let asset = |p: &Path| format!("/api/runs/{run}/doc/asset?doc={}&path={}", q(&notes), q(&p.written()));
    assert_eq!(get(&h.app, &asset(&work.join("shot.png"))).await.0, 200, "a picture it shows");
    assert_eq!(get(&h.app, &asset(&work.join("other doc.md"))).await.1, "另一份", "a document it links to");
    assert_eq!(get(&h.app, &asset(&work.join("README.md"))).await.0, 403, "a file it does not link to");

    // A link names its whole file, spaces and all: what it leads to reads, in what is said and in a document,
    // and nothing a link is not to: a file beside it, one of no document's kind, one of Janus's own.
    for name in ["周 报.md", "周 报 2.md", "没 提到.md", "名 单.txt"] {
        std::fs::write(work.join(name), name).unwrap();
    }
    let kept = h.app.k.cfg.layout.home().join("不 给.md");
    std::fs::write(&kept, "Janus 自己的").unwrap();
    let said =
        format!("[周报](周 报.md)、[目录](目 录.md)、[名单](名 单.txt)、[别处](<{}>)，没 提到.md", kept.written());
    std::fs::write(work.join("目 录.md"), "[二](周 报 2.md)").unwrap();
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": said }));
    let doc = |p: &Path| format!("/api/runs/{run}/doc?path={}", q(&p.written()));
    wait_until(&h.app, &run, "the links", |e| e.iter().any(|e| e.text.contains("周 报.md"))).await;
    assert_eq!(get(&h.app, &doc(&work.join("周 报.md"))).await, (200, "周 报.md".to_string()));
    for refused in [work.join("没 提到.md"), work.join("名 单.txt"), work.join("周 报 2.md"), kept] {
        assert_eq!(get(&h.app, &doc(&refused)).await.0, 403, "{}", refused.display());
    }
    let from_list = |p: &str| {
        format!(
            "/api/runs/{run}/doc/asset?doc={}&path={}",
            q(&work.join("目 录.md").written()),
            q(&work.join(p).written())
        )
    };
    assert_eq!(get(&h.app, &from_list("周 报 2.md")).await.0, 200, "a document it links to");
    assert_eq!(get(&h.app, &from_list("没 提到.md")).await.0, 403, "a document it does not link to");

    // A review of the diff comes back as one message in the run's language.
    let line = files["files"][0]["hunks"][0]["lines"][0]["id"].clone();
    let r = mac(&h.app)
        .post(format!("http://{}/api/runs/{run}/diff/message", h.app.k.cfg.addr))
        .header("content-type", "application/json")
        .body(
            json!({ "path": diff, "summary": "整体可以", "comments": [{ "line": line, "text": "看一下" }] })
                .to_string(),
        )
        .send()
        .await
        .unwrap();
    let body: Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
    let text = body["text"].as_str().unwrap().to_string();
    assert!(text.starts_with("对 T1 的改动（") && text.contains("看一下"), "{text}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The run's stream sends each conversation's whole preview as it changes, and null once the
/// record holds what it previewed; each frame names the newest event it goes with.
#[tokio::test(flavor = "multi_thread")]
async fn the_stream_sends_each_conversations_preview() {
    let h = harness("previews", &[("lead", false), ("m1", true)], json!({ "T1": ["done"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let last = events(&h.app, &run).last().unwrap().seq;
    let mut stream = mac(&h.app)
        .get(format!("http://{}/api/runs/{run}/stream?after={last}", h.app.k.cfg.addr))
        .send()
        .await
        .unwrap();
    // The stream is open once its first keep-alive or event could come; give it a moment.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let frame = json!({ "kind": "say", "actor": "m1", "subtask": "T1", "attempt": 1, "seq": last, "text": "正在写", "thought": "" });
    h.app.k.live.send(janus_model::session::Live { run: run.clone(), data: frame }).unwrap();
    let mut seen = String::new();
    while !seen.contains("正在写") {
        let chunk = tokio::time::timeout(Duration::from_secs(5), stream.chunk()).await.unwrap().unwrap().unwrap();
        seen.push_str(&String::from_utf8_lossy(&chunk));
    }
    let data = seen.lines().find(|l| l.starts_with("data:") && l.contains("previews")).unwrap();
    let f: Value = serde_json::from_str(data.trim_start_matches("data:").trim()).unwrap();
    assert_eq!(f["previews"]["subtask:T1"]["text"], "正在写");
    assert_eq!(f["previews"]["member:m1"]["text"], "正在写");
    assert_eq!(f["seq"], last, "the newest event sent when the frame went out");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A backlog the stream cannot read is refused, not sent as nothing: the stream would go on from
/// the newest event and the client would never see the ones it missed.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_whose_backlog_cannot_be_read_is_refused() {
    let h = harness("stream-unread", &[("lead", false), ("m1", true)], json!({ "T1": ["done"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let url = format!("http://{}/api/runs/{run}/stream?after=0", h.app.k.cfg.addr);
    h.app
        .k.db
        .conn().execute_batch(&format!("INSERT INTO events (record_id, seq, ts, type, actor, text, owner) VALUES ('{run}', 100000, 'not a time', 'run.note', 'janus', '', 'run')"))
        .unwrap();
    let refused = mac(&h.app).get(&url).send().await.unwrap();
    assert_eq!(refused.status(), 400, "an unreadable backlog is not an empty one");
    h.app.k.db.conn().execute_batch(&format!("DELETE FROM events WHERE record_id = '{run}' AND seq = 100000")).unwrap();
    let ok = mac(&h.app).get(&url).send().await.unwrap();
    assert_eq!(ok.status(), 200);
    drop(ok);
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A goal run is read under `/api/runs/{id}` and a chat, a Solo, under `/api/solos/{id}`: each
/// prefix answers only for its own records (the other's are not found there, to read or to
/// delete), a chat's proposal is under `/api/chats/{id}`, and each list has only its own.
#[tokio::test(flavor = "multi_thread")]
async fn runs_and_solos_are_each_reached_under_their_own_prefix() {
    let h = harness("owners", &[("lead", false), ("m1", true)], json!({}));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let chat =
        h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    for (path, code) in [
        (format!("/api/runs/{run}/view"), 200),
        (format!("/api/solos/{run}/view"), 404),
        (format!("/api/solos/{chat}/view"), 200),
        (format!("/api/runs/{chat}/view"), 404),
        (format!("/api/runs/{chat}/stream"), 404),
        (format!("/api/chats/{chat}/proposal"), 200),
        (format!("/api/chats/{run}/proposal"), 404),
    ] {
        assert_eq!(get(&h.app, &path).await.0, code, "{path}");
    }
    let deleted = mac(&h.app).delete(format!("http://{}/api/runs/{chat}", h.app.k.cfg.addr)).send().await.unwrap();
    assert_eq!(deleted.status(), 404, "a chat is not deleted as a run");
    assert!(h.app.k.db.record(&chat).unwrap().is_some());
    let _ = std::fs::remove_dir_all(&h.dir);
}
