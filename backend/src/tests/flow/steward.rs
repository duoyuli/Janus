//! The steward passing the person's asks on to a team: a goal run of the team, once per
//! message, drafted and sent on the person's go; what the run
//! asks and delivers written back into the steward's conversation; the person's answer passed
//! on. The steward is the stand-in sidecar (testdata/fake_pi.py), which calls the tools its
//! prompt names (`call <tool> <args>`).

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_steward::store::MessageKind;
use janus_steward::store::StewardDb;
use janus_steward::store::teams::StewardTeamsDb;
use janus_steward::store::teams::TeamMessageKind;
use janus_steward::store::wiki::FollowUpState;
use janus_steward::store::wiki::WikiDb;
use janus_steward::testkit::TestStewardDb;
use janus_steward::testkit::typed;

/// Set up the steward of `h`'s app with the team of its team at `access`, and note what
/// its runs do.
pub(super) fn steward(h: &Harness, access: &str) {
    janus_steward::testkit::stand_in_sidecar(&h.app.steward);
    janus_steward::testkit::set_up(&h.app.steward, json!({ "teams": { "ws": access } }));
    h.app.steward.watch_team_messages();
}

/// The person writes `text` in the app; the steward's answer, once its run has ended. The
/// answer by its id: a team's note can come after it in the conversation.
pub(super) async fn say(app: &Arc<App>, text: &str) -> String {
    let answer = app.steward.steward_message(typed(json!({ "text": text }))).await.unwrap();
    janus_steward::testkit::idle(&app.steward).await;
    let id = answer["id"].as_str().unwrap();
    app.k.db.messages(0).unwrap().into_iter().find(|m| m.id == id).expect("the answer is kept").text
}

fn dispatch(goal: &str) -> String {
    format!("call dispatch {}", json!({ "team": "ws", "goal": goal, "context": "用户上周提过这个" }))
}

/// The steward drafts `goal` for the team on the person's `words`, and they send it by its
/// number: the run it became.
async fn sent(app: &Arc<App>, words: &str, goal: &str) -> String {
    let answer = say(app, &format!("{words}\n{}", dispatch(goal))).await;
    assert!(answer.contains("草稿 1"), "{answer}");
    let went = say(app, "派1").await;
    assert!(went.starts_with("已派出草稿 1"), "{went}");
    dispatched_run(app)
}

/// The run dispatched to the team for the person's latest message.
fn dispatched_run(app: &App) -> String {
    let page = janus_kernel::records::RecordsPage {
        kind: RecordKind::Goal,
        team: Some("ws".into()),
        statuses: None,
        loop_id: None,
        before: None,
        limit: 10,
    };
    app.k.db.records_page(&page).unwrap().0.first().map(|r| r.id.clone()).expect("a run dispatched")
}

pub(super) async fn wait_note(app: &App, kind: TeamMessageKind) -> janus_steward::store::Message {
    for _ in 0..300 {
        let found = app
            .k
            .db
            .messages(0)
            .unwrap()
            .into_iter()
            .filter(|m| m.kind == MessageKind::Team)
            .find(|m| app.k.db.team_message(&m.id).unwrap().is_some_and(|n| n.kind == kind));
        if let Some(m) = found {
            return m;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("no {kind:?} note: {:?}", app.k.db.messages(0).unwrap());
}

pub(super) async fn lead_ready(app: &App, run: &str) {
    for _ in 0..300 {
        if app.runs.run(run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{run}'s lead did not start");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_goes_to_the_team_and_what_it_asks_and_delivers_comes_back() {
    let h = harness("steward-team", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let run = sent(&h.app, "把白屏修了", "修好 Safari 白屏").await;
    let row = h.app.k.db.record(&run).unwrap().unwrap();
    assert_eq!(row.origin, janus_model::record::status::RunOrigin::Steward);
    assert!(row.origin.dispatch_key().is_some_and(|k| k.starts_with("steward:u")));
    // The goal: what the steward wrote, then the person's words as Janus copied them, then the
    // steward's background, each said for what it is.
    assert!(row.goal.starts_with("修好 Safari 白屏\n\n用户的原话"), "{}", row.goal);
    assert!(row.goal.contains("「把白屏修了"), "{}", row.goal);
    assert!(row.goal.contains("管家补充的背景") && row.goal.contains("用户上周提过这个"), "{}", row.goal);
    let queued = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.queued").unwrap();
    assert_eq!(queued.actor, "steward");
    assert_eq!(queued.data.unwrap()["origin"]["kind"], "steward");

    // The lead asks the person: written into the conversation, numbered, by Janus.
    lead_ready(&h.app, &run).await;
    let (text, err) =
        tool(&h.app, &run, "lead", "ask_user", json!({ "question": "换正则还是加 polyfill？", "why": "只有你能定" }))
            .await;
    assert!(!err, "{text}");
    let asked = wait_note(&h.app, TeamMessageKind::Question).await;
    assert!(asked.text.starts_with("「ws」团队 · 提问 #1"), "{}", asked.text);
    assert!(asked.text.contains("换正则还是加 polyfill？"), "{}", asked.text);
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == asked.id.as_str()).unwrap();
    assert_eq!(card["parts"]["run"], run.as_str());
    assert_eq!(card["parts"]["src"], "提问 #1");

    // The person answers in the conversation; the steward passes it on with their words.
    let answer = say(&h.app, &format!("#1 换正则\ncall answer_run {}", json!({ "n": 1, "answer": "换正则" }))).await;
    assert!(answer.contains("已把 #1 的回复转给「ws」团队：换正则"), "{answer}");
    let answered = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.answered").unwrap();
    let d = answered.data.unwrap();
    assert_eq!(d["answer"], "换正则");
    assert!(d["note"].as_str().unwrap().contains("「#1 换正则"), "{d}");
    let again =
        say(&h.app, &format!("#1 加 polyfill\ncall answer_run {}", json!({ "n": 1, "answer": "加 polyfill" }))).await;
    assert!(again.contains("已经有人处理过了"), "a question is answered once: {again}");

    // Its next answer knows where the run stands without a tool.
    say(&h.app, "那个修得怎样了").await;
    let prompt = std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    assert!(prompt.contains(&format!("- {run} · 「ws」团队 · 修好 Safari 白屏")), "{prompt}");

    // The delivery comes back the same way.
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let delivered = wait_note(&h.app, TeamMessageKind::Delivered).await;
    assert!(delivered.text.contains("目标已完成"), "{}", delivered.text);
    assert_eq!(
        h.app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == MessageKind::Team).count(),
        2,
        "each event once"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person replies to an approval or a form in their own words, and the steward acts on it:
/// the option they picked, with what else they said passed to the session that asked; a form
/// filled in from what they said. Not with no option picked, nor with a field it must have
/// missing.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_approves_and_fills_in_by_replying() {
    let h = harness(
        "steward-approve",
        &[("lead", false), ("m1", false)],
        json!({ "T1": ["elicit"], "T2": ["permission"] }),
    );
    steward(&h, "ask");
    let run = sent(&h.app, "", "清理构建目录").await;
    lead_ready(&h.app, &run).await;
    let subtasks = json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    let reply = |n: i64, args: Value| {
        let mut args = args;
        args["n"] = json!(n);
        format!("#{n}\ncall answer_run {args}")
    };
    let said = |subtask: &'static str, what: &'static str| {
        move |e: &[Event]| {
            e.iter()
                .any(|e| e.subtask.as_deref() == Some(subtask) && e.kind.as_str() == "member.message" && e.text == what)
        }
    };

    // The form lists its fields; what it must have is asked for, not made up.
    let form = wait_note(&h.app, TeamMessageKind::Input).await;
    let n = h.app.k.db.team_message(&form.id).unwrap().unwrap().n;
    assert!(
        form.text.contains("- Name（name），必填") && form.text.contains(&format!("不想填就回「#{n} 不填」")),
        "{}",
        form.text
    );
    assert!(!form.text.contains("只能在 Mac"), "{}", form.text);
    let missing = say(&h.app, &reply(n, json!({ "content": {} }))).await;
    assert!(missing.contains("还缺必填的 name"), "{missing}");
    let filled = say(&h.app, &format!("名字叫 janus\n{}", reply(n, json!({ "content": { "name": "janus" } })))).await;
    assert!(filled.contains(&format!("已把 #{n} 的回复转给「ws」团队：填写")), "{filled}");
    wait_until(&h.app, &run, "T1 filled in", said("T1", "accept janus")).await;

    // The approval lists its options by letter, to answer in words.
    let asked = wait_note(&h.app, TeamMessageKind::Approval).await;
    let n = h.app.k.db.team_message(&asked.id).unwrap().unwrap().n;
    for line in ["rm -rf build", "A. 允许一次", "B. 始终允许（之后同类操作不再询问", "C. 拒绝", "回复时带上 #"]
    {
        assert!(asked.text.contains(line), "{line}: {}", asked.text);
    }
    let unsure = say(&h.app, &reply(n, json!({ "answer": "可以吧" }))).await;
    assert!(
        unsure.contains("批准要用户选一项") && unsure.contains("A. 允许一次"),
        "an approval needs an option: {unsure}"
    );
    let wrong = say(&h.app, &reply(n, json!({ "choice": "Z" }))).await;
    assert!(wrong.contains("没有选项 Z"), "{wrong}");

    // Asking how things stand approves nothing, whatever the model makes of it: the number is
    // not named, and the reply holds no option.
    let how = say(&h.app, &format!("现在怎样\ncall answer_run {}", json!({ "n": n, "choice": "B" }))).await;
    assert!(how.contains(&format!("没有点到 #{n}")), "{how}");
    assert!(!has(&events(&h.app, &run), "approval.granted"));

    // Picked by its words, with something more for the agent that asked.
    let approved = say(
        &h.app,
        &format!("始终允许，别删 src\n{}", reply(n, json!({ "choice": "始终允许", "answer": "别删 src" }))),
    )
    .await;
    assert!(approved.contains(&format!("已把 #{n} 的回复转给「ws」团队：始终允许；别删 src")), "{approved}");
    wait_until(&h.app, &run, "T2 approved", said("T2", "picked a2")).await;
    let evs = events(&h.app, &run);
    let more = evs.iter().find(|e| e.kind.as_str() == "user.message" && e.text.contains("别删 src")).unwrap();
    assert_eq!(more.subtask.as_deref(), Some("T2"), "to the session that asked");
    assert!(more.text.contains("用户的原话") && more.text.contains("「始终允许，别删 src"), "{}", more.text);
    let again = say(&h.app, &reply(n, json!({ "choice": "A" }))).await;
    assert!(again.contains("已经有人处理过了"), "decided once: {again}");
    let log = h.app.k.db.activity(20).unwrap();
    assert_eq!(log.iter().filter(|e| e.kind() == janus_steward::store::activity::ActivityKind::Answered).count(), 2);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One message goes to a team once: drafted twice, the steward is told of the first draft.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_goes_to_a_team_once() {
    let h = harness("steward-once", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let twice = format!("{}\n{}", dispatch("修 A"), dispatch("修 A 的另一种写法"));
    let answer = say(&h.app, &twice).await;
    assert!(answer.contains("这条消息已经交给过这个团队了"), "{answer}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team set to ask gets a draft; only the person's own words (or the app's button) send it, and
/// the model has no tool to.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_goes_only_when_the_person_says_so() {
    let h = harness("steward-draft", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let answer = say(&h.app, &dispatch("整理发布说明")).await;
    assert!(answer.contains("草稿 1") && answer.contains("派1"), "{answer}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);
    let page =
        |app: &App| app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["teams"]["drafts"].clone();
    assert_eq!(page(&h.app)[0]["code"], 1);
    // No tool sends it, whatever the model tries.
    let tried = say(&h.app, "call send_draft {\"id\": \"1\"}").await;
    assert!(tried.contains("没有这个工具"), "{tried}");
    assert!(h.app.k.db.drafts().unwrap().len() == 1);
    // A bare 「好」 is not for a draft written before the message before it.
    let ok = say(&h.app, "好").await;
    assert!(!ok.contains("已派出"), "{ok}");
    // The person's words with its number send it, without the model.
    let sent = say(&h.app, "派1").await;
    assert!(sent.starts_with("已派出草稿 1"), "{sent}");
    assert!(h.app.k.db.drafts().unwrap().is_empty());
    let run = dispatched_run(&h.app);
    assert!(h.app.k.db.record(&run).unwrap().unwrap().goal.starts_with("整理发布说明"));
    // A draft goes once; named again, the person hears where it went.
    let gone = say(&h.app, "派1").await;
    assert!(gone.starts_with(&format!("草稿 1 已经派出了：交给「ws」团队（任务 {run}）")), "{gone}");
    assert!(say(&h.app, "派9").await.contains("没有编号 9 的草稿"));

    // Declined, a draft does not go, whoever had read it before. Its number is not the sent one's.
    let drafted = say(&h.app, &dispatch("写周报")).await;
    assert!(drafted.contains("草稿 2"), "{drafted}");
    let d = h.app.k.db.drafts().unwrap().pop().unwrap();
    h.app.steward.decline_steward_draft(&d.id).unwrap();
    assert!(h.app.steward.decline_steward_draft(&d.id).is_err(), "declined once");
    assert!(h.app.steward.send_steward_draft(&d.id, typed(json!({}))).is_err());
    assert_eq!(dispatched_run(&h.app), run, "no run for it");
    assert_eq!(say(&h.app, "派2").await, "草稿 2 已经不派了。");
    assert_eq!(dispatched_run(&h.app), run, "still none");

    // A bare 「好」 to an answer that asked something else answers that, not the draft.
    let drafted = say(&h.app, &dispatch("写月报")).await;
    assert!(drafted.contains("草稿 3"), "numbered past every draft of the day: {drafted}");
    let asked = janus_steward::store::Message {
        id: "a-asked".into(),
        kind: MessageKind::Reply,
        text: "另外，周报要一起写吗？".into(),
        at: janus_base::util::now_ms(),
        via: janus_steward::store::Via::App,
        images: vec![],
        looked: vec![],
        pages: vec![],
    };
    h.app.k.db.add_message(&asked).unwrap();
    let ok = say(&h.app, "好").await;
    assert!(!ok.contains("已派出"), "{ok}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);

    // Turned off, the team's drafts do not go, nor come back when it is turned on again.
    h.app.steward.save_steward_settings(typed(json!({ "teams": { "ws": "off" } }))).unwrap();
    h.app.steward.save_steward_settings(typed(json!({ "teams": { "ws": "ask" } }))).unwrap();
    let page = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["teams"]["drafts"].clone();
    assert!(page.as_array().unwrap().is_empty(), "{page}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft sent from the app is said in the conversation, as 「派N」 would be, and the agent's
/// prompt lists the run with the draft it came from: it does not take the draft for one still
/// waiting. With nothing waiting, its prompt says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_sent_from_the_app_is_said_in_the_conversation() {
    let h = harness("steward-draft-app", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let start = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap()
    };
    say(&h.app, &dispatch("整理发布说明")).await;
    assert!(start()["system"].as_str().unwrap().contains("没有等用户确认的草稿"), "{}", start()["system"]);
    let d = h.app.k.db.drafts().unwrap().pop().unwrap();
    let run = h.app.steward.send_steward_draft(&d.id, typed(json!({}))).unwrap()["run"].as_str().unwrap().to_string();
    let note = h.app.k.db.messages(0).unwrap().pop().unwrap();
    assert_eq!(note.kind, MessageKind::Reply);
    assert!(note.text.starts_with(&format!("草稿 1 已在应用里派出：交给「ws」团队（任务 {run}）")), "{}", note.text);
    // The line carries what was done, to be undone from there.
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let row = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == note.id.as_str()).unwrap();
    assert_eq!(row["kept"].as_array().unwrap().len(), 1, "{row}");

    say(&h.app, "那个任务怎样了").await;
    let s = start();
    assert!(s["history"].to_string().contains("已在应用里派出"), "the agent reads the line: {}", s["history"]);
    assert!(s["system"].as_str().unwrap().contains("（草稿 1 派出的）"), "{}", s["system"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What it sees and what it may do: a team set to Off is seen, its runs too, but nothing is
/// drafted for it nor moved on; a run of an open team is moved on whoever started it, as the
/// person says; a question that is not in the conversation is not answered. (Only an answer to
/// the person moves a run on: `steward::tests`.)
#[tokio::test(flavor = "multi_thread")]
async fn it_sees_every_team_and_moves_on_only_the_open_ones() {
    let h = harness("steward-refused", &[("lead", false)], json!({}));
    steward(&h, "off");
    let start = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap()
    };
    let answer = say(&h.app, &dispatch("做点什么")).await;
    assert!(answer.contains("设成了「不能派」"), "{answer}");
    assert!(h.app.k.db.dispatches(0).unwrap().is_empty());
    // It may still start a chat, and sees the team, said to be one it only looks at.
    let tools = start()["tools"].to_string();
    assert!(tools.contains("\"dispatch\"") && tools.contains("\"overview\""), "{tools}");
    assert!(start()["system"].to_string().contains("：不能派，只能看"), "{}", start()["system"]);

    // A run the person started in it: seen in the overview and on its own, moved on not at all.
    let theirs =
        h.app.runs.create_run(NewRun { goal: "人自己提的".into(), team: "ws".into(), ..Default::default() }).await;
    let theirs = theirs.unwrap();
    lead_ready(&h.app, &theirs).await;
    let seen = say(&h.app, "call overview {}").await;
    assert!(seen.contains(&theirs) && seen.contains("人自己提的") && seen.contains("（不能派：只能看）"), "{seen}");
    let one = say(&h.app, &format!("call run_status {}", json!({ "run": theirs }))).await;
    assert!(one.contains("「ws」团队 · 人自己提的") && one.contains("（只能看，不能替用户处理）"), "{one}");
    assert!(one.contains("目标：人自己提的") && one.contains("看板："), "{one}");
    for call in [
        format!("call tell_run {}", json!({ "run": theirs, "text": "停下" })),
        format!("call stop_run {}", json!({ "run": theirs })),
        format!("call retry_run {}", json!({ "run": theirs })),
    ] {
        let refused = say(&h.app, &call).await;
        assert!(
            refused.contains("设成了「不能派」") && refused.contains("在 Mac 上的 Janus 里处理"),
            "{call}: {refused}"
        );
    }
    assert!(!events(&h.app, &theirs).iter().any(|e| e.text.contains("来自用户的管家")));
    assert!(h.app.k.db.activity(50).unwrap().is_empty(), "nothing was done");

    // Opened, its runs are moved on as the person says, whoever started them.
    h.app.steward.save_steward_settings(typed(json!({ "teams": { "ws": "ask" } }))).unwrap();
    let told = say(&h.app, &format!("加上暗色\ncall tell_run {}", json!({ "run": theirs, "text": "加上暗色" }))).await;
    assert!(told.contains("已转给「ws」团队的负责人"), "{told}");
    let passed = events(&h.app, &theirs).into_iter().find(|e| e.text.contains("来自用户的管家")).unwrap();
    assert!(passed.text.contains("用户的原话") && passed.text.contains("「加上暗色"), "{}", passed.text);
    let not_failed = say(&h.app, &format!("call retry_run {}", json!({ "run": theirs }))).await;
    assert!(not_failed.contains("不用重试"), "{not_failed}");
    let stopped = say(&h.app, &format!("停掉\ncall stop_run {}", json!({ "run": theirs }))).await;
    assert!(stopped.contains("已停止"), "{stopped}");
    wait_until(&h.app, &theirs, "stopped", |e| e.iter().any(|e| e.kind.as_str() == "run.cancelled")).await;
    use janus_steward::store::activity::ActivityKind;
    let kinds: Vec<ActivityKind> = h.app.k.db.activity(50).unwrap().iter().map(|e| e.kind()).collect();
    assert!(kinds.contains(&ActivityKind::Relayed) && kinds.contains(&ActivityKind::Stopped), "{kinds:?}");

    // The person's own chats are seen, never spoken in.
    assert!(say(&h.app, "call answer_run {\"n\": 9, \"answer\": \"A\"}").await.contains("对话里没有 #9"));
    assert!(
        h.app.steward.save_steward_settings(typed(json!({ "teams": { "nope": "ask" } }))).is_err(),
        "a team that is not there"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A follow-up the steward noted for a team goes there in one step: the person reads the goal
/// Janus wrote from it, sends it (maybe edited), and the follow-up shows the run's state. Once
/// only; not a team the steward may not see as its guess, not one that is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_goes_to_its_team_in_one_step() {
    let h = harness("steward-follow-up", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let noted = |text: &str, team: &str| {
        format!("call add_follow_up {}", json!({ "text": text, "team": team, "due": "2099-01-01" }))
    };
    let answer = say(&h.app, &noted("周五前把报价单发给王总", "ws")).await;
    assert!(answer.contains("已记进跟进"), "{answer}");
    let refused = say(&h.app, &noted("别的", "nope")).await;
    assert!(refused.contains("没有这个团队"), "{refused}");

    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let f = view["followUps"]["open"][0].clone();
    assert_eq!(f["team"]["id"], "ws", "{f}");
    assert!(f["sent"].is_null());
    let goal = f["goal"].as_str().unwrap();
    assert!(goal.starts_with("周五前把报价单发给王总\n\n截止：") && goal.contains("管家"), "{goal}");
    assert_eq!(view["followUps"]["sendTo"][0]["id"], "ws");
    let id = f["id"].as_str().unwrap();
    assert!(
        h.app.steward.send_follow_up(id, typed(json!({ "to": "team", "team": "ws", "goal": " " }))).is_err(),
        "an empty goal"
    );
    assert!(
        h.app.steward.send_follow_up(id, typed(json!({ "to": "team", "team": "nope", "goal": goal }))).is_err(),
        "no such team"
    );

    let sent = h
        .app
        .steward
        .send_follow_up(id, typed(json!({ "to": "team", "team": "ws", "goal": "把报价单发给王总" })))
        .unwrap();
    let run = sent["run"].as_str().unwrap();
    let row = h.app.k.db.record(run).unwrap().unwrap();
    assert_eq!(row.goal, "把报价单发给王总");
    assert_eq!(row.origin, janus_model::record::status::RunOrigin::Steward);
    assert_eq!(row.origin.dispatch_key(), Some(format!("follow-up:{id}").as_str()));
    assert!(
        h.app.steward.send_follow_up(id, typed(json!({ "to": "team", "team": "ws", "goal": "再来" }))).is_err(),
        "once"
    );
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let f = &view["followUps"]["open"][0];
    assert_eq!(f["sent"]["run"], run, "{f}");
    assert_eq!(f["sent"]["to"], "「ws」团队", "{f}");
    assert!(!f["sent"]["line"].as_str().unwrap().is_empty());
    assert!(
        view["brief"].is_null() || view["brief"]["send"].as_array().unwrap().is_empty(),
        "sent, not listed to send"
    );
    let log = h.app.k.db.activity(10).unwrap();
    let dispatched = log.iter().find(|e| e.kind() == janus_steward::store::activity::ActivityKind::Dispatched).unwrap();
    let janus_steward::store::activity::ActivityData::Dispatched(d) = &dispatched.data else { unreachable!() };
    assert_eq!(d.from, janus_steward::store::activity::DispatchedFrom::FollowUp(id.to_string()));
    // Out with the team, the follow-up is not taken back: the run is stopped first.
    let noting = log
        .iter()
        .find(|e| matches!(&e.data, janus_steward::store::activity::ActivityData::FollowUp(f) if f.follow_up == id))
        .unwrap();
    let kept = h.app.steward.undo_steward(&noting.id).await.unwrap_err().to_string();
    assert!(kept.contains("先停止"), "{kept}");

    // Its run stopped, it can go again, under a key of its own; the stopped run cannot be undone.
    lead_ready(&h.app, run).await;
    h.app.steward.undo_steward(&dispatched.id).await.unwrap();
    for _ in 0..300 {
        if h.app.k.db.record(run).unwrap().unwrap().status == RecordStatus::Cancelled {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(h.app.k.db.record(run).unwrap().unwrap().status, RecordStatus::Cancelled);
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["sendable"], true, "{view}");
    let again = h
        .app
        .steward
        .send_follow_up(id, typed(json!({ "to": "team", "team": "ws", "goal": "把报价单发给王总" })))
        .unwrap();
    let again = again["run"].as_str().unwrap();
    assert_ne!(again, run);
    let row = h.app.k.db.record(again).unwrap().unwrap();
    assert_eq!(row.origin.dispatch_key(), Some(format!("follow-up:{id}:{run}").as_str()));
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["sendable"], false, "out again");
    let stopped = h.app.k.db.activity(20).unwrap().into_iter().find(|e| e.id == dispatched.id).unwrap();
    assert!(h.app.steward.undo_steward(&stopped.id).await.is_err(), "undone once");

    // A follow-up done or taken back is not sent.
    for (text, state) in [("回复小李", FollowUpState::Done), ("回复小张", FollowUpState::Dismissed)] {
        say(&h.app, &noted(text, "ws")).await;
        let other = h.app.k.db.follow_ups(0).unwrap().into_iter().find(|f| f.text == text).unwrap();
        h.app.steward.mark_follow_up(&other.id, Some(state)).unwrap();
        assert!(
            h.app
                .steward
                .send_follow_up(&other.id, typed(json!({ "to": "team", "team": "ws", "goal": text })))
                .is_err()
        );
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A follow-up names its run before the run is queued, so nothing is left to write once it is
/// there: a send whose note of the follow-up fails queues nothing, and one that fails after its
/// run was queued (the activity row) leaves the follow-up out with that run, never a second.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_is_queued_once_whatever_fails_around_it() {
    let h = harness("steward-follow-up-once", &[("lead", false)], json!({}));
    steward(&h, "ask");
    let add = json!({ "text": "周五前把报价单发给王总", "team": "ws", "due": "2099-01-01" });
    say(&h.app, &format!("call add_follow_up {add}")).await;
    let id = h.app.k.db.follow_ups(0).unwrap()[0].id.clone();
    let runs = |app: &App| app.k.db.records(RecordKind::Goal).unwrap().len();
    let send =
        || h.app.steward.send_follow_up(&id, typed(json!({ "to": "team", "team": "ws", "goal": "把报价单发给王总" })));

    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_note BEFORE UPDATE OF run_id ON steward_follow_ups
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(send().is_err());
    assert_eq!(runs(&h.app), 0, "nothing queued before the follow-up names its run");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_note").unwrap();

    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_log BEFORE INSERT ON steward_activity BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(send().is_err(), "what follows the run failed");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_log").unwrap();
    let run = h.app.k.db.follow_up(&id).unwrap().unwrap().sent.expect("out with its run").run;
    assert!(h.app.k.db.record(&run).unwrap().is_some());
    let again = send().unwrap_err().to_string();
    assert!(again.contains("已经交出去了"), "{again}");
    assert_eq!(runs(&h.app), 1, "one run");
    let _ = std::fs::remove_dir_all(&h.dir);
}
