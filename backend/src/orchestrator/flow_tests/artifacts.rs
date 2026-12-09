//! Artifacts in a run: a chat's agent publishes a page and a new version of it, finds and reads
//! them, and the person's notes on a version come back to it as a message.

use super::chats::{replied, tool_chat};
use super::*;

/// A chat publishes a page with a stylesheet and then a second version; each is on record in its
/// conversation (`artifact.published`), listed and readable, and stored apart, and each opens in
/// the browser at an address of its own. A refused publish records nothing. The person's notes on v1 reach the chat's agent as a message saying which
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

    // The app asks for a version's address; the browser on this Mac opens it without any token,
    // with its type and the sandbox, and nothing outside that version.
    let base = format!("http://{}/api/runs/{}/artifacts/{artifact}", h.app.cfg.addr, c.id);
    let mac = crate::http::as_this_mac(&h.app.cfg.layout);
    let link = |v: u32| {
        let mac = mac.clone();
        let url = format!("{base}/{v}/link");
        async move {
            let r = mac.get(url).send().await.unwrap();
            assert_eq!(r.status(), 200);
            r.json::<Value>().await.unwrap()["path"].as_str().unwrap().to_string()
        }
    };
    let v1 = link(1).await;
    assert!(v1.starts_with(&format!("/artifact/{}/{artifact}/1/", c.id)) && v1.ends_with("/index.html"), "{v1}");
    let folder = v1.trim_end_matches("index.html").to_string();
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let at = |path: &str| format!("http://{}{path}", h.app.cfg.addr);
    let r = browser.get(at(&format!("{folder}css/site.css"))).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let header = |name: &str| r.headers()[name].to_str().unwrap().to_string();
    assert_eq!(header("content-type"), "text/css; charset=utf-8");
    assert!(
        header("content-security-policy").starts_with("sandbox allow-scripts")
            && !header("content-security-policy").contains("same-origin")
    );
    assert_eq!(
        (header("x-content-type-options"), header("referrer-policy")),
        ("nosniff".to_string(), "no-referrer".to_string())
    );
    assert_eq!(r.text().await.unwrap(), "h1{color:red}");
    let page = browser.get(at(&v1)).send().await.unwrap();
    assert!(page.text().await.unwrap().contains("<h1>Q4</h1>"));
    for missing in ["css/missing.css", "..%2F..%2F2%2Findex.html", ".version.json"] {
        assert_eq!(browser.get(at(&format!("{folder}{missing}"))).send().await.unwrap().status(), 404, "{missing}");
    }
    // v1's address opens v1 only: not v2, not another artifact, and a made-up one opens nothing.
    let v2 = link(2).await;
    assert_ne!(v1.replace("/1/", "/2/"), v2, "each version has its own address");
    for forged in [v1.replace("/1/", "/2/"), v1.replace(&artifact, "a0000000000000000"), {
        let token = folder.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
        v1.replace(&token, &"0".repeat(token.len()))
    }] {
        assert_eq!(browser.get(at(&forged)).send().await.unwrap().status(), 404, "{forged}");
    }
    assert_eq!(mac.get(format!("{base}/3/link")).send().await.unwrap().status(), 404, "no v3 yet");
    assert_eq!(browser.get(format!("{base}/1/link")).send().await.unwrap().status(), 401, "without the local token");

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
