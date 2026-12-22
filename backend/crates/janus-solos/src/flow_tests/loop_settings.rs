//! A Loop follows how the one who watches it is set up (`Solos::follow_watcher`,
//! docs/domains/20261121-loops.md#watcher_settings): what the person changes of how they work is in
//! the next wake, in the same session when the Agent can switch it and in a new one otherwise; what
//! changes only their looks is not, and the Agent that stands in for one out of quota stays.

use super::*;
use crate::testkit::{cron, loop_input, new_loop, wake_prompts};
use janus_kernel::records::solos::SolosDb;
use janus_library::employee::Employee;
use janus_library::employee::history::store::{Edit, EmployeeHistoryDb};
use janus_model::loops::WakeReason;

/// A Loop watched by `lead`, awake once and asleep again, on an Agent that offers two models: with
/// another account of its kind (`other`) and one of another kind (`cx`) to go to.
struct Scene {
    h: Harness,
    id: String,
    solo: String,
}

impl Scene {
    async fn new(name: &str) -> Scene {
        let h = harness(name, &[("lead", false)], json!({}));
        std::fs::write(h.dir.join("fake/models"), "").unwrap();
        account(&h, "other", "claude");
        account(&h, "cx", "codex");
        save(&h, |_| {});
        let (id, solo) = new_loop(&h.solos, "看看 CI", Value::Null, true).await;
        let s = Scene { h, id, solo };
        s.slept(1).await;
        s
    }

    /// Wait until the Loop slept `n` times and its last turn is over.
    async fn slept(&self, n: usize) {
        wait_until(&self.h.solos, &self.solo, "the wake", |e| count(e, "loop.slept") == n).await;
        let over = || self.h.solos.solo(&self.solo).is_none_or(|s| !s.hub.st.lock().unwrap().main.in_turn());
        assert!(settle(&self.h.solos, Duration::from_secs(10), over).await, "the turn ends");
    }

    async fn wake(&self) {
        let n = count(&self.events(), "loop.slept");
        self.h.solos.wake_loop(&self.id, WakeReason::Manual).await.unwrap();
        self.slept(n + 1).await;
    }

    fn events(&self) -> Vec<Event> {
        events(&self.h.solos, &self.solo)
    }

    /// The one who watches, as its session's record has them.
    fn member(&self) -> Value {
        self.h.solos.k.db.record(&self.solo).unwrap().unwrap().snapshot["members"][0].clone()
    }

    /// Each time its session opened: its id and the settings it runs with.
    fn opened(&self) -> Vec<(String, Value)> {
        let all = data_of(&self.events(), "member.status").into_iter();
        all.filter_map(|d| Some((d["session"].as_str()?.to_string(), d["config"].clone()))).collect()
    }

    /// Why each new session was opened for changed settings, and what each it went on with changed.
    fn followed(&self) -> (Vec<Value>, Vec<Value>) {
        let evs = self.events();
        let anew = data_of(&evs, "loop.handed_over").into_iter().map(|d| d["why"]["settings"].clone());
        (anew.collect(), data_of(&evs, "loop.retuned").into_iter().map(|d| d["changed"].clone()).collect())
    }

    /// The parts of the system layer the last new session was given.
    fn told(&self) -> String {
        let evs = self.events();
        let last = evs.iter().rposition(|e| e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration"));
        data_of(&evs[last.unwrap()..], "session.prompt").iter().filter_map(|d| d["prompt"].as_str()).collect()
    }

    fn done(self) {
        let _ = std::fs::remove_dir_all(&self.h.dir);
    }
}

/// The person saves `lead` with `change`, which keeps a version.
fn save(h: &Harness, change: impl FnOnce(&mut Employee)) {
    let mut e = h.solos.library.employee("lead").unwrap();
    change(&mut e);
    h.solos.k.db.put_employee(&e, &Edit::user(), now_ms()).unwrap();
}

/// Another model or effort goes on in the same session, switched to it; other instructions and
/// another Agent, or going back to the Agent's own model, open a new one that has what was said. What
/// only changes how they look or are listed, or archiving them, changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_is_with_the_watcher_as_they_are_set_up_now() {
    let s = Scene::new("loop-settings").await;
    let first = s.opened()[0].0.clone();
    save(&s.h, |e| {
        (e.name, e.duty, e.group) = ("新名字".into(), "看 CI".into(), "运维".into());
        (e.color, e.initials, e.avatar) = ("#123456".into(), "新".into(), "hash".into());
        e.archived_at = Some(1);
    });
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed()), (1, (vec![], vec![])), "the same open session");

    save(&s.h, |e| (e.model, e.effort) = ("deep".into(), "low".into()));
    s.wake().await;
    assert_eq!(s.followed(), (vec![], vec![json!(["model", "effort"])]));
    let (sid, config) = s.opened().pop().unwrap();
    assert_eq!((sid, &config["model"], &config["effort"]), (first.clone(), &json!("deep"), &json!("low")));
    assert_eq!(s.member()["model"], "deep");
    s.wake().await;
    assert_eq!(s.opened().len(), 2, "once");

    save(&s.h, |e| e.prompt = "只看红的".into());
    s.wake().await;
    assert_eq!(s.followed().0, [json!(["instructions"])]);
    let told = s.told();
    assert!(told.contains("只看红的") && told.contains("看过了：看看 CI"), "{told}");
    assert_ne!(s.opened().last().unwrap().0, first, "a new session");
    let line = s.events().into_iter().rfind(|e| e.kind.as_str() == "loop.handed_over").unwrap();
    assert_eq!(
        (line.actor.as_str(), line.text.as_str()),
        ("janus", "新名字 的设置改过（指令），用新的会话，带上之前的对话")
    );

    save(&s.h, |e| (e.agent, e.model, e.effort) = ("cx".into(), "plain".into(), String::new()));
    s.wake().await;
    assert_eq!(s.followed().0[1], json!(["agent", "model", "effort"]));
    assert_eq!((s.member()["agent"].as_str(), s.member()["agentName"].as_str()), (Some("cx"), Some("cx")));
    let told = s.told();
    assert!(told.contains("只看红的") && told.contains("看过了：看看 CI"), "{told}");

    save(&s.h, |e| e.model = String::new());
    s.wake().await;
    assert_eq!(
        s.followed(),
        (
            vec![json!(["instructions"]), json!(["agent", "model", "effort"]), json!(["model"])],
            vec![json!(["model", "effort"])]
        ),
        "nothing tells a session to go back to the Agent's own"
    );
    s.done();
}

/// An Agent that watches itself has its custom prompt; so does a digital employee on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_has_the_agents_own_prompt_as_it_is_now() {
    let s = Scene::new("loop-settings-agent").await;
    let by_agent = loop_input(&s.h.solos, json!({ "prompt": "看看 CI", "by": { "agent": "fake" } }));
    s.h.solos.update_loop(&s.id, by_agent).await.unwrap();
    s.wake().await;
    for prompt in ["说得短些", "说得更短"] {
        let mut agent = stored_agent(&s.h, "fake");
        agent["prompt"] = json!(prompt);
        s.h.solos.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
        s.wake().await;
        assert!(s.told().contains(prompt), "{}", s.told());
        let by_lead = loop_input(&s.h.solos, json!({ "prompt": "看看 CI" }));
        s.h.solos.update_loop(&s.id, by_lead).await.unwrap();
        s.wake().await;
    }
    let anew = s.followed().0;
    assert_eq!(anew.iter().filter(|w| **w == json!(["agentPrompt"])).count(), 2, "{anew:?}");
    s.done();
}

/// The Agent that stands in for one out of quota is not a change of the person's: it stays, also when
/// they only rename who watches, until they change how they work.
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_stays_until_the_watcher_is_changed() {
    let s = Scene::new("loop-settings-quota").await;
    s.h.solos.agents.stand_in("fake", "other").unwrap();
    quota_out(&s.h, "fake", true);
    s.wake().await;
    assert_eq!(s.member()["agent"], "other");
    quota_out(&s.h, "fake", false);
    let opened = s.opened().len();
    s.wake().await;
    save(&s.h, |e| e.name = "新名字".into());
    s.wake().await;
    assert_eq!((s.member()["agent"].as_str(), s.opened().len()), (Some("other"), opened));

    // The prompt of the Agent it is on now is that one's.
    let mut other = stored_agent(&s.h, "other");
    other["prompt"] = json!("说得短些");
    s.h.solos.k.db.put_config(ConfigKind::Agent, "other", &other, now_ms()).unwrap();
    s.wake().await;
    assert_eq!((s.member()["agent"].as_str(), s.followed().0), (Some("other"), vec![json!(["agentPrompt"])]));
    assert!(s.told().contains("说得短些"));

    save(&s.h, |e| e.prompt = "只看红的".into());
    s.wake().await;
    assert_eq!(s.member()["agent"], "fake", "as the person has it now");
    assert!(s.told().contains("只看红的"));
    s.wake().await;
    assert_eq!(s.followed().0.len(), 2);
    s.done();
}

/// A wake at work, or the person talking to it, is not cut off: the next wake has what changed, also
/// one that waited right behind.
#[tokio::test(flavor = "multi_thread")]
async fn what_changed_waits_for_the_turn_to_end() {
    let s = Scene::new("loop-settings-busy").await;
    let held = loop_input(&s.h.solos, json!({ "prompt": "[hold] 看看 CI" }));
    s.h.solos.update_loop(&s.id, held).await.unwrap();
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    wait_until(&s.h.solos, &s.solo, "it is at work", |e| count(e, "loop.woke") == 2).await;
    let sent = || wake_prompts(&s.h.dir).len() == 2;
    assert!(settle(&s.h.solos, Duration::from_secs(10), sent).await);
    save(&s.h, |e| e.prompt = "只看红的".into());
    let plain = loop_input(&s.h.solos, json!({ "prompt": "看看 CI" }));
    s.h.solos.update_loop(&s.id, plain).await.unwrap();
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    // The person says something meanwhile: it goes to the session at work.
    act_on(&s, "顺便看看文档").await;
    assert!(s.followed().0.is_empty() && s.h.solos.solo(&s.solo).unwrap().hub.st.lock().unwrap().main.in_turn());
    std::fs::write(s.h.dir.join("fake/loop-go"), "").unwrap();
    s.slept(3).await;
    assert!(!has(&s.events(), "loop.failed"));
    s.wake().await;
    assert_eq!(s.followed().0, [json!(["instructions"])]);

    save(&s.h, |e| e.prompt = "只看黄的".into());
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "[hold] 看看 CI" }))).await.unwrap();
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    wait_until(&s.h.solos, &s.solo, "it is at work", |e| count(e, "loop.woke") == 5).await;
    let sent = || wake_prompts(&s.h.dir).len() == 5;
    assert!(settle(&s.h.solos, Duration::from_secs(10), sent).await);
    save(&s.h, |e| e.prompt = "只看绿的".into());
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "看看 CI" }))).await.unwrap();
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    std::fs::write(s.h.dir.join("fake/loop-go"), "").unwrap();
    s.slept(6).await;
    assert_eq!(s.followed().0.len(), 3, "the wake right behind has it");
    assert!(s.told().contains("只看绿的"));
    s.done();
}

async fn act_on(s: &Scene, text: &str) {
    let row = s.h.solos.k.db.record(&s.solo).unwrap().unwrap();
    let said = action_of(json!({ "type": "message", "member": "lead", "text": text }));
    s.h.solos.act_on_solo(&row, &said).await.unwrap_or_else(|err| panic!("{err:?}"));
}

/// The person's message meets the watcher as they are set up now, as a wake does, with the session
/// open or closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_meets_the_watcher_as_they_are_set_up_now() {
    let s = Scene::new("loop-settings-message").await;
    save(&s.h, |e| e.prompt = "只看红的".into());
    act_on(&s, "有红的吗").await;
    wait_until(&s.h.solos, &s.solo, "the reply", |e| {
        e.iter().any(|e| e.kind == "member.message" && e.text.contains("有红的吗"))
    })
    .await;
    assert_eq!(s.followed().0.len(), 1);
    assert!(s.told().contains("只看红的"));

    s.slept(1).await;
    crate::testkit::restart(&s.h.solos, &s.solo).await;
    save(&s.h, |e| e.model = "deep".into());
    act_on(&s, "还有吗").await;
    wait_until(&s.h.solos, &s.solo, "the reply", |e| {
        e.iter().any(|e| e.kind == "member.message" && e.text.contains("还有吗"))
    })
    .await;
    assert_eq!(s.followed().1, [json!(["model"])]);
    assert_eq!(count(&s.events(), "loop.woke"), 1, "a message is no wake");
    s.done();
}

/// Settings nobody can start with fail the wake with the reason, again and again, and are never
/// passed over for the old ones; put right, the next wake works.
#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_who_cannot_start_fails_the_wake() {
    let s = Scene::new("loop-settings-unusable").await;
    let fails = async |n: usize, why: &str| {
        let _ = s.h.solos.wake_loop(&s.id, WakeReason::Manual).await;
        wait_until(&s.h.solos, &s.solo, "it fails", |e| count(e, "loop.failed") == n).await;
        let error = data_of(&s.events(), "loop.failed").pop().unwrap()["error"].as_str().unwrap().to_string();
        assert!(error.contains(why), "{error}");
        assert!(settle(&s.h.solos, Duration::from_secs(10), || s.h.solos.solo(&s.solo).is_none()).await);
    };
    save(&s.h, |e| e.agent = String::new());
    fails(1, "还没有绑定 Agent").await;
    fails(2, "还没有绑定 Agent").await;
    save(&s.h, |e| (e.agent, e.model) = ("fake".into(), "gone".into()));
    fails(3, "不提供模型 gone").await;
    fails(4, "不提供模型 gone").await;
    save(&s.h, |e| e.model = "deep".into());
    s.wake().await;
    assert_eq!(s.opened().last().unwrap().1["model"], "deep");
    s.done();
}

/// A Loop from before digital employees had versions follows too: what differs from the one it has is
/// a change, and one that does not stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_from_before_versions_follows() {
    let s = Scene::new("loop-settings-old").await;
    let forget = || {
        let mut snapshot = s.h.solos.k.db.record(&s.solo).unwrap().unwrap().snapshot;
        snapshot["members"][0]["employeeVersion"] = Value::Null;
        s.h.solos.k.db.set_solo_snapshot(&s.solo, &snapshot).unwrap();
    };
    forget();
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed()), (1, (vec![], vec![])));
    // Its session opens again for another reason: the version it has is known from here on.
    crate::testkit::restart(&s.h.solos, &s.solo).await;
    s.wake().await;
    assert_eq!((s.member()["employeeVersion"].clone(), s.followed()), (json!(1), (vec![], vec![])));
    forget();
    save(&s.h, |e| e.prompt = "只看红的".into());
    s.wake().await;
    assert_eq!((s.member()["employeeVersion"].clone(), s.followed().0), (json!(2), vec![json!(["instructions"])]));
    s.done();
}

/// Janus stopped as a change was being taken in: the next wake finds it changed still, and opens the
/// new session it takes.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_half_taken_in_is_taken_in_by_the_next_wake() {
    let s = Scene::new("loop-settings-half").await;
    save(&s.h, |e| e.prompt = "只看红的".into());
    let db = &s.h.solos.k.db;
    let half = "CREATE TRIGGER half BEFORE INSERT ON events WHEN NEW.type = 'loop.handed_over'
                BEGIN SELECT RAISE(ABORT, 'stopped here'); END;";
    db.conn().execute_batch(half).unwrap();
    s.h.solos.wake_loop_now(&s.id).unwrap();
    wait_until(&s.h.solos, &s.solo, "the wake fails", |e| has(e, "loop.failed")).await;
    db.conn().execute_batch("DROP TRIGGER half").unwrap();
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed().0), (2, vec![json!(["instructions"])]));
    assert!(s.told().contains("只看红的"));
    s.done();
}

/// Changed before it ever woke, there is no session to tell apart: its first one has what they are.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_wake_has_what_changed_since_the_loop_was_made() {
    let h = harness("loop-settings-first", &[("lead", false)], json!({}));
    save(&h, |_| {});
    let (id, solo) = new_loop(&h.solos, "看看 CI", cron("0 9 * * *"), false).await;
    save(&h, |e| e.prompt = "只看红的".into());
    let s = Scene { h, id, solo };
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed()), (1, (vec![], vec![])));
    assert!(s.told().contains("只看红的"));
    s.done();
}
