//! A turn of the lead's after the delivery that comes to nothing is told, once, when it was one: whoever's words
//! it was for, and wherever it was cut off. Every combination, on made-up logs, is in
//! `janus_session::history`; here the service itself writes the log of each.

use super::*;
use janus_model::record::status::AfterRestart;
use janus_model::run::event_data::LeadNext;
use janus_ports::GoalRuns;
use janus_session::messages::HandedBy;

/// What the lead is to do something about, or to know.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Said {
    Person,
    /// The chat that dispatched the run.
    Dispatcher,
    /// The person's answer to what the lead asked before it delivered.
    Answer,
    /// The person changes where the result goes: for the lead to know, not to do anything about.
    Notice,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    /// Neither the session there was nor a new one opens.
    NotOpened,
    /// Janus restarts while it opens.
    RestartOpening,
    RestartInTurn,
    /// The agent exits in the turn.
    ExitInTurn,
    /// Janus restarts with the turn over.
    RestartAfter,
    /// The person stops the turn, then Janus restarts.
    Stopped,
}

/// How often it was told that a turn after the delivery came to nothing, and how often for a restart.
fn told(h: &Harness, run: &str) -> (usize, usize) {
    let broke: Vec<_> = data_of(&events(&h.runs, run), "lead.failed")
        .into_iter()
        .filter(|d| LeadNext::of(d) == Some(LeadNext::Person))
        .collect();
    (broke.len(), broke.iter().filter(|d| AfterRestart::of(d).is_some()).count())
}

fn turns_begun(h: &Harness, run: &str) -> usize {
    let prompts = data_of(&events(&h.runs, run), "session.prompt");
    prompts.iter().filter(|d| d["channel"] == "followup").count()
}

fn turns_over(h: &Harness, run: &str) -> usize {
    data_of(&events(&h.runs, run), "member.status").iter().filter(|d| d["note"] == "turn_over").count()
}

/// The questions the lead left for the person, still open.
fn left_open(h: &Harness, run: &str) -> Vec<String> {
    let open = janus_session::history::open_lead_questions(&events(&h.runs, run));
    open.into_iter().map(|(key, _)| key).collect()
}

async fn say(h: &Harness, run: &str, said: Said, nth: usize) {
    let action = match said {
        Said::Dispatcher => {
            let ports: Arc<dyn GoalRuns> = h.runs.clone();
            return ports.tell_from_dispatcher(run, HandedBy::Chat("小林"), "再看看").await.unwrap();
        }
        Said::Person => json!({ "type": "message", "member": "lead", "text": "再看看" }),
        Said::Answer => json!({ "type": "answer", "key": left_open(h, run)[0], "answer": "发" }),
        Said::Notice => json!({ "type": "mergeTarget", "branch": format!("dev-{nth}") }),
    };
    request_action(&h.runs, run, &req(action)).await.ok().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_waits_for_the_lead_hears_that_its_turn_came_to_nothing() {
    let script = json!({ "T1": ["ok"], "unknown": ["hold:turn-go"] });
    let mut h = harness("who-waits", &[("lead", false), ("m1", true)], script);
    let fake = h.dir.join("fake");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    for n in 0..6 {
        let (text, err) = tool(&h.runs, &run, "lead", "ask", json!({ "question": format!("第 {n} 封发不发？") })).await;
        assert!(!err, "{text}");
    }
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert_eq!(left_open(&h, &run).len(), 6);

    use Cut::*;
    use Said::*;
    // Whether it is told.
    let cases = [
        (Person, NotOpened, true),
        (Person, RestartOpening, true),
        (Person, RestartInTurn, true),
        (Person, ExitInTurn, true),
        (Person, RestartAfter, false),
        (Person, Stopped, false),
        (Dispatcher, NotOpened, true),
        (Dispatcher, RestartOpening, true),
        (Dispatcher, RestartInTurn, true),
        (Dispatcher, ExitInTurn, true),
        (Dispatcher, RestartAfter, false),
        (Dispatcher, Stopped, false),
        (Answer, NotOpened, true),
        (Answer, RestartOpening, true),
        (Answer, RestartInTurn, true),
        (Answer, ExitInTurn, true),
        (Answer, RestartAfter, false),
        (Answer, Stopped, false),
        // It opens no session and no turn, so there is nothing to cut off.
        (Notice, RestartAfter, false),
    ];
    for (nth, (said, cut, tells)) in cases.into_iter().enumerate() {
        let case = format!("{said:?} {cut:?}");
        // Each begins with nothing of the run in memory, as after a restart or the lead's exit.
        restarted(&mut h).await;
        let _ = std::fs::remove_file(fake.join("turn-go"));
        let (before, begun, over) = (told(&h, &run), turns_begun(&h, &run), turns_over(&h, &run));
        match cut {
            NotOpened => {
                std::fs::write(fake.join("fail-load"), "").unwrap();
                std::fs::write(fake.join("new-fail-lead"), "").unwrap();
            }
            RestartOpening => std::fs::write(fake.join("start-hold"), "").unwrap(),
            RestartAfter => std::fs::write(fake.join("turn-go"), "").unwrap(),
            RestartInTurn | ExitInTurn | Stopped => {}
        }
        say(&h, &run, said, nth).await;
        if matches!(cut, RestartInTurn | ExitInTurn | Stopped) {
            wait_until(&h.runs, &run, &format!("{case}: the turn"), |_| turns_begun(&h, &run) > begun).await;
        }
        match cut {
            NotOpened | ExitInTurn => {
                if cut == ExitInTurn {
                    let live = h.runs.run(&run).unwrap();
                    let conn = live.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone());
                    conn.unwrap().kill().await;
                }
                let gone = settle(&h.runs, Duration::from_secs(20), || h.runs.run(&run).is_none()).await;
                assert!(gone, "{case}: it is still there");
            }
            RestartAfter if said != Notice => {
                wait_until(&h.runs, &run, &format!("{case}: its end"), |_| turns_over(&h, &run) > over).await;
            }
            Stopped => {
                let stops = |e: &[Event]| count(e, "session.interrupted");
                let stopped = stops(&events(&h.runs, &run));
                act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
                wait_until(&h.runs, &run, &format!("{case}: the stop"), |e| stops(e) > stopped).await;
            }
            RestartOpening | RestartInTurn | RestartAfter => {}
        }
        let restart = !matches!(cut, NotOpened | ExitInTurn);
        // Told once, however often Janus restarts since.
        for _ in 0..2 {
            restarted(&mut h).await;
            let more = usize::from(tells);
            assert_eq!(
                told(&h, &run),
                (before.0 + more, before.1 + more * usize::from(restart)),
                "{case}: {:?}",
                events(&h.runs, &run).iter().rev().take(12).map(|e| (&e.kind, &e.data)).collect::<Vec<_>>()
            );
        }
        let _ = std::fs::remove_file(fake.join("start-hold"));
        assert_eq!(status(&h.runs, &run), "delivered", "{case}: it stands");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead is handed what stops its result, right after a delivery: a turn of it cut off is told too.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_while_the_lead_deals_with_a_blocked_merge_is_told() {
    let script = json!({ "T1": ["write:notes.md"], "unknown": ["hold:turn-go"] });
    let mut h = harness("who-waits-merge", &[("lead", false), ("m1", true)], script);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    finish_lead(&h);
    wait_until(&h.runs, &run, "the lead deals with it", |e| {
        let blocked = e.iter().position(|e| e.kind == "run.delivered");
        blocked.is_some_and(|i| e[i..].iter().any(|e| e.kind == "session.prompt"))
    })
    .await;
    restarted(&mut h).await;
    assert_eq!(told(&h, &run), (1, 1));
    let _ = std::fs::remove_dir_all(&h.dir);
}
