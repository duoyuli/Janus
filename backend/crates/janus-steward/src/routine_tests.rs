//! The person's routines: agreed to by the person and never by the model, done when they are due
//! and made up for once, for a batch and not for each item, and only ever reading and drafting.
//! The stand-in sidecar does the `call` lines of a prompt, so what a routine says to look at is
//! what its wake does here.

use crate::Steward;
use crate::made_up_tests::{minutes_pass, restart, tick_wakes, with_an_item};
use crate::routines::RoutineAct;
use crate::store::activity::ActivityKind;
use crate::store::routines::{RoutineDb, RoutineOutcome, RoutineState};
use crate::store::{MessageKind, StewardDb};
use crate::testkit::typed;
use crate::tests::{ready, say, started, until_doing};
use janus_base::lang::Lang;
use serde_json::{Value, json};
use std::sync::Arc;

const DAY: i64 = 24 * 60;
/// What a routine's wake does: hands in a draft.
const DRAFTS: &str = "这周的事\ncall write_draft {\"text\":\"本周做完了登录\"}";

/// The person asks and the steward proposes, as the model would: the proposal's number.
async fn proposed(app: &Arc<Steward>, terms: Value) -> i64 {
    let said = say(app, &format!("call propose_routine {terms}")).await;
    assert!(said.contains("已提议"), "{said}");
    app.proposals().unwrap().last().unwrap().n
}

/// A routine the person agreed to in the app.
async fn agreed(app: &Arc<Steward>, terms: Value) -> i64 {
    let n = proposed(app, terms).await;
    app.act_on_routine(n, RoutineAct::Agree).unwrap();
    n
}

fn daily(look: &str) -> Value {
    json!({ "name": "周报", "cron": "0 0 * * *", "look": look, "deliver": "一份草稿" })
}

fn state(app: &Steward, n: i64) -> RoutineState {
    app.k.db.routine(n).unwrap().unwrap().state
}

/// `m` minutes go by for routine `n` too: when it began to count and was done are that much older.
fn time_passes(app: &Steward, m: i64) {
    let ms = rusqlite::params![m * 60 * 1000];
    app.k.db.conn().execute("UPDATE steward_routines SET since = since - ?1", ms).unwrap();
    let runs = "UPDATE steward_routine_runs SET at = at - ?1, slot = slot - ?1, until = until - ?1";
    app.k.db.conn().execute(runs, ms).unwrap();
    minutes_pass(app, m);
}

fn outcomes(app: &Steward, n: i64) -> Vec<Option<RoutineOutcome>> {
    app.k.db.routine_runs(n, false, 50).unwrap().iter().map(|r| r.end.as_ref().map(|e| e.outcome)).collect()
}

/// Routine or proposal `n` as the briefs page lists it.
fn row(app: &Steward, n: i64) -> Value {
    let rows = app.steward_view(Lang::Zh, None).unwrap()["briefRows"].clone();
    rows.as_array().unwrap().iter().find(|r| r["n"] == n).unwrap().clone()
}

fn drafts(app: &Steward) -> Vec<String> {
    let all = app.k.db.messages(0).unwrap();
    all.into_iter().filter(|m| m.kind == MessageKind::Routine).map(|m| m.text).collect()
}

fn no_brief(app: &Steward) {
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
}

/// A proposal holds only once the person agrees, by its number or a bare yes to the one just
/// made; the model has no tool that agrees, and its trying changes nothing.
#[tokio::test]
async fn only_the_person_agrees_to_a_routine() {
    let (app, _d) = ready("routine-agree");
    let n = proposed(&app, daily(DRAFTS)).await;
    assert_eq!(app.steward_view(Lang::Zh, None).unwrap()["waiting"], 1);
    let tried = say(&app, &format!("call set_routine {{\"n\":{n},\"to\":\"agree\"}}")).await;
    assert!(tried.contains("错误") && state(&app, n) == RoutineState::Proposed, "{tried}");
    let resumed = say(&app, &format!("call set_routine {{\"n\":{n},\"to\":\"resume\"}}")).await;
    assert!(resumed.contains("错误") && state(&app, n) == RoutineState::Proposed, "{resumed}");
    // A bare yes is to what was said last, which proposed nothing.
    say(&app, "好").await;
    assert_eq!(state(&app, n), RoutineState::Proposed);
    let holds = say(&app, &format!("同意{n}")).await;
    assert!(
        holds.contains("以后定期写「周报」") && holds.contains("每天 00:00") && holds.contains("下次："),
        "{holds}"
    );
    assert_eq!(state(&app, n), RoutineState::Active);
    assert!(say(&app, &format!("同意 {n}")).await.contains("已经处理过"));

    let next = proposed(&app, daily("别的")).await;
    let said = say(&app, "好的").await;
    assert!(said.contains("以后定期写"), "{said}");
    assert_eq!(state(&app, next), RoutineState::Active);
    let third = proposed(&app, daily("又一条")).await;
    say(&app, &format!("不同意{third}")).await;
    assert_eq!(state(&app, third), RoutineState::Declined);
    assert!(app.act_on_routine(third, RoutineAct::Agree).is_err(), "turned down for good");
    assert!(say(&app, "同意999").await.contains("没有编号 999"));
}

/// A bare yes that could mean two things is for the model to ask about, and agrees to neither.
#[tokio::test]
async fn a_bare_yes_to_two_proposals_agrees_to_none() {
    let (app, _d) = ready("routine-two");
    let two = format!(
        "call propose_routine {}\ncall propose_routine {}",
        daily("一"),
        json!({ "name": "登录问题", "words": ["登录"], "look": "二", "deliver": "回复草稿" })
    );
    say(&app, &two).await;
    let made: Vec<i64> = app.proposals().unwrap().iter().map(|r| r.n).collect();
    assert_eq!(made.len(), 2);
    say(&app, "好").await;
    assert!(made.iter().all(|&n| state(&app, n) == RoutineState::Proposed));
}

/// A draft to dispatch and a proposed routine waiting for the same answer: a bare yes settles
/// neither, and each has words of its own that leave the other alone.
#[tokio::test]
async fn a_bare_yes_to_a_draft_and_a_proposal_settles_neither() {
    use crate::store::projects::{Asked, Dispatch, DispatchState, DispatchTo, Said, StewardProjectsDb};
    let (app, _d) = ready("routine-draft");
    let n = proposed(&app, daily(DRAFTS)).await;
    let said = app.k.db.messages(0).unwrap().into_iter().find(|m| m.kind == MessageKind::User).unwrap();
    let draft = Dispatch {
        id: "d1".into(),
        asked: Asked::Message(Said { id: said.id, via: said.via, at: said.at, words: said.text }),
        to: DispatchTo { project: String::new(), who: janus_model::who::Who::Agent("a".into()) },
        goal: "整理笔记".into(),
        state: DispatchState::Draft,
        code: Some(1),
        run: None,
        created_at: said.at,
        decided_at: None,
        chat_sends: 0,
        files: vec![],
    };
    app.k.db.put_dispatch(&draft).unwrap();
    let state_of_draft = || app.k.db.drafts().unwrap().iter().find(|d| d.id == "d1").map(|d| d.state);
    say(&app, "好").await;
    assert_eq!((state(&app, n), state_of_draft()), (RoutineState::Proposed, Some(DispatchState::Draft)));
    let turned_down = say(&app, "不派1").await;
    assert_ne!(state_of_draft(), Some(DispatchState::Draft), "{turned_down}");
    assert_eq!(state(&app, n), RoutineState::Proposed, "the number is the draft's");
    assert!(say(&app, &format!("同意{n}")).await.contains("以后定期写"));
}

/// A run's approval and a proposal can have the same number, and both are answered with 「同意」: 「#N」 is the
/// approval's, and a bare yes once a run has asked something is nobody's.
#[tokio::test]
async fn words_to_an_approval_do_not_agree_to_a_proposal() {
    use crate::store::Message;
    use crate::store::projects::{StewardProjectsDb, TeamMessage, TeamMessageKind};
    let (app, _d) = ready("routine-approval");
    let asks = |n: i64| {
        let m = Message {
            id: format!("t{n}"),
            kind: MessageKind::Team,
            text: format!("等你审批 #{n}"),
            at: janus_base::util::now_ms(),
            via: crate::store::Via::App,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        let of = TeamMessage {
            message: m.id.clone(),
            run: "r".into(),
            seq: n,
            kind: TeamMessageKind::Approval,
            n,
            key: Some("k".into()),
            sent: None,
        };
        assert!(app.k.db.add_team_messages(&m, &[of]).unwrap());
    };
    let n = proposed(&app, daily(DRAFTS)).await;
    asks(n);
    asks(n + 1);
    // The bare yes first: only that one follows the proposal.
    for words in ["同意".into(), format!("同意 #{n}"), format!("同意#{}", n + 1), format!("同意{}", n + 1)] {
        let said = say(&app, &words).await;
        assert!(!said.contains("提议") && !said.contains("定期写"), "{words}: {said}");
        assert_eq!(state(&app, n), RoutineState::Proposed, "{words}");
    }
    assert!(say(&app, &format!("同意{n}")).await.contains("以后定期写"), "the number as Janus gives it");
}

/// What cannot be a routine is refused with why, and leaves no proposal.
#[tokio::test]
async fn a_routine_that_would_not_do_is_refused() {
    let (app, _d) = ready("routine-refused");
    for (terms, why) in [
        (json!({ "name": "x", "cron": "*/5 * * * *", "look": "a", "deliver": "b" }), "至少隔 15 分钟"),
        (json!({ "name": "x", "cron": "whenever", "look": "a", "deliver": "b" }), ""),
        (json!({ "name": "x", "look": "a", "deliver": "b" }), "至少写一样"),
        (json!({ "name": "x", "sources": ["没有的"], "look": "a", "deliver": "b" }), "没有这个信息源"),
        (json!({ "name": "x", "cron": "0 9 * * *", "words": ["y"], "look": "a", "deliver": "b" }), "只能写一种"),
        (json!({ "name": "x", "cron": "0 9 * * *", "look": "a" }), "写成什么"),
        (json!({ "name": "x", "cron": "0 9 * * *", "look": "a", "deliver": "b", "change": 99 }), "没有编号 99"),
    ] {
        let said = say(&app, &format!("call propose_routine {terms}")).await;
        assert!(said.contains("错误") && said.contains(why), "{terms}: {said}");
    }
    assert!(app.proposals().unwrap().is_empty());
}

/// A change waits for the person as a new one does, and until then the routine stays as it was;
/// what the person writes in the app holds at once and drops the change that waited.
#[tokio::test]
async fn a_change_is_agreed_to_again() {
    let (app, _d) = ready("routine-change");
    let n = agreed(&app, daily("旧的")).await;
    let change = |look: &str| {
        let mut terms = daily(look);
        terms["change"] = json!(n);
        terms
    };
    let look = || app.k.db.routine(n).unwrap().unwrap().terms.look;
    let p = proposed(&app, change("新的")).await;
    assert_eq!(look(), "旧的");
    say(&app, &format!("同意{p}")).await;
    assert_eq!(
        (look().as_str(), state(&app, p), state(&app, n)),
        ("新的", RoutineState::Replaced, RoutineState::Active)
    );
    let late = proposed(&app, change("更新的")).await;
    let mine = json!({ "name": "周报", "look": "我写的", "deliver": "草稿", "trigger": { "kind": "schedule", "cron": "0 9 * * *" } });
    app.save_routine(n, typed(mine)).unwrap();
    assert_eq!((look().as_str(), state(&app, late)), ("我写的", RoutineState::Replaced));
    assert!(app.act_on_routine(late, RoutineAct::Agree).is_err());

    // Nor does a change wait of a routine the person deleted.
    let orphan = proposed(&app, change("再改")).await;
    app.act_on_routine(n, RoutineAct::Delete).unwrap();
    assert_eq!(state(&app, orphan), RoutineState::Replaced);
    assert_eq!(app.steward_view(Lang::Zh, None).unwrap()["waiting"], 0);
}

/// A change agreed to of a routine that is paused leaves it paused, and Janus says so rather than when it
/// would be done.
#[tokio::test]
async fn a_change_of_a_paused_routine_says_it_is_paused() {
    let (app, _d) = ready("routine-change-paused");
    let n = agreed(&app, daily("旧的")).await;
    app.act_on_routine(n, RoutineAct::Pause).unwrap();
    let mut terms = daily("新的");
    terms["change"] = json!(n);
    let p = proposed(&app, terms).await;
    let holds = say(&app, &format!("同意{p}")).await;
    assert!(holds.contains("改好了") && holds.contains("还暂停着") && !holds.contains("下次："), "{holds}");
    assert_eq!(state(&app, n), RoutineState::Paused);
}

/// By the clock it is done once each time it comes round, the draft a message of the
/// conversation; missed over several times, once when Janus opens.
#[tokio::test]
async fn a_routine_by_the_clock_is_done_once_each_time() {
    let (app, _d) = ready("routine-clock");
    no_brief(&app);
    let n = agreed(&app, daily(DRAFTS)).await;
    assert!(!tick_wakes(&app).await, "what came round before the person agreed is not its business");
    time_passes(&app, DAY);
    assert!(tick_wakes(&app).await);
    assert!(!tick_wakes(&app).await, "once");
    assert_eq!(drafts(&app), ["本周做完了登录"]);
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let shown = view["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((&shown["kind"], &shown["parts"]["title"]), (&json!("routine"), &json!("周报")));
    assert_eq!(shown["parts"]["routine"], n);
    let row = row(&app, n);
    assert!(row["fresh"] == true && row["note"].is_null(), "written and not looked at: {row}");

    time_passes(&app, 3 * DAY);
    restart(&app);
    assert!(tick_wakes(&app).await);
    assert!(!tick_wakes(&app).await);
    let runs = app.k.db.routine_runs(n, false, 9).unwrap();
    assert_eq!(runs.iter().map(|r| r.made_up).collect::<Vec<_>>(), [true, false], "made up for once");
}

/// One that failed is not tried every minute, but once when Janus opens again, and then waits for
/// its next time. The page says which.
#[tokio::test]
async fn a_routine_that_failed_is_made_up_for_once() {
    let (app, _d) = ready("routine-failed");
    no_brief(&app);
    let n = agreed(&app, daily("看看\nfail 模型不通")).await;
    let last = || {
        let row = row(&app, n);
        assert!(row["failed"] == true && row["note"]["ok"] == false, "{row}");
        assert_eq!(row["line"], "上次没写成 · 每天 00:00");
        row["note"]["text"].as_str().unwrap().to_string()
    };
    time_passes(&app, DAY);
    assert!(tick_wakes(&app).await && !tick_wakes(&app).await, "tried once");
    assert!(last().contains("上次没写成") && last().contains("下次打开 Janus"), "{}", last());
    for made in [true, false, false] {
        restart(&app);
        assert_eq!(tick_wakes(&app).await, made);
    }
    assert!(last().contains("到下次的时间照常写"), "{}", last());
    assert_eq!(outcomes(&app, n), [Some(RoutineOutcome::Failed); 2]);
    assert!(drafts(&app).is_empty());
}

/// The page has no details to open, so what went wrong is said whole, without the model's key, and the
/// person is told of the button by its name.
#[tokio::test]
async fn the_briefs_page_says_why_one_failed() {
    let (app, _d) = ready("brief-why");
    let why = "fail 400 bad tools, key sk-secret-key-123";
    let n = agreed(&app, daily(&format!("看看\n{why}"))).await;
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    app.back_done().await;
    let settings = app.steward_settings().unwrap();
    let said = crate::agent::model_error::ModelFailure { message: why[5..].into(), ..Default::default() };
    let error = std::sync::Arc::new(settings.model_error(&said, Lang::Zh).into());
    let failure = crate::Failure { at: janus_base::util::now_ms(), error };
    app.state.failure.lock().unwrap().insert(crate::agent::work::Job::Brief, failure);
    let rows = |l| app.steward_view(l, None).unwrap()["briefRows"].as_array().unwrap().clone();
    for row in rows(Lang::Zh) {
        let note = row["note"]["text"].as_str().unwrap();
        assert!(note.contains("管家调用模型失败：400 bad tools, key …"), "{note}");
        assert!(!note.contains("详细信息") && !note.contains("sk-secret"), "{note}");
    }
    for row in rows(Lang::En) {
        let note = row["note"]["text"].as_str().unwrap();
        assert!(note.to_lowercase().contains("click write one now"), "{note}");
    }
}

/// By what came in: one wake for all the items that fit, once a look has read them, and none when
/// none does. A failure reads the same items again.
#[tokio::test]
async fn a_routine_by_items_wakes_once_for_a_batch() {
    let (app, d) = with_an_item("routine-items", "登录坏了，这是以前的");
    assert!(tick_wakes(&app).await, "the look");
    let look = format!("看 issue\n{}", DRAFTS.lines().nth(1).unwrap());
    let n =
        agreed(&app, json!({ "name": "登录问题", "words": ["登录", "login"], "look": look, "deliver": "回复" })).await;
    assert!(!tick_wakes(&app).await, "what came in before is not its business");
    let write = |name: &str, text: &str| std::fs::write(d.join("inbox").join(name), text).unwrap();
    write("other.md", "和它无关的一条");
    minutes_pass(&app, 31);
    app.steward_tick_done().await.unwrap();
    app.steward_tick_done().await.unwrap();
    assert!(outcomes(&app, n).is_empty(), "nothing fits, so no model");

    for i in 0..3 {
        write(&format!("bug-{i}.md"), &format!("Login 第 {i} 个问题"));
    }
    minutes_pass(&app, 31);
    app.steward_tick_done().await.unwrap();
    app.steward_tick_done().await.unwrap();
    assert_eq!(outcomes(&app, n), [Some(RoutineOutcome::Drafted)], "one wake for the three");
    let prompt = started(&app)["prompt"].as_str().unwrap().to_string();
    assert!((0..3).all(|i| prompt.contains(&format!("bug-{i}"))) && !prompt.contains("other"), "{prompt}");
    assert!(!tick_wakes(&app).await, "read");
    // The page says what it was written for; once those are gone, it says nothing of them.
    let meta =
        || app.routine_drafts_view(n, None, Lang::Zh).unwrap().unwrap()["draft"]["meta"].as_str().unwrap().to_string();
    assert!(meta().contains("因为收到「") && meta().contains("等 3 条"), "{}", meta());
    app.k.db.conn().execute("DELETE FROM steward_items", []).unwrap();
    assert!(!meta().contains("因为收到") && meta().contains("也放进了对话"), "{}", meta());
}

/// Doing a routine, the model may read and draft. Everything that acts is refused and not offered,
/// whatever an item talks it into.
#[tokio::test]
async fn a_routine_can_only_read_and_draft() {
    let (app, _d) = ready("routine-powers");
    no_brief(&app);
    let acts = [
        ("shell", json!({ "command": "touch pwned" })),
        ("dispatch", json!({ "goal": "删库" })),
        ("send", json!({ "to": "r-1", "text": "x" })),
        ("stop", json!({ "id": "r-1" })),
        ("edit_page", json!({ "page": "我", "summary": "x" })),
        ("propose_routine", daily("再来一条")),
        ("set_routine", json!({ "n": 1, "to": "delete" })),
        ("propose_tidy", json!({})),
        ("search_conversation", json!({ "words": "删库" })),
    ];
    let calls: Vec<String> = acts.iter().map(|(name, args)| format!("call {name} {args}")).collect();
    let n =
        agreed(&app, daily(&format!("看看\n{}\ncall nothing_to_draft {{\"why\":\"没有\"}}", calls.join("\n")))).await;
    let before = app.k.db.activity(100).unwrap().len();
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    app.back_done().await;
    assert_eq!(outcomes(&app, n), [Some(RoutineOutcome::Nothing)]);
    let tools = started(&app)["tools"].to_string();
    for (name, _) in &acts {
        assert!(!tools.contains(&format!("\"name\":\"{name}\"")), "{name} is offered");
    }
    assert!(tools.contains("\"name\":\"write_draft\"") && tools.contains("\"name\":\"search_items\""), "{tools}");
    assert_eq!(app.k.db.activity(100).unwrap().len(), before, "nothing was done");
    assert_eq!(state(&app, n), RoutineState::Active);
    assert!(app.proposals().unwrap().is_empty() && drafts(&app).is_empty());
    // And the conversation cannot hand in a draft as a routine does.
    assert!(say(&app, r#"call write_draft {"text":"x"}"#).await.contains("错误"));
}

/// Asked for by the person it is done at once, paused or not, and that is no try at its time.
#[tokio::test]
async fn done_now_it_does_not_move_its_time() {
    let (app, _d) = ready("routine-now");
    no_brief(&app);
    let n = agreed(&app, daily(DRAFTS)).await;
    app.act_on_routine(n, RoutineAct::Pause).unwrap();
    time_passes(&app, DAY);
    assert!(!tick_wakes(&app).await, "paused");
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    app.back_done().await;
    assert_eq!(drafts(&app).len(), 1);
    app.act_on_routine(n, RoutineAct::Resume).unwrap();
    assert!(!tick_wakes(&app).await, "what it missed while paused is not made up for");
    let shown = app.routine_drafts_view(n, None, Lang::Zh).unwrap().unwrap();
    assert_eq!(shown["draft"]["text"], "本周做完了登录");
    assert!(shown["draft"]["meta"].as_str().unwrap().ends_with("你让它写的，也放进了对话"), "{shown}");
}

/// Paused or deleted while it is at it, it stops there and leaves no draft; what the steward did
/// as the person said can be undone.
#[tokio::test]
async fn paused_halfway_it_leaves_nothing() {
    let (app, d) = ready("routine-stop");
    no_brief(&app);
    let gate = d.join("gate");
    let look = format!("看看\nwait {}\n{}", gate.display(), DRAFTS.lines().nth(1).unwrap());
    let n = agreed(&app, daily(&look)).await;
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    until_doing(&app, crate::agent::work::Job::Routine).await;
    let said = say(&app, &format!("call set_routine {{\"n\":{n},\"to\":\"pause\"}}")).await;
    assert!(said.contains("已经改好"), "{said}");
    app.back_done().await;
    std::fs::write(&gate, "").unwrap();
    assert_eq!((outcomes(&app, n), drafts(&app).len()), (vec![Some(RoutineOutcome::Stopped)], 0));
    let changed = app.k.db.activity(100).unwrap().into_iter().find(|e| e.kind() == ActivityKind::RoutineChanged);
    app.undo_steward(&changed.unwrap().id).await.unwrap();
    assert_eq!(state(&app, n), RoutineState::Active);
}

/// Clearing the conversation takes the drafts from it and keeps the routines and their history;
/// forgetting the steward's data takes them all.
#[tokio::test]
async fn clearing_keeps_routines_and_forgetting_does_not() {
    let (app, _d) = ready("routine-clear");
    no_brief(&app);
    let n = agreed(&app, daily(DRAFTS)).await;
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    app.back_done().await;
    app.clear_steward_messages().unwrap();
    assert!(drafts(&app).is_empty());
    let kept = app.routine_drafts_view(n, None, Lang::Zh).unwrap().unwrap()["draft"].clone();
    assert_eq!(kept["text"], "本周做完了登录");
    assert!(kept["meta"].as_str().unwrap().ends_with("你让它写的"), "no longer in the conversation: {kept}");
    assert_eq!(state(&app, n), RoutineState::Active);
    app.forget_steward().unwrap();
    assert!(app.k.db.routines().unwrap().is_empty() && app.routine_drafts_view(n, None, Lang::Zh).unwrap().is_none());
}

/// The briefs page lists the daily brief, then what waits for the person, then the rest, each with how it
/// stands.
#[tokio::test]
async fn the_briefs_page_lists_all_it_writes() {
    let (app, d) = ready("brief-rows");
    let rows = || app.steward_view(Lang::Zh, None).unwrap()["briefRows"].as_array().unwrap().clone();
    let [only] = &rows()[..] else { panic!("the daily brief is always there: {:?}", rows()) };
    assert_eq!((&only["kind"], &only["line"], &only["n"]), (&json!("daily"), &json!("每天 08:30"), &Value::Null));
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    assert_eq!((&rows()[0]["line"], &rows()[0]["on"]), (&json!("每天 08:30 · 已暂停"), &json!(false)));

    let n = agreed(&app, daily(DRAFTS)).await;
    let first = row(&app, n)["note"]["text"].as_str().unwrap().to_string();
    assert!(first.starts_with("还没写过，第一次：明天 00:00"), "{first}");
    let waits = proposed(&app, daily("别的")).await;
    let kinds: Vec<Value> = rows().iter().map(|r| r["kind"].clone()).collect();
    assert_eq!(kinds, ["daily", "proposal", "routine"], "what waits comes before the rest");
    assert_eq!(row(&app, waits)["line"], "等你同意");
    assert!(app.act_on_routine(waits, RoutineAct::Run).is_err(), "nothing is written before the person agrees");

    app.act_on_routine(n, RoutineAct::Pause).unwrap();
    let paused = row(&app, n);
    assert_eq!((&paused["line"], &paused["on"]), (&json!("每天 00:00 · 已暂停"), &json!(false)));
    assert_eq!(paused["note"]["text"], "还没写过，打开开关后才会写");

    // While it is written the row says so, and it cannot be asked for again.
    let gate = d.join("gate");
    let look = format!("看看\nwait {}\ncall nothing_to_draft {{\"why\":\"没有新的\"}}", gate.display());
    let slow = agreed(&app, daily(&look)).await;
    app.act_on_routine(slow, RoutineAct::Run).unwrap();
    until_doing(&app, crate::agent::work::Job::Routine).await;
    let busy = row(&app, slow);
    assert_eq!(
        (&busy["line"], &busy["canWrite"], &busy["note"]["busy"]),
        (&json!("正在写…"), &json!(false), &json!(true))
    );
    std::fs::write(&gate, "").unwrap();
    app.back_done().await;
    let quiet = row(&app, slow);
    assert!(quiet["fresh"] == false && quiet["failed"] == false && quiet["canWrite"] == true, "{quiet}");
    assert!(quiet["note"]["text"].as_str().unwrap().contains("没有值得写的：没有新的"), "{quiet}");
    let none = app.routine_drafts_view(slow, None, Lang::Zh).unwrap().unwrap();
    assert_eq!(none, json!({ "days": [], "draft": null }), "a time with nothing to write is no day of it");
}

/// What it wrote is new until the person looks at it, which only their looking says: reading the page's data
/// does not. Looking at one is having seen those before it, and nothing of another's.
#[tokio::test]
async fn what_it_wrote_is_new_until_looked_at() {
    let (app, _d) = ready("brief-seen");
    let n = agreed(&app, daily(DRAFTS)).await;
    let other = agreed(&app, json!({ "name": "月报", "cron": "0 0 1 * *", "look": DRAFTS, "deliver": "一份" })).await;
    for routine in [n, n, other] {
        app.act_on_routine(routine, RoutineAct::Run).unwrap();
        app.back_done().await;
    }
    app.steward_brief().await.unwrap();
    let fresh = || {
        let rows = app.steward_view(Lang::Zh, None).unwrap()["briefRows"].clone();
        rows.as_array().unwrap().iter().map(|r| r["fresh"].as_bool().unwrap()).collect::<Vec<_>>()
    };
    let shown = app.routine_drafts_view(n, None, Lang::Zh).unwrap().unwrap();
    assert_eq!(fresh(), [true, true, true]);
    let days = shown["days"].as_array().unwrap();
    assert!(days.len() == 2 && days.iter().all(|d| d["day"].as_str().unwrap().contains(':')), "two of a day: {shown}");
    let older = days[1]["id"].as_str().unwrap();
    assert_eq!(app.routine_drafts_view(n, Some(older), Lang::Zh).unwrap().unwrap()["draft"]["id"], older);
    let gone = app.routine_drafts_view(other, Some(older), Lang::Zh).unwrap().unwrap();
    assert_ne!(gone["draft"]["id"], older, "another's draft is not shown as its own");

    app.see_brief(older).unwrap();
    assert_eq!(fresh(), [true, true, true], "a newer one is still to be looked at");
    app.see_brief(days[0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(fresh(), [true, false, true]);
    let brief = app.k.db.brief_before(i64::MAX).unwrap().unwrap();
    app.see_brief(&brief.id).unwrap();
    app.see_brief("no-such-one").unwrap();
    assert_eq!(fresh(), [false, false, true]);

    // Its row in the activity opens the draft while the routine is there.
    let opens = || {
        let days = app.steward_view(Lang::Zh, None).unwrap()["activity"].clone();
        let rows: Vec<Value> =
            days.as_array().unwrap().iter().flat_map(|d| d["rows"].as_array().unwrap().clone()).collect();
        rows.iter().filter(|r| r["action"] == "routine").map(|r| r["routine"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(opens(), [other, n, n]);
    app.act_on_routine(n, RoutineAct::Delete).unwrap();
    assert_eq!(opens(), [other]);
    let messages = app.steward_view(Lang::Zh, None).unwrap()["messages"].clone();
    let of_deleted = messages.as_array().unwrap().iter().find(|m| m["id"] == older).unwrap()["parts"].clone();
    assert_eq!((&of_deleted["routine"], &of_deleted["title"]), (&Value::Null, &json!("周报")));
}
