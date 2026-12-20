//! Pi takes a session's opening when its process starts (docs/interfaces/20261031-acp_integration.md#pi_launch):
//! `pi-acp` declares no HTTP MCP and ignores `session/new`'s servers and `_meta`, so Janus hands the
//! board, the library's skills and the system layer to its launcher instead. The scripted agent
//! behind the stand-in Pi runtime acts as `pi-acp` does (`as_pi` in testdata/fake_acp.py).

use super::*;
use janus_solos::testkit::chat;

/// A chat with an employee on Pi opens the same way, and its first reply is the agent's answer
/// alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_on_pi_answers_without_the_startup_banner() {
    let h = harness("pi-chat", &[("lead", false), ("m1", true)], json!({}));
    on_pi(&h, "m1");
    let id = chat(&h.app.solos, "m1", "你好").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "你好")).await;
    let evs = events(&h.app, &id);
    assert!(no_banner(&evs), "the startup banner is not the agent's words");
    let reply = evs.iter().find(|e| e.kind.as_str() == "member.message").unwrap();
    assert!(reply.text.starts_with("回复："), "{}", reply.text);
    assert!(h.calls().contains("pi launch"), "the chat's session took its opening at launch");
    let _ = std::fs::remove_dir_all(&h.dir);
}
