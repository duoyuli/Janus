//! The brief of a day with nothing new is left out without waking the agent, and the page says so; anything
//! that may be news has it written.

use crate::Steward;
use crate::store::activity::{
    Activity, ActivityData, ActivityKind, BriefLog, FollowUpClosedLog, FollowUpLog, SuggestedLog, TidyLookedLog, Timed,
    WikiLog,
};
use crate::store::tidy::{PlanState, TidyDb, TidyPlan};
use crate::store::wiki::{FollowUp, NotedBy, Standing, Suggestion, SuggestionAction, SuggestionState, WikiDb};
use crate::store::{LastBrief, Message, MessageKind, StewardDb, Via};
use crate::testkit::typed;
use crate::tests::ready;
use crate::wiki::store::Author;
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

/// Open follow-up `id`, due at `due`.
pub(crate) fn open_follow_up(app: &Steward, id: &str, due: i64) {
    let f = FollowUp {
        id: id.into(),
        text: format!("跟进 {id}"),
        due: Some(due),
        standing: Standing::Open,
        created_at: now_ms() - 30 * DAY,
        by: NotedBy::Steward,
        project: None,
        page: None,
        sent: None,
    };
    assert!(app.k.db.add_follow_up(&f).unwrap());
}

/// Plan `p` to tidy a folder, proposed at `at`.
fn open_plan(app: &Steward, at: i64) {
    let plan = TidyPlan {
        id: "p".into(),
        source: "s".into(),
        path: "/tmp/x".into(),
        title: "收拾下载".into(),
        why: String::new(),
        changes: vec![],
        state: PlanState::Open,
        created_at: at,
        decided_at: None,
    };
    app.k.db.add_tidy_plan(&plan).unwrap();
}

/// A brief gathered at `ms` that did nothing itself.
pub(crate) fn since(ms: i64) -> LastBrief {
    LastBrief { id: "b".into(), gathered: ms }
}

/// How long the agent took over the last brief of `briefed`.
const WRITING: i64 = 10 * 60 * 1000;

/// A steward whose last brief was yesterday's, gathered at noon and written `WRITING` later, with today's due;
/// and when it was gathered.
fn briefed(name: &str) -> (Arc<Steward>, PathBuf, i64) {
    let (app, d) = ready(name);
    app.save_steward_settings(typed(json!({ "briefOn": true, "briefAt": "00:00" }))).unwrap();
    let last = app.k.clock().today().0 - 12 * HOUR;
    let brief = Message {
        id: "b-last".into(),
        kind: MessageKind::Brief,
        text: "昨天的简报".into(),
        at: last + WRITING,
        via: Via::App,
        images: vec![],
        files: vec![],
        passed_on: None,
        note: String::new(),
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    app.k.db.put_brief(&brief, BriefLog { brief: brief.id.clone(), collected: vec![] }, last, last).unwrap();
    (app, d, last)
}

fn left_out(app: &Steward) -> bool {
    app.k.db.latest_activity(ActivityKind::BriefNothing).unwrap().is_some()
}

/// The note of the daily brief's row on the page.
fn note(app: &Steward, l: Lang) -> Value {
    app.steward_view(l, None).unwrap()["briefRows"][0]["note"].clone()
}

/// The minute's check: whether the agent was woken.
async fn wakes(app: &Arc<Steward>) -> bool {
    let start = app.k.cfg.layout.steward_tmp().join("start.json");
    let _ = std::fs::remove_file(&start);
    app.steward_tick_done().await.unwrap();
    janus_base::testkit::until("the brief is over", || !app.state.briefing.is_up()).await;
    start.exists()
}

/// Record `id` of `kind` with an event of `what`, at `at`.
fn event(app: &Steward, id: &str, kind: RecordKind, what: EventKind, data: Value, at: i64) {
    if app.k.db.record(id).unwrap().is_none() {
        app.k.db.insert_record(id, kind, "查一下", "/tmp", &json!({}), at).unwrap();
    }
    let mut e = ev(what, Actor::Janus, "").data(data).into_event(id, LogOwner::Run);
    e.ts = at;
    app.k.db.insert_event(&e).unwrap();
}

/// Nothing since the last brief but what it told of already and what is no result: no agent, no message, and
/// the page says it looked. It is not looked at again that day, whatever comes, but for the person's own ask.
#[tokio::test]
async fn a_day_with_nothing_new_has_no_brief_and_says_so() {
    let (app, _d, last) = briefed("brief-nothing");
    crate::testkit::link_wechat(&app);
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    let chat = RecordKind::Solo(SoloKind::Chat);
    open_follow_up(&app, "overdue", last - 5 * DAY);
    open_follow_up(&app, "far", now_ms() + 20 * DAY);
    event(&app, "c-old", chat, EventKind::MemberStatus, json!({ "note": "turn_over" }), last - HOUR);
    event(&app, "c-busy", chat, EventKind::MemberStatus, json!({ "note": "working" }), last + HOUR);
    event(&app, "tidying", RecordKind::Solo(SoloKind::Consolidation), EventKind::RunFailed, json!({}), last + HOUR);

    assert!(!wakes(&app).await, "the agent is not woken");
    assert!(left_out(&app));
    let written =
        || app.k.db.messages(last + WRITING + 1).unwrap().iter().filter(|m| m.kind == MessageKind::Brief).count();
    assert_eq!(written(), 0);
    let count = "SELECT count(*) FROM steward_outbox WHERE kind = 'brief'";
    let to_go = || app.k.db.conn().query_row(count, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(to_go(), 0, "nothing goes to the chat app");
    let (zh, en) = (note(&app, Lang::Zh), note(&app, Lang::En));
    let said = zh["text"].as_str().unwrap();
    assert!(said.starts_with("今天") && said.ends_with("看过了，没有新情况"), "{zh}");
    let said = en["text"].as_str().unwrap();
    assert!(said.starts_with("Looked today at ") && said.ends_with(": nothing new"), "{en}");
    assert_eq!((&zh["ok"], &zh["busy"]), (&json!(true), &json!(false)));
    let activity = app.steward_view(Lang::Zh, None).unwrap()["activity"].clone();
    assert!(activity.as_array().unwrap().len() == 1 && activity[0]["day"] == "昨天", "no row of its own: {activity}");

    // What comes later in the day waits for tomorrow, Janus opened again or not.
    event(&app, "c-new", chat, EventKind::MemberStatus, json!({ "note": "turn_over" }), now_ms());
    crate::made_up_tests::restart(&app);
    assert!(app.brief_due(&app.steward_settings().unwrap()).unwrap().is_none());
    assert!(!app.once_more(Timed::Brief, &app.steward_settings().unwrap()).unwrap());
    assert!(!wakes(&app).await);

    app.steward_brief().await.unwrap();
    assert_eq!(written(), 1, "the person's own is written");
    assert_eq!(to_go(), 1);
    assert!(note(&app, Lang::Zh).is_null(), "and nothing says there was nothing");
}

/// The next day nothing came of is looked at anew, and what came after the day left out is not lost.
#[tokio::test]
async fn what_came_after_a_day_left_out_is_in_the_next() {
    let (app, _d, last) = briefed("brief-after-nothing");
    assert!(!wakes(&app).await && left_out(&app));
    event(&app, "r", RecordKind::Goal, EventKind::RunDelivered, json!({}), now_ms());
    crate::made_up_tests::minutes_pass(&app, 24 * 60);
    assert!(wakes(&app).await);
    let messages = app.k.db.messages(last + WRITING + 1).unwrap();
    assert!(messages.iter().any(|m| m.kind == MessageKind::Brief), "{messages:?}");
}

/// Each of these alone is news, and the agent is told of it.
#[tokio::test]
async fn whatever_may_be_news_has_the_brief_written() {
    type Case = (&'static str, fn(&Steward, i64), &'static str);
    let cases: &[Case] = &[
        ("came within two days", |app, last| open_follow_up(app, "soon", last + 2 * DAY + 1), "跟进 soon"),
        ("came due since", |app, last| open_follow_up(app, "past", last + 1), "跟进 past（截止"),
        (
            "due today, told of before",
            |app, _| open_follow_up(app, "today", app.k.clock().today().0 + DAY - 1),
            "跟进 today（截止",
        ),
        (
            "the steward closed one",
            |app, last| {
                open_follow_up(app, "closed", last + 30 * DAY);
                let log =
                    FollowUpClosedLog { follow_up: "closed".into(), text: "寄合同".into(), why: "寄了".into() };
                app.k.db.add_activity(&Activity::new(ActivityData::FollowUpClosed(log), None, last + 1)).unwrap();
            },
            "关掉了：寄合同",
        ),
        (
            "a page of the wiki",
            |app, _| {
                app.wiki().ensure(Lang::Zh).unwrap();
                app.wiki().write("主题/发布", "# 发布\n\n周五发布。\n").unwrap();
                app.wiki().commit(&["主题/发布.md"], Author::Steward, "x").unwrap();
            },
            "- 发布",
        ),
        (
            "a delivery",
            |app, last| event(app, "r", RecordKind::Goal, EventKind::RunDelivered, json!({}), last + 1),
            "- r · 任务",
        ),
        (
            "a failure",
            |app, last| event(app, "r", RecordKind::Goal, EventKind::RunFailed, json!({}), last + 1),
            "- r · 任务",
        ),
        (
            "a chat's turn over",
            |app, last| {
                let over = json!({ "note": "turn_over" });
                event(app, "c", RecordKind::Solo(SoloKind::Chat), EventKind::MemberStatus, over, last + 1);
            },
            "- c · 对话",
        ),
        (
            "a Loop's wake over",
            |app, last| {
                let kind = RecordKind::Solo(SoloKind::Loop);
                event(app, "l", kind, EventKind::LoopSlept, json!({ "summary": "看过了" }), last + 1);
            },
            "- l · ",
        ),
        ("a plan that waits for the person", |app, last| open_plan(app, last + 1), "收拾下载"),
    ];
    for (i, (what, happens, told)) in cases.iter().enumerate() {
        let (app, _d, last) = briefed(&format!("brief-news-{i}"));
        happens(&app, last);
        let words = app.brief_materials(Some(&since(last))).unwrap().words(&app.k.clock(), Lang::Zh);
        assert!(words.contains(told), "{what}: {words}");
        assert!(wakes(&app).await && !left_out(&app), "{what}");
    }
}

/// A look that failed may have left news unread: the brief is asked for all the same.
#[tokio::test]
async fn a_look_that_failed_does_not_leave_the_brief_out() {
    let (app, d, _) = briefed("brief-look-failed");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "周五前回复王总").unwrap();
    crate::tests::folder(&app, &f);
    let sidecar =
        app.k.cfg.layout.steward_sidecar().join(crate::sidecar::version(&app.k.assets.sidecar)).join("sidecar.mjs");
    std::fs::write(&sidecar, "raise SystemExit(1)").unwrap();
    wakes(&app).await;
    assert!(!left_out(&app));
    assert_eq!(note(&app, Lang::Zh)["ok"], false, "it was asked for, and failed as the look did");
}

/// A page put back as it was did not change, nor one made and taken out again; one that reads otherwise did,
/// unless it is private.
#[tokio::test]
async fn only_pages_that_read_otherwise_changed() {
    let (app, _d, _) = briefed("brief-pages");
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    let put = |name: &str, text: &str| {
        store.write(name, text).unwrap();
        store.commit(&[&format!("{name}.md")], Author::Steward, "x").unwrap();
    };
    put("主题/发布", "# 发布\n\n周五发布。\n");
    put("主题/体检", "---\nprivate: true\n---\n# 体检\n\n正常。\n");
    // Git dates a commit by the second: the next one is told from these.
    let from = (now_ms() / 1000 + 1) * 1000;
    tokio::time::sleep(std::time::Duration::from_millis((from - now_ms()) as u64 + 5)).await;
    let news = || app.brief_materials(Some(&since(from))).unwrap().is_news();
    put("主题/发布", "# 发布\n\n周四发布。\n");
    assert!(news());
    put("主题/发布", "# 发布\n\n周五发布。\n");
    put("主题/临时", "# 临时\n\n记一下。\n");
    store.remove("主题/临时").unwrap();
    store.commit(&["主题/临时.md"], Author::Steward, "x").unwrap();
    put("主题/体检", "---\nprivate: true\n---\n# 体检\n\n偏高。\n");
    assert!(!news(), "{}", app.brief_materials(Some(&since(from))).unwrap().words(&app.k.clock(), Lang::Zh));
}

/// The day's events are in it, collected whenever: one of today, one over several days that holds it. Not
/// those of other days.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn an_event_today_is_news() {
    use crate::connectors::connect_tests::{connect_on_this_mac, first_collected, ready_on_this_mac};
    let midnight = {
        let (app, _) = ready("brief-zone");
        app.k.clock().today().0
    };
    let event = |title: &str, from: i64, to: i64, all_day: bool| {
        json!({ "id": title, "title": title, "start": midnight + from, "end": midnight + to, "allDay": all_day,
                "location": "", "notes": "", "calendar": "工作", "subscribed": false, "declined": false,
                "attendees": 0, "organizer": "", "modified": midnight - 9 * DAY })
    };
    let other = [event("昨天的会", -5 * HOUR, -4 * HOUR, false), event("明天的会", DAY + HOUR, DAY + 2 * HOUR, false)];
    for (name, today) in [
        ("day-none", None),
        ("day-one", Some(event("今天的会", 15 * HOUR, 16 * HOUR, false))),
        ("day-across", Some(event("出差", -10 * HOUR, 2 * DAY, false))),
        ("day-whole", Some(event("休假", -DAY, 2 * DAY - 1000, true))),
    ] {
        let events: Vec<Value> = other.iter().cloned().chain(today.clone()).collect();
        let (app, _file, _log) = ready_on_this_mac(name, &json!({ "calendar": { "events": events, "allowed": true } }));
        let id = connect_on_this_mac(&app, "calendar").await;
        first_collected(&app, &id).await;
        let gathered = app.brief_materials(Some(&since(now_ms()))).unwrap();
        let words = gathered.words(&app.k.clock(), Lang::Zh);
        assert_eq!(gathered.is_news(), today.is_some(), "{name}: {words}");
        assert!(!words.contains("昨天的会") && !words.contains("明天的会"), "{words}");
        if let Some(today) = today {
            assert!(words.contains(today["title"].as_str().unwrap()), "{words}");
        }
    }
}

/// What the last brief's own run did after it was gathered is no news: a follow-up it noted, a page it wrote, a
/// change it suggests and a plan it proposed. The same done by another, as the brief was written, is.
#[tokio::test]
async fn what_the_last_brief_did_is_no_news_and_what_came_meanwhile_is() {
    for (by, news) in [("b-last", false), ("a-other", true)] {
        let (app, _d, last) = briefed(&format!("brief-own-{news}"));
        open_follow_up(&app, "noted", last + 30 * DAY);
        app.wiki().ensure(Lang::Zh).unwrap();
        app.wiki().write("主题/发布", "# 发布\n\n周五发布。\n").unwrap();
        let commit = app.wiki().commit(&["主题/发布.md"], Author::Steward, "x").unwrap().unwrap();
        let suggestion = Suggestion {
            id: "g".into(),
            page: "主题/体检".into(),
            item: None,
            action: SuggestionAction::Update,
            was: String::new(),
            text: "正常".into(),
            why: "报告".into(),
            refs: vec![],
            state: SuggestionState::Open,
            created_at: last + 1,
            decided_at: None,
        };
        app.k.db.put_suggestion(&suggestion).unwrap();
        open_plan(&app, last + 1);
        let planned = TidyLookedLog { source: "s".into(), name: "下载".into(), plan: Some("p".into()), count: 1 };
        for data in [
            ActivityData::FollowUp(FollowUpLog { follow_up: "noted".into(), text: "寄合同".into() }),
            ActivityData::Wiki(WikiLog {
                page: "主题/发布".into(), commit, author: Author::Steward, line: "x".into()
            }),
            ActivityData::Suggested(SuggestedLog {
                suggestion: "g".into(), page: "体检".into(), text: "正常".into()
            }),
            ActivityData::TidyLooked(planned),
        ] {
            app.k.db.add_activity(&Activity::new(data, Some(by.into()), last + 1)).unwrap();
        }
        let words = app.brief_materials(Some(&LastBrief { id: "b-last".into(), gathered: last })).unwrap();
        let words = words.words(&app.k.clock(), Lang::Zh);
        for told in ["记了：寄合同", "- 发布", "Wiki「体检」", "收拾下载"] {
            assert_eq!(words.contains(told), news, "{by}, {told}: {words}");
        }
        assert_eq!(wakes(&app).await, news, "{by}");
    }
}

/// What comes once a brief is gathered and before it is written is in the next, and counted for it, once: for a
/// brief asked for and for one written again the same day.
#[tokio::test]
async fn what_came_while_a_brief_was_written_is_in_the_next() {
    let (app, d, last) = briefed("brief-meanwhile");
    let inbox = d.join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    crate::tests::folder(&app, &inbox);
    let steered = app.k.cfg.layout.steward_tmp().join("steered");
    for (i, id) in ["first", "again"].into_iter().enumerate() {
        // The agent, started, is at another message when it is asked, so the brief waits after it was gathered.
        crate::tests::say(&app, "在吗").await;
        let _ = std::fs::remove_file(&steered);
        let go = d.join(format!("go-{id}"));
        let (a, text) = (app.clone(), format!("wait {}", go.display()));
        let busy = tokio::spawn(async move { crate::testkit::answered(&a, typed(json!({ "text": text }))).await });
        crate::tests::until_doing(&app, crate::agent::work::Job::Reply).await;
        let b = app.clone();
        let brief = tokio::spawn(async move { b.steward_brief().await });
        janus_base::testkit::until("the brief is asked for", || steered.exists()).await;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        event(&app, id, RecordKind::Goal, EventKind::RunDelivered, json!({}), now_ms());
        std::fs::write(inbox.join(format!("{id}.md")), "来了一条").unwrap();
        app.collect_steward(crate::SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        std::fs::write(&go, "").unwrap();
        busy.await.unwrap().unwrap();
        brief.await.unwrap().unwrap();

        let written = app.k.db.brief_before(i64::MAX).unwrap().unwrap();
        let (_, log) = app.k.db.brief_log(&written.id).unwrap().unwrap();
        assert_eq!(log.collected.iter().map(|s| s.count).sum::<usize>(), i, "what came before it was gathered");
        let next = app.brief_materials(Some(&written)).unwrap();
        let words = next.words(&app.k.clock(), Lang::Zh);
        assert!(next.is_news() && words.contains(&format!("- {id} · 任务")), "{words}");
        // Written again, it is of the whole day: from yesterday's on.
        assert!(!(id == "again" && words.contains("- first · ")), "told of in this one: {words}");
        let today = app.k.clock().today().0;
        assert_eq!(app.k.db.brief_before(today).unwrap(), Some(LastBrief { id: "b-last".into(), gathered: last }));
        assert_eq!(app.k.db.briefs().unwrap().len(), 2, "one a day");
    }
}

/// A brief gathered before midnight and written past it is that day's: the next day has its own, which begins
/// where this one was gathered, and takes nothing from it.
#[tokio::test]
async fn a_brief_written_past_midnight_is_of_the_day_it_was_gathered() {
    let (app, _d, last) = briefed("brief-midnight");
    let midnight = app.k.clock().today().0;
    let mut late = app.k.db.briefs().unwrap().remove(0);
    (late.id, late.at) = ("b-late".into(), midnight + 1);
    app.keep_brief(&late, midnight - HOUR).unwrap();
    assert_eq!(app.k.db.briefs().unwrap().len(), 1, "in place of yesterday's");
    event(&app, "r", RecordKind::Goal, EventKind::RunDelivered, json!({}), midnight - 1);
    event(&app, "old", RecordKind::Goal, EventKind::RunDelivered, json!({}), last + 1);
    assert!(wakes(&app).await);
    let briefs = app.k.db.briefs().unwrap();
    assert!(briefs.len() == 2 && briefs[1].id == "b-late", "{briefs:?}");
}
