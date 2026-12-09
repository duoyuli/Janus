//! Artifacts in a run: a chat's agent publishes a page and a new version of it, finds and reads
//! them, and the person's notes on a version come back to it as a message.

use super::chats::{replied, tool_chat};
use super::*;

/// A chat publishes a page with a stylesheet and then a second version; each is on record in its
/// conversation (`artifact.published`), listed and readable, and stored apart. A refused publish
/// records nothing. The person's notes on v1 reach the chat's agent as a message saying which
/// page and version they are about.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_publishes_versions_and_hears_the_notes() {
    let h = harness("chat-artifacts", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let page = json!({
        "title": "季度报告", "description": "第一版",
        "html": "<link rel=stylesheet href=css/site.css><h1>Q4</h1>",
        "files": [{ "path": "css/site.css", "text": "h1{color:red}" }, { "path": "dot.png", "base64": "iVBORw0KGgo=" }]
    });
    let (text, err) = c.call("publish_artifact", page).await;
    assert!(!err && text.contains("v1"), "{text}");
    let published: Vec<Event> =
        events(&h.app, &c.id).into_iter().filter(|e| e.kind() == EventKind::ArtifactPublished).collect();
    assert_eq!(published.len(), 1);
    let d = published[0].data.clone().unwrap();
    let artifact = d["artifact"].as_str().unwrap().to_string();
    assert_eq!((d["version"].as_u64(), d["title"].as_str(), d["files"].as_u64()), (Some(1), Some("季度报告"), Some(3)));
    assert_eq!(
        (published[0].actor.as_str(), published[0].task.as_deref()),
        ("lead", None),
        "in the chat's conversation"
    );

    let (text, err) =
        c.call("publish_artifact", json!({ "title": "季度报告", "artifact": "a0000000000000000", "html": "x" })).await;
    assert!(err && text.contains("没有 Artifact"), "{text}");
    let (text, err) = c
        .call(
            "publish_artifact",
            json!({ "title": "季度报告", "html": "x", "files": [{ "path": "../up.txt", "text": "" }] }),
        )
        .await;
    assert!(err && text.contains("不行"), "{text}");
    let (text, err) = c
        .call("publish_artifact", json!({ "title": "季度报告", "artifact": artifact, "html": "<h1>Q4 v2</h1>" }))
        .await;
    assert!(!err && text.contains("v2"), "{text}");
    assert_eq!(
        events(&h.app, &c.id).iter().filter(|e| e.kind() == EventKind::ArtifactPublished).count(),
        2,
        "the refused ones are not on record"
    );

    let (text, _) = c.call("list_artifacts", json!({})).await;
    assert!(text.contains(&format!("{artifact} v2")) && text.contains("index.html"), "{text}");
    let (text, _) = c.call("read_artifact", json!({ "artifact": artifact })).await;
    assert_eq!(text, "<h1>Q4 v2</h1>", "the newest version's page");
    let (text, _) =
        c.call("read_artifact", json!({ "artifact": artifact, "version": 1, "path": "css/site.css" })).await;
    assert_eq!(text, "h1{color:red}");
    let (text, err) =
        c.call("read_artifact", json!({ "artifact": artifact, "version": 2, "path": "css/site.css" })).await;
    assert!(err && text.contains("没有文件"), "{text}");
    let (text, err) = c.call("read_artifact", json!({ "artifact": artifact, "version": 1, "path": "dot.png" })).await;
    assert!(err && text.contains("不是文本"), "{text}");

    // The app reads a version's files with their type and the sandbox; nothing outside it.
    let base = format!("http://{}/api/runs/{}/artifacts/{artifact}", h.app.cfg.addr, c.id);
    let mac = crate::http::as_this_mac(&h.app.cfg.layout);
    let r = mac.get(format!("{base}/1/css/site.css")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let header = |name: &str| r.headers()[name].to_str().unwrap().to_string();
    assert_eq!(header("content-type"), "text/css; charset=utf-8");
    assert!(
        header("content-security-policy").starts_with("sandbox allow-scripts")
            && !header("content-security-policy").contains("same-origin")
    );
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert_eq!(r.text().await.unwrap(), "h1{color:red}");
    for missing in ["2/css/site.css", "1/..%2F..%2Fv2%2Findex.html", "1/.version.json", "3/index.html"] {
        let r = mac.get(format!("{base}/{missing}")).send().await.unwrap();
        assert_eq!(r.status(), 404, "{missing}");
    }
    let other = format!("http://{}/api/runs/{}/artifacts/a0000000000000000/1/index.html", h.app.cfg.addr, c.id);
    assert_eq!(mac.get(other).send().await.unwrap().status(), 404);
    let stranger = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(
        stranger.get(format!("{base}/1/index.html")).send().await.unwrap().status(),
        401,
        "without the local token"
    );

    let refused = h.app.artifact_feedback(&c.id, &artifact, 3, "再加一张图").await;
    assert!(matches!(refused, Err(Refused::Invalid(_))), "no v3 was published");
    assert!(matches!(h.app.artifact_feedback(&c.id, &artifact, 1, "  ").await, Err(Refused::Invalid(_))));
    let r = mac
        .post(format!("{base}/feedback"))
        .header("content-type", "application/json")
        .body(json!({ "version": 1, "text": "标题再大一点" }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let said = format!("关于你发布的 Artifact「季度报告」（{artifact} v1），用户的意见：\n标题再大一点");
    wait_until(&h.app, &c.id, "the reply to the notes", |e| replied(e, &said)).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
