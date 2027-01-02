//! What a chat channel hears while an answer waits for the model's provider, and when it gives up.

use super::wechat::{connected, ready, said, stand_in};
use crate::agent::waits_tests::WAITING;
use janus_base::testkit::until;
use serde_json::json;

/// What was sent to the person, in order.
fn sent(s: &super::wechat::Shared) -> Vec<String> {
    let text = |m: &serde_json::Value| m["msg"]["item_list"][0]["text_item"]["text"].as_str().unwrap().to_string();
    s.lock().unwrap().sent.iter().map(text).collect()
}

/// Said once however many messages wait, and the answer comes after it; not for a wait over in a moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_wait_is_told_once_and_the_answer_follows() {
    let (url, s) = stand_in().await;
    let app = ready("waits", &url);
    connected(&app, &url, &s).await;
    let go = app.k.cfg.layout.home().join("go");
    let text = format!("{WAITING}\nworking\n{WAITING}\nwait {}", go.display());
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "msgs": [said(1, "me", &text, "c1"), said(2, "me", "还有", "c2")] }));
    until("told", || !sent(&s).is_empty()).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(sent(&s), ["模型的服务商出错了，我在等它恢复，好了就接着做，不用再发一遍。"]);
    std::fs::write(&go, "").unwrap();
    until("answered", || sent(&s).len() == 2).await;
    assert_eq!(sent(&s)[1], "收到");

    let short = format!("{WAITING}\nworking");
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(3, "me", &short, "c3")] }));
    until("answered", || sent(&s).len() == 3).await;
    assert_eq!(sent(&s)[2], "收到");
}

/// What time mends is said there; what the person is to set right is on the Mac, and no address or key
/// goes through the channel.
#[tokio::test(flavor = "multi_thread")]
async fn giving_up_is_told_with_its_reason_when_only_time_helps() {
    let (url, s) = stand_in().await;
    let app = ready("waits-over", &url);
    connected(&app, &url, &s).await;
    let over = r#"fail {"message":"502 <html>","status":502,"passing":true,"tries":9,"reason":"502"}"#;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(1, "me", over, "c1")] }));
    until("told", || sent(&s).len() == 1).await;
    assert_eq!(sent(&s)[0], "这次没能回答：模型的服务商出错了（502）。试了 9 次都没成。这不是你的设置问题，稍后再试。");
    let key = r#"fail {"message":"401 key sk-secret-key-123","status":401,"tries":1,"reason":"401"}"#;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(2, "me", key, "c2")] }));
    until("told", || sent(&s).len() == 2).await;
    assert!(sent(&s)[1].starts_with("这次没能回答，原因写在"), "{:?}", sent(&s));
}
