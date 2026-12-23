//! A Loop follows how the one who watches it is set up (`Solos::follow_watcher`,
//! docs/domains/20261121-loops.md#watcher_settings): what the person changes of how they work is in
//! the next wake, in the same session when the Agent can switch it and in a new one otherwise; what
//! changes only their looks is not, and the Agent that stands in for one out of quota stays. So it is
//! with what they have from the library.

use super::*;
use crate::testkit::{cron, loop_input, new_loop, wake_prompts};
use janus_kernel::records::solos::SolosDb;
use janus_library::employee::Employee;
use janus_library::employee::history::store::{Edit, EmployeeHistoryDb};
use janus_model::chat::NewChat;
use janus_model::loops::WakeReason;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::One;

/// A Loop watched by `lead`, awake once and asleep again, on an Agent that offers two models: with
/// another account of its kind (`other`) and one of another kind (`cx`) to go to.
struct Scene {
    h: Harness,
    id: String,
    solo: String,
}

impl Scene {
    async fn new(name: &str) -> Scene {
        Scene::on(name, "fake").await
    }

    /// The same, watched on Agent `agent`.
    async fn on(name: &str, agent: &str) -> Scene {
        let h = Scene::set(name, agent);
        let (id, solo) = new_loop(&h.solos, "看看 CI", Value::Null, true).await;
        Scene::woke(h, id, solo).await
    }

    /// The same, `lead` on `agent` watching for themself: for a kind that leads no team.
    async fn alone(name: &str, agent: &str) -> Scene {
        Scene::watched_alone(Scene::set(name, agent)).await
    }

    async fn watched_alone(h: Harness) -> Scene {
        let who = json!({ "employee": "lead" });
        let input = json!({ "prompt": "看看 CI", "by": who, "to": who, "schedule": null, "wakeNow": true });
        let view = h.solos.create_loop("ws", janus_base::testkit::input(input)).await.unwrap();
        let id = |key: &str| view[key].as_str().unwrap().to_string();
        Scene::woke(h, id("id"), id("solo")).await
    }

    /// `lead` on Agent `agent`, with the others to go to.
    fn set(name: &str, agent: &str) -> Harness {
        let h = harness(name, &[("lead", false)], json!({}));
        std::fs::write(h.dir.join("fake/models"), "").unwrap();
        for (id, kind) in [
            ("other", "claude"),
            ("cx", "codex"),
            ("opencode", "opencode"),
            ("antigravity", "antigravity"),
            ("grok", "grok"),
        ] {
            account(&h, id, kind);
        }
        save(&h, |e| e.agent = agent.into());
        h
    }

    async fn woke(h: Harness, id: String, solo: String) -> Scene {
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

    /// Its session is gone, as after a restart, and has recorded its end: a restart leaves nothing of
    /// it to record that into the next wake.
    async fn lose_session(&self) {
        let n = count(&self.events(), "run.failed");
        crate::testkit::restart(&self.h.solos, &self.solo).await;
        wait_until(&self.h.solos, &self.solo, "the session ends", |e| count(e, "run.failed") == n + 1).await;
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

    /// Skill `name` of the library, saying `text`: made, or edited when it is there.
    async fn skill(&self, name: &str, text: &str) {
        let library = &self.h.solos.library;
        let body = json!({ "name": name, "description": "做事的写法", "content": text });
        match library.items().unwrap().iter().find(|i| i.name == name) {
            Some(i) => library.edit_skill(&i.id, &body).await.unwrap(),
            None => library.create_skill(&body).await.unwrap(),
        };
    }

    /// MCP server `name` of the library, started with `command`: made, or edited when it is there.
    async fn server(&self, name: &str, about: &str, command: &str) {
        let library = &self.h.solos.library;
        let id = library.items().unwrap().into_iter().find(|i| i.name == name).map(|i| i.id);
        let body = json!({ "name": name, "description": about, "command": command });
        library.save_mcp(id.as_deref(), &body).await.unwrap();
    }

    async fn delete(&self, name: &str) {
        let library = &self.h.solos.library;
        let id = library.items().unwrap().into_iter().find(|i| i.name == name).unwrap().id;
        library.delete_item(&id).await.unwrap();
    }

    /// What its session has of skill `name`, in the bundle its Agent reads.
    fn has_skill(&self, name: &str) -> Option<String> {
        let member: janus_session::Member = serde_json::from_value(self.member()).unwrap();
        let bundle = RecordKind::Solo(SoloKind::Loop).dirs(&self.h.solos.k.cfg.layout, &self.solo).bundle("lead");
        let skills = bundle.join(member.kind.profile().skills_dir).join("janus-skills/.skills");
        std::fs::read_to_string(skills.join(name).join("SKILL.md")).ok()
    }

    /// What reached its session from the library, as the last opening recorded it.
    fn given(&self) -> Vec<String> {
        let (_, config) = self.opened().pop().unwrap();
        let mut names: Vec<String> =
            config["resources"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().into()).collect();
        names.sort();
        names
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
        e.avatar = "hash".into();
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

/// A new process that loads the session is switched to the model and effort as they are now, on each
/// kind of Agent whose `session/load` was seen to answer with the options (`Profile.loads_with_options`).
#[tokio::test(flavor = "multi_thread")]
async fn a_loaded_session_goes_on_with_another_model() {
    for kind in ["opencode", "antigravity", "grok"] {
        let s = Scene::alone(&format!("loop-settings-load-{kind}"), kind).await;
        let first = s.opened()[0].0.clone();
        s.lose_session().await;
        save(&s.h, |e| (e.model, e.effort) = ("deep".into(), "low".into()));
        s.wake().await;
        assert_eq!(s.followed(), (vec![], vec![json!(["model", "effort"])]), "{kind}");
        let (sid, config) = s.opened().pop().unwrap();
        assert_eq!(
            (sid, &config["model"], &config["effort"]),
            (first.clone(), &json!("deep"), &json!("low")),
            "{kind}"
        );
        let calls = std::fs::read_to_string(s.h.dir.join("fake/calls.log")).unwrap();
        let loaded = calls.rfind(&format!("load {first}")).expect("the session is loaded");
        let (model, effort) = (calls.rfind("set model \"deep\""), calls.rfind("set effort \"low\""));
        assert!(Some(loaded) < model && model < effort, "{kind}: {calls}");
        s.done();
    }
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
    s.lose_session().await;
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
    s.lose_session().await;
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

/// A skill or server added to the library, changed or deleted is so at the next wake. Claude Code's
/// loaded session is told of its skills and not of another server, Codex's the other way around: what
/// it is not told of opens a new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_has_the_library_as_it_is_now() {
    for (agent, goes_on) in [("fake", "skills"), ("cx", "servers")] {
        let s = Scene::on(&format!("loop-library-{agent}"), agent).await;
        let mut told: (Vec<Value>, Vec<Value>) = (vec![], vec![]);
        let mut wake = async |s: &Scene, what: &str| {
            let was = s.opened().last().unwrap().0.clone();
            s.wake().await;
            let same = s.opened().last().unwrap().0 == was;
            assert_eq!(same, what == goes_on, "{agent}: {what}");
            if same { &mut told.1 } else { &mut told.0 }.push(json!([what]));
            assert_eq!(s.followed(), told, "{agent}");
            assert!(same || s.told().contains("看过了：看看 CI"), "{agent}: {}", s.told());
        };
        s.skill("notes", "写短些").await;
        wake(&s, "skills").await;
        assert!(s.has_skill("notes").unwrap().contains("写短些"));
        s.server("probe", "查东西", "probe").await;
        wake(&s, "servers").await;
        assert_eq!(s.given(), ["notes", "probe"]);
        s.skill("notes", "写长些").await;
        wake(&s, "skills").await;
        assert!(s.has_skill("notes").unwrap().contains("写长些"));
        s.skill("more", "另一个").await;
        wake(&s, "skills").await;
        s.delete("notes").await;
        wake(&s, "skills").await;
        assert!(s.has_skill("notes").is_none() && s.has_skill("more").is_some());
        s.delete("probe").await;
        wake(&s, "servers").await;
        assert_eq!(s.given(), ["more"]);

        // No session is told that there is no skill any more.
        s.delete("more").await;
        s.wake().await;
        told.0.push(json!(["skills"]));
        assert_eq!((s.followed(), s.given().len()), (told, 0), "{agent}");
        s.done();
    }
}

/// What the library changes that is nothing to the session leaves it open: a server described or
/// started another way, which the router reads itself, and a save that changed nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_library_change_that_is_nothing_to_the_session_leaves_it() {
    let s = Scene::new("loop-library-same").await;
    s.skill("notes", "写短些").await;
    s.server("probe", "查东西", "probe").await;
    s.wake().await;
    let before = (s.opened().len(), s.followed());
    s.skill("notes", "写短些").await;
    s.server("probe", "查别的东西", "probe").await;
    s.server("probe", "查别的东西", "probe --fast").await;
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed()), before);
    // Opened again for another reason, its record is as the library is, with nothing to say of it.
    s.lose_session().await;
    s.wake().await;
    assert_eq!((s.opened().len(), s.followed()), (before.0 + 1, before.1));
    let library = serde_json::to_value(s.h.solos.library.items().unwrap()).unwrap();
    assert_eq!(s.member()["resources"], library);
    s.done();
}

/// Someone on a stand-in stays on it when the library changes; a turn at work ends as it is; the
/// person's message meets the library as it is now.
#[tokio::test(flavor = "multi_thread")]
async fn a_library_change_keeps_the_stand_in_and_the_turn() {
    let s = Scene::new("loop-library-quota").await;
    s.h.solos.agents.stand_in("fake", "other").unwrap();
    quota_out(&s.h, "fake", true);
    s.wake().await;
    quota_out(&s.h, "fake", false);
    s.skill("notes", "写短些").await;
    act_on(&s, "有红的吗").await;
    let replied = |e: &[Event]| e.iter().any(|e| e.kind == "member.message" && e.text.contains("有红的吗"));
    wait_until(&s.h.solos, &s.solo, "the reply", replied).await;
    assert_eq!((s.member()["agent"].as_str(), s.followed().1), (Some("other"), vec![json!(["skills"])]));
    assert!(s.has_skill("notes").is_some());

    let n = count(&s.events(), "loop.slept");
    s.slept(n).await;
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "[hold] 看看 CI" }))).await.unwrap();
    let prompts = wake_prompts(&s.h.dir).len();
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    assert!(settle(&s.h.solos, Duration::from_secs(10), || wake_prompts(&s.h.dir).len() == prompts + 1).await);
    s.skill("notes", "写长些").await;
    act_on(&s, "顺便看看文档").await;
    assert_eq!(s.followed().1.len(), 1, "it goes to the session at work");
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "看看 CI" }))).await.unwrap();
    std::fs::write(s.h.dir.join("fake/loop-go"), "").unwrap();
    s.slept(n + 1).await;
    s.wake().await;
    assert_eq!((s.member()["agent"].as_str(), s.followed().1.len()), (Some("other"), 2));
    s.done();
}

/// The Agent runs out while the session at work has what the library no longer does: it goes on on
/// the stand-in with what it had, and the next wake has the library as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_gets_what_the_session_at_work_had() {
    let s = Scene::new("loop-library-quota-busy").await;
    s.skill("notes", "写短些").await;
    s.wake().await;
    s.h.solos.agents.stand_in("fake", "cx").unwrap();
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "[hold] 看看 CI" }))).await.unwrap();
    let prompts = wake_prompts(&s.h.dir).len();
    let n = count(&s.events(), "loop.slept");
    s.h.solos.wake_loop(&s.id, WakeReason::Manual).await.unwrap();
    assert!(settle(&s.h.solos, Duration::from_secs(10), || wake_prompts(&s.h.dir).len() == prompts + 1).await);
    s.skill("notes", "写长些").await;
    quota_out(&s.h, "fake", true);
    wait_until(&s.h.solos, &s.solo, "it goes on on the stand-in", |e| has(e, "session.moved")).await;
    std::fs::write(s.h.dir.join("fake/loop-go"), "").unwrap();
    assert_eq!(s.member()["agent"], "cx");
    assert!(s.has_skill("notes").unwrap().contains("写短些"), "what it had");
    s.slept(n + 1).await;
    s.h.solos.update_loop(&s.id, loop_input(&s.h.solos, json!({ "prompt": "看看 CI" }))).await.unwrap();
    s.wake().await;
    assert!(s.has_skill("notes").unwrap().contains("写长些"), "what the library has");
    s.done();
}

/// A skill whose files are gone fails the wake with the reason a new Loop is refused for, and leaves
/// what the session had; once it is right again, the next wake has it.
#[tokio::test(flavor = "multi_thread")]
async fn a_skill_that_cannot_be_given_fails_the_wake() {
    let s = Scene::new("loop-library-lost").await;
    s.skill("notes", "写短些").await;
    s.wake().await;
    s.skill("lost", "找不到").await;
    let library = &s.h.solos.library;
    let lost = library.items().unwrap().into_iter().find(|i| i.name == "lost").unwrap();
    std::fs::remove_dir_all(library.store_dir().join(&lost.revision)).unwrap();
    let input = loop_input(&s.h.solos, json!({ "prompt": "看看", "by": { "employee": "lead" } }));
    let refused = s.h.solos.create_loop("ws", input).await.unwrap_err().to_string();
    let _ = s.h.solos.wake_loop(&s.id, WakeReason::Manual).await;
    wait_until(&s.h.solos, &s.solo, "it fails", |e| has(e, "loop.failed")).await;
    let why = data_of(&s.events(), "loop.failed").pop().unwrap()["error"].as_str().unwrap().to_string();
    assert!(
        why.contains("资源库中缺少 Skill 内容") && refused.contains("资源库中缺少 Skill 内容"),
        "{why} / {refused}"
    );
    assert!(s.has_skill("notes").is_some() && s.has_skill("lost").is_none());
    s.delete("lost").await;
    s.skill("notes", "写长些").await;
    s.wake().await;
    assert!(s.has_skill("notes").unwrap().contains("写长些"));
    s.done();
}

/// A chat goes on with the library as it was when it began.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_keeps_the_library_it_began_with() {
    let s = Scene::new("loop-library-chat").await;
    let chat = crate::testkit::chat(&s.h.solos, "lead", "你好").await;
    let resources =
        |s: &Scene| s.h.solos.k.db.record(&chat).unwrap().unwrap().snapshot["members"][0]["resources"].clone();
    assert_eq!(resources(&s), json!([]));
    s.skill("notes", "写短些").await;
    crate::testkit::restart(&s.h.solos, &chat).await;
    let row = s.h.solos.k.db.record(&chat).unwrap().unwrap();
    let said = action_of(json!({ "type": "message", "member": "lead", "text": "再说一遍" }));
    s.h.solos.act_on_solo(&row, &said).await.unwrap();
    wait_until(&s.h.solos, &chat, "the reply", |e| {
        e.iter().any(|e| e.kind == "member.message" && e.text.contains("再说一遍"))
    })
    .await;
    assert_eq!(resources(&s), json!([]));
    s.done();
}

/// Antigravity `antigravity` as a check reads it: its own modes, and the one that does not ask.
fn checked_antigravity(h: &Harness) {
    let mut agent = stored_agent(h, "antigravity");
    let modes: Vec<Value> =
        ["default", "accept-edits", "auto"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    agent["options"] = json!({
        "mode": { "id": "mode", "current": "default", "options": modes },
        "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config",
            "current": "default", "permission": true, "options": modes }],
    });
    janus_agents::session_options::offer_opening_modes(
        &mut agent["options"],
        janus_agents::kinds::AgentKind::Antigravity,
    );
    h.solos.k.db.put_config(ConfigKind::Agent, "antigravity", &agent, now_ms()).unwrap();
}

/// How each of the scripted Antigravity's processes was started, in order: whether it asks.
fn asks(h: &Harness) -> Vec<bool> {
    let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
    calls.lines().filter_map(|l| l.strip_prefix("antigravity dir ok ")).map(|l| l == "asks").collect()
}

/// A Loop on Antigravity whose watcher chose no permission mode never asks, its session loaded again included;
/// once they chose one it asks, in a new session and each time that one is loaded, Auto included.
#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_watcher_asks_from_when_they_chose_a_mode() {
    let h = Scene::set("loop-settings-agy-mode", "antigravity");
    checked_antigravity(&h);
    save(&h, |e| e.session = json!({}));
    let s = Scene::watched_alone(h).await;
    s.lose_session().await;
    s.wake().await;
    assert_eq!(asks(&s.h), [false, false], "opened and loaded");

    save(&s.h, |e| e.session = json!({ "mode": "auto" }));
    s.wake().await;
    assert_eq!(s.followed().0, [json!(["session"])]);
    s.lose_session().await;
    s.wake().await;
    assert_eq!(asks(&s.h), [false, false, true, true]);
    assert_eq!(
        (&s.member()["session"], &s.opened().pop().unwrap().1["mode"]),
        (&json!({ "mode": "auto" }), &json!("auto"))
    );
    s.done();
}

/// A session on Antigravity that opens in the agent's own plan mode leaves it, whether it asks or not: covered by
/// the mode it opened in, the plan mode would not show, and could not be left.
#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_session_never_stays_in_a_plan_mode() {
    let h = Scene::set("chat-agy-plan", "antigravity");
    checked_antigravity(&h);
    std::fs::write(h.dir.join("fake/plan-on"), "").unwrap();
    for (n, (picked, shown)) in [("skip-permissions", "skip-permissions"), ("auto", "auto")].into_iter().enumerate() {
        let Value::Object(controls) = json!({ "mode": picked }) else { unreachable!() };
        let who = One::Agent("antigravity".into());
        let id = h.solos.create_chat(NewChat { who, controls, ..NewChat::default() }).await.unwrap();
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好" }));
        wait_until(&h.solos, &id, "the reply", |e| replied(e, "你好")).await;
        let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
        let left: Vec<&str> = calls.lines().filter_map(|l| l.strip_prefix("set mode ")).collect();
        assert_eq!(left, ["\"default\"", "\"auto\""][..=n], "{calls}");
        let opened = data_of(&events(&h.solos, &id), "member.status");
        assert!(opened.iter().any(|d| d["config"]["mode"] == shown), "{opened:?}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat on Antigravity in the mode that does not ask cannot be switched to one that would say it asks while the
/// agent goes on not asking; one in a mode of its own is switched among those, and asks when it is loaded again
/// too. A new chat with the Agent itself takes the mode of the last, and only one that was picked asks.
#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_chat_keeps_to_whether_it_asks() {
    let h = Scene::set("chat-agy-mode", "antigravity");
    checked_antigravity(&h);
    let who = One::Agent("antigravity".into());
    let open = async |picks: Value| {
        let Value::Object(controls) = picks else { unreachable!() };
        let id = h.solos.create_chat(NewChat { who: who.clone(), controls, ..NewChat::default() }).await.unwrap();
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好" }));
        wait_until(&h.solos, &id, "the reply", |e| replied(e, "你好")).await;
        id
    };
    let switch = |id: &str, to: &str| {
        act(&h, id, json!({ "type": "control", "member": "lead", "id": "mode", "value": to, "via": "config" }));
    };
    let skips = open(json!({})).await;
    switch(&skips, "default");
    wait_until(&h.solos, &skips, "the switch", |e| has(e, "session.control")).await;
    let refused = data_of(&events(&h.solos, &skips), "session.control").pop().unwrap();
    assert_eq!(refused["failed"], true, "{refused}");
    let calls = || std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
    assert!(!calls().contains("set mode"), "the agent is not told: {}", calls());

    let picked = open(json!({ "mode": "auto" })).await;
    switch(&picked, "default");
    wait_until(&h.solos, &picked, "the switch", |e| has(e, "session.control")).await;
    assert!(data_of(&events(&h.solos, &picked), "session.control").pop().unwrap()["failed"].is_null());
    crate::testkit::restart(&h.solos, &picked).await;
    let row = h.solos.k.db.record(&picked).unwrap().unwrap();
    let said = action_of(json!({ "type": "message", "member": "lead", "text": "接着说" }));
    h.solos.act_on_solo(&row, &said).await.unwrap_or_else(|err| panic!("{err:?}"));
    wait_until(&h.solos, &picked, "the reply after it", |e| replied(e, "接着说")).await;
    open(json!({})).await;
    open(json!({ "mode": "skip-permissions" })).await;
    open(json!({})).await;
    assert_eq!(asks(&h), [false, true, true, true, false, false]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
