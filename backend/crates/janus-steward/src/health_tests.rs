//! What the steward says of Janus itself: what the person has to know once, and nothing while all is
//! well or they are at it themselves.

use super::*;
use crate::connectors::Fault;
use crate::store::channels::{Lapsed, OutboxKind};
use crate::testkit::link_wechat;
use crate::tests::{folder, ready};
use janus_agents::quota::account::{AgentQuota, QuotaWindow, Refused};
use janus_agents::testkit::test_agent;
use janus_store::{ConfigKind, Setting};
use serde_json::{Value, json};
use std::sync::Arc;

const HOUR: i64 = 60 * MINUTE;

fn agent(app: &Steward, extra: Value) {
    let mut a = test_agent("cx", "codex", json!({ "name": "Codex" }));
    a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    app.k.db.put_config(ConfigKind::Agent, "cx", &a, 1).unwrap();
}

fn window(minutes: i64, used: u32, resets_in: i64) -> QuotaWindow {
    let resets_at = Some(now_ms() + resets_in);
    QuotaWindow { of: None, label: String::new(), minutes, used: Some(used), resets_at, state: None }
}

fn reports(app: &Steward, windows: Vec<QuotaWindow>, refused: Option<Refused>) {
    let q = AgentQuota { id: "cx".into(), read_at: now_ms(), windows, refused };
    app.k.db.put(&q, now_ms()).unwrap();
}

/// What the person was told, oldest first, after a look at Janus now.
fn told(app: &Steward) -> Vec<String> {
    app.tell_troubles().unwrap();
    let all = app.k.db.messages(0).unwrap().into_iter();
    all.filter(|m| m.kind == MessageKind::Trouble).map(|m| m.text).collect()
}

/// `ms` go by with Janus running: what is kept began that much earlier, and the windows told of end
/// that much earlier.
fn age(app: &Steward, ms: i64) {
    janus_kernel::testkit::time_passes(&app.k, ms);
    kept_since(app, ms);
}

/// `ms` go by on the clock alone, as over a night the Mac slept or Janus was closed.
fn kept_since(app: &Steward, ms: i64) {
    let sql = "UPDATE steward_troubles SET since = since - ?1, until = until - ?1";
    app.k.db.conn().execute(sql, [ms]).unwrap();
}

fn collected(app: &Steward, id: &str, outcome: Outcome) {
    app.state.collected.lock().unwrap().insert(id.into(), Collected { at: now_ms(), outcome });
}

fn failed(error: &str, fault: Fault) -> Outcome {
    Outcome::Failed { error: Arc::new(anyhow::anyhow!(error.to_string())), fault }
}

/// All is well, or nothing is set up: nothing is said, however often it looks.
#[tokio::test]
async fn nothing_is_said_while_all_is_well() {
    let (app, d) = ready("health-well");
    assert!(told(&app).is_empty(), "no Agent, no source");
    agent(&app, json!({}));
    reports(&app, vec![window(300, 40, HOUR)], None);
    let notes = d.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let id = folder(&app, &notes);
    collected(&app, &id, Outcome::Went);
    assert!(told(&app).is_empty() && told(&app).is_empty());
    assert!(app.k.db.troubles().unwrap().is_empty());
}

/// Told once, over a restart and a cleared conversation too; again once it was right in between.
#[tokio::test]
async fn an_expired_sign_in_is_told_once_until_it_is_right_again() {
    let (app, _d) = ready("health-sign-in");
    agent(&app, json!({ "signedOutAt": 5 }));
    let first = told(&app);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("Codex 没有登录") && first[0].contains("设置 › Agent"), "{first:?}");
    assert_eq!(told(&app), first);
    janus_store::testkit::detach(&app.k.db);
    let app = crate::testkit::steward(app.k.cfg.layout.home());
    assert_eq!(told(&app), first, "started again");
    app.k.db.clear_conversation().unwrap();
    assert!(told(&app).is_empty(), "cleared: not said anew");
    // The person checks it: neither right nor wrong yet.
    agent(&app, json!({ "signedOutAt": 5, "status": "checking", "checkStartedAt": 6 }));
    assert!(told(&app).is_empty());
    agent(&app, json!({ "signedOutAt": 5 }));
    assert!(told(&app).is_empty(), "the check was cut off: the same trouble");
    agent(&app, json!({}));
    assert!(told(&app).is_empty());
    agent(&app, json!({ "signedOutAt": 9 }));
    assert_eq!(told(&app).len(), 1, "it expired anew");
}

/// What the person is at, or saw themselves, is not said back to them.
#[tokio::test]
async fn what_the_person_is_at_is_not_told() {
    let (app, _d) = ready("health-at-it");
    let login = |state: &str| json!({ "auth": "chatgpt", "login": { "state": state, "at": 1 } });
    let mut never = login("cancelled");
    never["status"] = json!("unchecked");
    for at in [
        never,
        login("running"),
        login("cancelled"),
        login("failed"),
        login("timeout"),
        json!({ "status": "unchecked" }),
        json!({ "status": "checking", "checkStartedAt": 1 }),
        json!({ "status": "error", "error": "401 unauthorized", "errorLog": "" }),
    ] {
        agent(&app, at.clone());
        assert!(told(&app).is_empty(), "{at}");
    }
    // Signed in and checked before, its credentials are gone.
    agent(&app, login("done"));
    assert_eq!(told(&app).len(), 1);
    // The check Janus made itself after an upgrade: nobody saw it fail.
    agent(&app, json!({ "status": "error", "error": "401 unauthorized", "errorLog": "", "checkedByJanus": true }));
    let all = told(&app);
    assert!(all.len() == 2 && all[1].contains("升级后重新检查 Codex"), "{all:?}");
}

/// Almost used up is told once for each window, several at once in one line; then used up once; and
/// the next window anew.
#[tokio::test]
async fn a_quota_is_told_almost_used_up_and_used_up_once_a_window() {
    let (app, _d) = ready("health-quota");
    agent(&app, json!({}));
    reports(&app, vec![window(300, 89, 2 * HOUR), window(7 * 24 * 60, 50, 50 * HOUR)], None);
    assert!(told(&app).is_empty(), "89% is not yet");
    reports(&app, vec![window(300, 92, 2 * HOUR), window(7 * 24 * 60, 95, 50 * HOUR)], None);
    let all = told(&app);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].starts_with("Codex 的额度快用完了：5 小时还剩 8%，"), "{all:?}");
    assert!(all[0].contains("重置；每周还剩 5%，") && !all[0].contains('\n'), "{all:?}");
    // More used of the same windows, the reset time off by seconds, or less counted: no news.
    reports(&app, vec![window(300, 97, 2 * HOUR + 3000), window(7 * 24 * 60, 60, 50 * HOUR)], None);
    assert_eq!(told(&app).len(), 1);
    reports(&app, vec![window(300, 97, 2 * HOUR), window(7 * 24 * 60, 96, 50 * HOUR)], None);
    assert_eq!(told(&app).len(), 1);
    // While it is checked again its quota is not read: neither right again nor news after.
    agent(&app, json!({ "status": "checking", "checkStartedAt": 1 }));
    assert_eq!(told(&app).len(), 1);
    agent(&app, json!({}));
    assert_eq!(told(&app).len(), 1);
    // Used up: once, whether the report or a refused turn says so first.
    reports(&app, vec![window(300, 100, 2 * HOUR), window(7 * 24 * 60, 96, 50 * HOUR)], None);
    let all = told(&app);
    assert!(all.len() == 2 && all[1].starts_with("Codex 的额度用完了：5 小时用完了，"), "{all:?}");
    agent(&app, json!({ "outOfQuotaAt": now_ms() }));
    assert_eq!(told(&app).len(), 2);
    // The window reset, and the new one is short again.
    agent(&app, json!({}));
    age(&app, 3 * HOUR);
    reports(&app, vec![window(300, 3, 5 * HOUR), window(7 * 24 * 60, 96, 47 * HOUR)], None);
    assert_eq!(told(&app).len(), 2, "the new window has plenty, the week is the same");
    reports(&app, vec![window(300, 91, 4 * HOUR), window(7 * 24 * 60, 96, 47 * HOUR)], None);
    let all = told(&app);
    assert!(all.len() == 3 && all[2].contains("5 小时还剩 9%") && !all[2].contains("每周"), "{all:?}");
}

/// A turn refused with a reset time already past stays one trouble.
#[tokio::test]
async fn a_refusal_whose_time_passed_is_not_told_again() {
    let (app, _d) = ready("health-refused");
    let now = now_ms();
    agent(&app, json!({ "outOfQuotaAt": now }));
    reports(&app, vec![], Some(Refused { at: now, resets_at: now - 3 * HOUR }));
    assert_eq!(told(&app).len(), 1);
    assert_eq!(told(&app).len(), 1);
    // An Agent that reports nothing is not guessed about, only its refusal is said.
    app.k.db.delete_config(AgentQuota::KIND, "cx").unwrap();
    assert_eq!(told(&app).len(), 1);
}

/// Out of quota days ago and reset since, as an upgrade may find an Agent not used meanwhile: that is
/// no news. Used up again, it is.
#[tokio::test]
async fn a_quota_that_reset_since_is_not_told() {
    let (app, _d) = ready("health-quota-old");
    let ran_out = now_ms() - 72 * HOUR;
    agent(&app, json!({ "outOfQuotaAt": ran_out }));
    let quota = |windows, refused| {
        let q = AgentQuota { id: "cx".into(), read_at: ran_out, windows, refused };
        app.k.db.put(&q, now_ms()).unwrap();
    };
    quota(vec![], Some(Refused { at: ran_out, resets_at: ran_out + 5 * HOUR }));
    assert!(told(&app).is_empty(), "it gave the time as it refused");
    quota(vec![window(300, 100, -67 * HOUR), window(7 * 24 * 60, 60, 50 * HOUR)], None);
    assert!(told(&app).is_empty(), "its window used up is over");
    quota(vec![window(300, 100, -67 * HOUR), window(7 * 24 * 60, 100, 50 * HOUR)], None);
    let all = told(&app);
    assert!(all.len() == 1 && all[0].contains("每周用完了"), "the week is not: {all:?}");
    quota(vec![], None);
    agent(&app, json!({}));
    told(&app);
    agent(&app, json!({ "outOfQuotaAt": ran_out }));
    assert_eq!(told(&app).len(), 2, "one that never told when it resets may still be out");
}

/// Out of quota as a run's message just said is not said a second time.
#[tokio::test]
async fn what_a_run_told_of_a_quota_is_not_told_again() {
    let (app, _d) = ready("health-quota-run");
    let now = now_ms();
    app.k
        .db
        .conn()
        .execute_batch(&format!(
            "INSERT INTO events (record_id, owner, seq, ts, type, actor, text, data)
               VALUES ('r', 'run', 1, {now}, 'quota.ran_out', 'janus', '', '{{\"agent\":\"cx\"}}');
             INSERT INTO steward_team_messages (message, run_id, seq, kind, n) VALUES ('m', 'r', 1, 'out_of_quota', 1);"
        ))
        .unwrap();
    agent(&app, json!({ "outOfQuotaAt": now }));
    assert!(told(&app).is_empty());
    agent(&app, json!({}));
    told(&app);
    agent(&app, json!({ "outOfQuotaAt": now + HOUR }));
    assert_eq!(told(&app).len(), 1, "another time it ran out");
}

/// Signed out as a chat's message just said is not said a second time. A chat with another Agent, or one that
/// failed otherwise, says nothing of this one, and another time it is signed out is told again.
#[tokio::test]
async fn what_a_chat_told_of_a_sign_in_is_not_told_again() {
    use janus_kernel::testkit::TestRecords;
    use janus_model::record::{RecordKind, SoloKind};
    let (app, _d) = ready("health-signed-out-chat");
    let now = now_ms();
    let failed = |chat: &str, agent: &str, error: &str| {
        let snapshot = json!({ "members": [{ "id": "lead", "agent": agent }] });
        app.k.db.insert_record(chat, RecordKind::Solo(SoloKind::Chat), "查一下", "/tmp", &snapshot, now).unwrap();
        let sql = "INSERT INTO events (record_id, owner, seq, ts, type, actor, text, data)
                     VALUES (?1, 'solo', 1, ?2, 'run.failed', 'janus', '', json_object('error', ?3))";
        app.k.db.conn().execute(sql, rusqlite::params![chat, now, error]).unwrap();
        let sql = "INSERT INTO steward_team_messages (message, run_id, seq, kind, n)
                     VALUES (?1, ?1, 1, 'failed', (SELECT COUNT(*) + 1 FROM steward_team_messages))";
        app.k.db.conn().execute(sql, [chat]).unwrap();
    };
    let signed_out = |at: i64| agent(&app, json!({ "signedOutAt": at }));
    failed("c-other", "claude", "Authentication required");
    failed("c-broke", "cx", "broken pipe");
    signed_out(now);
    assert_eq!(told(&app).len(), 1, "neither said so");
    agent(&app, json!({}));
    told(&app);
    failed("c-said", "cx", "Authentication required");
    signed_out(now);
    assert_eq!(told(&app).len(), 1, "it said so");
    agent(&app, json!({}));
    told(&app);
    signed_out(now + HOUR);
    assert_eq!(told(&app).len(), 2, "another time");
}

/// A source out of reach is told of once it lasted an hour; right again before, never. After a
/// restart nobody knows how it is until it is collected: what was told stays told.
#[tokio::test]
async fn a_source_out_of_reach_is_told_once_it_lasts() {
    let (app, d) = ready("health-source");
    let notes = d.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let id = folder(&app, &notes);
    let down = || failed("connection refused", Fault::Down);
    collected(&app, &id, down());
    assert!(told(&app).is_empty(), "it may pass");
    collected(&app, &id, Outcome::Went);
    age(&app, 2 * HOUR);
    assert!(told(&app).is_empty(), "it passed");
    collected(&app, &id, down());
    told(&app);
    age(&app, 2 * HOUR);
    let all = told(&app);
    assert!(all.len() == 1 && all[0].contains("notes"), "{all:?}");
    app.state.collected.lock().unwrap().clear();
    told(&app);
    collected(&app, &id, down());
    assert_eq!(told(&app).len(), 1, "the same trouble after a restart");
    app.update_steward_source(&id, crate::testkit::typed(json!({ "enabled": false }))).unwrap();
    assert_eq!(told(&app).len(), 1);
    assert!(app.k.db.troubles().unwrap().is_empty(), "paused by the person: nothing is wrong");
}

/// A night the Mac slept through is not a night the source was out of reach: it lasts from when Janus
/// was opened again.
#[tokio::test]
async fn what_was_down_before_the_mac_slept_is_not_told_as_it_wakes() {
    let (app, d) = ready("health-slept");
    let notes = d.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let id = folder(&app, &notes);
    collected(&app, &id, failed("connection refused", Fault::Down));
    assert!(told(&app).is_empty());
    kept_since(&app, 9 * HOUR);
    assert!(told(&app).is_empty(), "Janus was only just opened");
    age(&app, 2 * HOUR);
    assert_eq!(told(&app).len(), 1, "still out of reach");
}

/// An account whose sign-in expired is told of at once, by its name and where to sign in; paused or
/// deleted by the person, there is nothing to say.
#[tokio::test]
async fn an_account_signed_out_is_told_at_once() {
    let (app, _d) = ready("health-account");
    let source = Source {
        id: "gh".into(),
        name: String::new(),
        enabled: true,
        reads: crate::Reads::Connector(crate::connectors::Connector::sample(crate::connectors::Preset::Github)),
        created_at: 1,
    };
    app.k.db.put(&source, 1).unwrap();
    collected(&app, "gh", failed("401 Unauthorized", Fault::Login));
    let all = told(&app);
    assert!(all.len() == 1 && all[0].contains("GitHub") && all[0].contains("登录"), "{all:?}");
    assert_eq!(told(&app), all);
    let line = || app.janus_lines(Lang::Zh).unwrap().into_iter().find(|x| x.contains("- 信息源 GitHub · ")).unwrap();
    let signed_out = line();
    assert!(signed_out.contains("登录"), "{signed_out}");
    // After a restart the reason is not kept; with no credentials, it is not collected again either.
    collected(&app, "gh", Outcome::CameToNothing);
    assert_eq!((line(), told(&app)), (signed_out.clone(), all.clone()), "still told of, once");
    // Signed out by the person: nothing to tell them, but asked, it is what keeps it from being read.
    app.sign_out_connector("gh").unwrap();
    assert_eq!((line(), told(&app)), (signed_out, all.clone()));
    app.k.db.put(&Source { enabled: false, ..source }, 2).unwrap();
    assert_eq!(told(&app), all);
    assert!(app.janus_lines(Lang::Zh).unwrap().join("\n").contains("用户暂停了"));
}

/// The wiki's sync that needs the person is told of; once it went well and failed again, anew. Not
/// tried since Janus started, nobody knows.
#[tokio::test]
async fn a_wiki_that_does_not_sync_is_told_once() {
    let (app, _d) = ready("health-sync");
    let mut s = app.steward_settings().unwrap();
    s.wiki_remote = Some("https://git.example.com/me/w.git".into());
    app.k.db.put_app_setting(&s, 1).unwrap();
    let ended = |why: Option<&str>| app.state.wiki_sync.state.lock().unwrap().ended(why);
    assert!(told(&app).is_empty(), "not tried yet");
    let refused = "fatal: Authentication failed for 'https://me:hunter2@git.example.com/me/w.git'";
    ended(Some(refused));
    let all = told(&app);
    assert!(all.len() == 1 && all[0].starts_with("Wiki 没能同步："), "{all:?}");
    assert!(!all[0].contains("hunter2"), "{all:?}");
    assert_eq!(told(&app).len(), 1);
    ended(None);
    assert_eq!(told(&app).len(), 1);
    ended(Some(refused));
    assert_eq!(told(&app).len(), 2);
    // A network that is down for a while is not.
    ended(None);
    told(&app);
    let offline =
        "fatal: unable to access 'https://git.example.com/me/w.git/': Could not resolve host: git.example.com";
    ended(Some(offline));
    assert_eq!(told(&app).len(), 2, "it may pass");
    age(&app, 2 * HOUR);
    assert_eq!(told(&app).len(), 3, "it lasts");
}

/// Several at once are one message, to WeChat too; what is right by the time it could go does not.
#[tokio::test]
async fn several_are_one_message_and_wechat_gets_it_while_it_is_so() {
    let (app, _d) = ready("health-wechat");
    link_wechat(&app);
    agent(&app, json!({ "signedOutAt": 5, "outOfQuotaAt": 5 }));
    let all = told(&app);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].starts_with("Janus 有 2 件事要你知道：\n- ") && all[0].lines().count() == 3, "{all:?}");
    let id = app.k.db.messages(0).unwrap().pop().unwrap().id;
    let (kind, m) = app.k.db.outbox_to_go(&id, ChannelKind::Wechat).unwrap().expect("waits to go to WeChat");
    assert_eq!((kind, m.text), (OutboxKind::Trouble, all[0].clone()));
    assert!(app.trouble_current(&id).unwrap());
    agent(&app, json!({}));
    assert!(!app.trouble_current(&id).unwrap(), "right again: not sent");
}

/// WeChat lapsed for good is said in the app alone, and nothing told then waits for the next
/// connection. Paused for its hour, it may come back.
#[tokio::test]
async fn wechat_lapsed_for_good_is_told_in_the_app_only() {
    let (app, _d) = ready("health-lapsed");
    link_wechat(&app);
    let lapse = |how| {
        let mut link = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap();
        link.lapse = Some(Lapsed { how, at: 1 });
        app.k.db.put_channel_link(&link).unwrap();
    };
    lapse(Lapse::Paused);
    assert!(told(&app).is_empty());
    lapse(Lapse::Stopped);
    let all = told(&app);
    assert!(all.len() == 1 && all[0].contains("重新扫码"), "{all:?}");
    let id = app.k.db.messages(0).unwrap().pop().unwrap().id;
    assert!(app.k.db.outbox_to_go(&id, ChannelKind::Wechat).unwrap().is_none());
}

/// No consent, nothing told; all the steward's data deleted, nothing kept.
#[tokio::test]
async fn nothing_is_told_without_consent() {
    let (app, _d) = ready("health-consent");
    agent(&app, json!({ "signedOutAt": 5 }));
    app.steward_consent(crate::testkit::typed(json!({ "agree": false }))).unwrap();
    app.steward_tick().await.unwrap();
    assert!(app.k.db.messages(0).unwrap().is_empty());
    told(&app);
    app.k.db.forget_steward().unwrap();
    assert!(app.k.db.troubles().unwrap().is_empty());
}

/// The overview's part on Janus says of each how it stands and where to put it right.
#[tokio::test]
async fn the_overview_says_how_janus_is() {
    let (app, _d) = ready("health-lines");
    let none = app.janus_lines(Lang::Zh).unwrap().join("\n");
    assert!(none.contains("还没有接入 Agent") && none.contains("微信 · 没有连接"), "{none}");
    agent(&app, json!({}));
    reports(&app, vec![window(300, 37, HOUR)], None);
    let well = app.janus_lines(Lang::Zh).unwrap().join("\n");
    assert!(
        well.contains("- Agent Codex · 可用 · 额度：5 小时 用了 37%，") && well.contains("Codex 的运行组件"),
        "{well}"
    );
    agent(&app, json!({ "status": "error", "error": "401 unauthorized", "errorLog": "secret log" }));
    let broken = app.janus_lines(Lang::Zh).unwrap().join("\n");
    assert!(broken.contains("Codex 没有登录") && broken.contains("设置 › Agent"), "{broken}");
    assert!(!broken.contains("secret log"), "the log stays in the settings: {broken}");
}

/// Nothing a credential could be in goes to the model or to WeChat.
#[test]
fn credentials_are_left_out_wherever_they_are() {
    for (raw, want) in [
        ("fatal: https://me:hunter2@git.example.com/w.git 不可用", "fatal: https://git.example.com/w.git 不可用"),
        ("GET https://api.example.com/v1?key=hunter2 failed", "GET https://api.example.com/v1 failed"),
        ("Authorization: Bearer hunter2 was refused", "Authorization: Bearer <secret> was refused"),
        ("密钥（sk-hunter2）不对", "<secret>）不对"),
        ("token=ghp_hunter2, retry", "<secret>, retry"),
    ] {
        assert_eq!(without_credentials(raw), want);
    }
    let plain = "到「设置 › Agent」打开 Codex，重新登录。运行 git ls-remote git@git.example.com:me/w.git";
    assert_eq!(without_credentials(plain), plain);
}
