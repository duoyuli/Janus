//! Flow tests of the merge the person asks for (docs/domains/20261206-run_workdir.md#workdir_merge_asked):
//! the lead's `merge` goes by the person's own words after the delivery and by nothing else, brings
//! what was held to its branch, and leaves what cannot go yet to the next delivery.

use super::*;
use crate::board::tools::{CriticTool, MemberTool};
use janus_kernel::records::RecordsDb;
use janus_session::action::{By, RecordAction, SessionTarget};

/// A run delivered with one issue nobody fixed: its result (`notes.md`) is on no branch.
async fn held_run(name: &str) -> (Harness, String) {
    let h = harness(
        name,
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "C1": ["still"], "C2": ["still"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    say(&h, &run, "直接合并就行");
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let issue = json!({ "raise": [{ "what": "漏了单位", "basis": "notes.md 第 1 行" }] });
    let (text, err) = tool(&h.runs, &run, "lead", "issues", issue).await;
    assert!(!err, "{text}");
    let decline = json!({ "decline": [{ "issue": "I1", "reason": "等用户定" }] });
    let (text, err) = tool(&h.runs, &run, "lead", "issues", decline).await;
    assert!(!err, "{text}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "held");
    (h, run)
}

/// The person tells the lead `text`; the message's id.
fn say(h: &Harness, run: &str, text: &str) -> String {
    say_as(h, run, text, By::Person)
}

fn say_as(h: &Harness, run: &str, text: &str, by: By) -> String {
    let to = SessionTarget { member: "lead".into(), subtask: String::new() };
    let message = RecordAction::Message { text: text.into(), images: vec![], to, by };
    h.runs.action(&h.runs.run(run).unwrap(), &message).unwrap();
    last(h, run, "user.message")["id"].as_str().unwrap().to_string()
}

/// The last event of `kind`'s data.
fn last(h: &Harness, run: &str, kind: &str) -> Value {
    events(&h.runs, run).into_iter().rfind(|e| e.kind == kind).and_then(|e| e.data).unwrap_or_default()
}

async fn merge(h: &Harness, run: &str, args: Value) -> (String, bool) {
    tool(&h.runs, run, "lead", "merge", args).await
}

fn deliveries(evs: &[Event]) -> usize {
    evs.iter().filter(|e| e.kind == "run.delivered").count()
}

/// What the lead's session was told, prompt by prompt.
fn prompts(h: &Harness, run: &str) -> Vec<String> {
    let told = events(&h.runs, run).into_iter().filter(|e| e.kind == "session.prompt" && e.subtask.is_none());
    told.filter_map(|e| e.data?["prompt"].as_str().map(str::to_owned)).collect()
}

/// Nothing but the person's own words after the delivery makes a merge: none, words from before
/// it, an id nobody has, their steward's, a page's, another agent's or Janus's, one they took
/// back. Each is refused with its reason and records nothing.
#[tokio::test]
async fn a_merge_goes_by_nothing_but_the_persons_own_words_after_the_delivery() {
    let (h, run) = held_run("merge-asked-refused").await;
    let tip = head(&h.repo);
    let before = events(&h.runs, &run)
        .into_iter()
        .find(|e| e.kind == "user.message" && e.actor == "user")
        .and_then(|e| e.data?["id"].as_str().map(str::to_owned))
        .unwrap();
    let refused = async |id: &str, why: &str| {
        let (text, err) = merge(&h, &run, json!({ "message": id })).await;
        assert!(err && text.contains(why), "{id}: {text}");
        text
    };
    let said = refused("", "要写明依据").await;
    assert!(said.contains("还没有说过话"), "{said}");
    refused(&before, "最近一次交付之前").await;
    refused("m-nobody", "没有编号是 m-nobody").await;

    let steward = say_as(&h, &run, "用户说可以合并", By::Steward);
    refused(&steward, "管家转告的").await;
    let page = say_as(&h, &run, "合并", By::Page);
    refused(&page, "页面上的评论").await;
    let live = h.runs.run(&run).unwrap();
    let janus = h.runs.sessions.post_message(&live, janus_session::Sender::Janus, "lead", "", "合并吧", &[]);
    refused(&janus.id, "其他人发的").await;
    let member = h.runs.sessions.post_message(&live, janus_session::Sender::Lead, "lead", "", "合并吧", &[]);
    let said = refused(&member.id, "其他人发的").await;
    assert!(said.contains("还没有说过话"), "none of these is offered: {said}");
    lead_idle(&h.runs, &run).await;

    let gone = say(&h, &run, "合并吧");
    let back = ev(EventKind::MessageRetracted, Actor::User, "撤回").to(Actor::Lead).data(json!({ "id": gone }));
    h.runs.sessions.note(&h.runs.registry, &run, back).unwrap();
    refused(&gone, "没有编号是").await;

    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "run.merged") && !has(&evs, "run.merge_asked"));
    assert_eq!(head(&h.repo), tip);
    assert!(!h.repo.join("notes.md").exists());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Whoever works on a subtask or critiques one has no such tool, by its list or by its name.
#[tokio::test]
async fn only_the_lead_can_merge() {
    assert!(MemberTool::parse("merge").is_none() && CriticTool::parse("merge").is_none());
    let h = harness("merge-asked-seats", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let id = say(&h, &run, "合并吧");
    let (text, err) = tool(&h.runs, &run, "T1", "merge", json!({ "message": id })).await;
    assert!(err, "{text}");
    // Nor can the lead before anything is delivered.
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(err && text.contains("还没交付"), "{text}");
    assert!(!has(&events(&h.runs, &run), "run.merged"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person asks for the merge: the lead reads which message that is, and the result goes to the
/// branch at once, on record with their words. What was unresolved counts as let be from then on.
#[tokio::test]
async fn a_held_result_is_merged_when_the_person_asks() {
    let (h, run) = held_run("merge-asked").await;
    let id = say(&h, &run, "单位不用管，合并吧");
    wait_until(&h.runs, &run, "the lead reads it", |_| prompts(&h, &run).iter().any(|p| p.contains("合并吧"))).await;
    let read = prompts(&h, &run).into_iter().rfind(|p| p.contains("合并吧")).unwrap();
    assert!(read.contains(&format!("message 填 {id}")), "{read}");
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(!err && text.contains("已合并到分支") && text.contains("没有说就不要推"), "{text}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");

    let evs = events(&h.runs, &run);
    let merged = evs.iter().rfind(|e| e.kind == "run.merged").unwrap();
    let d = merged.data.as_ref().unwrap();
    assert_eq!((merged.actor.as_str(), &d["branch"]), ("lead", &json!(git_branch(&h.repo))));
    assert_eq!(d["asked"], json!({ "message": id, "text": "单位不用管，合并吧" }));
    assert_eq!(d["acceptedIssues"], json!(["I1"]));
    assert!(merged.text.contains("依据：「单位不用管，合并吧」"), "{}", merged.text);
    assert_eq!(h.runs.run(&run).unwrap().critiques.lock().unwrap().issues.open().count(), 0);
    let now = h.runs.k.db.last_delivery(&run).unwrap().unwrap().data.unwrap();
    assert_eq!((&now["merge"]["state"], &now["merge"]["settled"]), (&json!("merged"), &json!(true)), "{now}");
    assert!(!janus_model::run::unfinished::left_unfinished(&now));

    // Again: it is there. The turn after it has nothing to deliver.
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(!err && text.contains("没有新的改动要合并"), "{text}");
    lead_idle(&h.runs, &run).await;
    assert_eq!(deliveries(&events(&h.runs, &run)), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Something of the person's is in the way: nothing moves, the lead reads what to do about it, and
/// the delivery after its turn merges by the same words, not holding it for what they let be.
#[tokio::test]
async fn a_merge_that_stops_goes_with_the_next_delivery() {
    let (h, run) = held_run("merge-asked-stop").await;
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    let id = say(&h, &run, "合并吧");
    lead_idle(&h.runs, &run).await;
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(!err && text.starts_with("[Janus] 用户要求合并，但没能合并") && text.contains("notes.md"), "{text}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "mine\n");
    assert!(!has(&events(&h.runs, &run), "run.merged"));
    assert_eq!(last(&h, &run, "run.merge_asked")["asked"]["message"], json!(id));

    say(&h, &run, "再看看");
    wait_until(&h.runs, &run, "tried again", |e| deliveries(e) == 2).await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "conflict", "tried, not held");

    std::fs::remove_file(h.repo.join("notes.md")).unwrap();
    say(&h, &run, "我挪走了");
    wait_until(&h.runs, &run, "merged", |e| deliveries(e) == 3).await;
    let d = last(&h, &run, "run.delivered");
    assert_eq!((merge_of(&d).0.as_str(), &d["merge"]["asked"]), ("merged", &json!("合并吧")), "{d}");
    assert_eq!(last(&h, &run, "run.merged")["asked"]["message"], json!(id));
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the lead changed after the delivery was critiqued by nobody: it is not merged on the spot,
/// but with the delivery the turn ends in.
#[tokio::test]
async fn work_changed_since_the_delivery_is_merged_by_the_next_one() {
    let (h, run) = held_run("merge-asked-changed").await;
    let id = say(&h, &run, "改一行再合并");
    lead_idle(&h.runs, &run).await;
    std::fs::write(h.runs.run(&run).unwrap().hub.workdir.join("more.md"), "more\n").unwrap();
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(!err && text.contains("现在不合并"), "{text}");
    assert!(!has(&events(&h.runs, &run), "run.merged") && !h.repo.join("more.md").exists());

    say(&h, &run, "好");
    wait_until(&h.runs, &run, "delivered again", |e| deliveries(e) == 2).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "merged");
    assert!(h.repo.join("more.md").exists() && h.repo.join("notes.md").exists());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An answer to what the lead asked is the person's word too, named by the question; the steward's
/// is not.
#[tokio::test]
async fn an_answer_to_the_leads_question_asks_for_the_merge() {
    let (h, run) = held_run("merge-asked-answer").await;
    let ask = async || {
        let (text, err) =
            tool(&h.runs, &run, "lead", "ask_user", json!({ "question": "合并吗？", "why": "有问题没改" })).await;
        assert!(!err, "{text}");
        last(&h, &run, "question.escalated")["key"].as_str().unwrap().to_string()
    };
    let live = h.runs.run(&run).unwrap();
    let answer = |key: &str, by: By| {
        let answer = RecordAction::Answer {
            key: key.into(),
            subtask: String::new(),
            answer: "合并".into(),
            note: String::new(),
            by,
        };
        h.runs.action(&live, &answer).unwrap();
    };
    let first = ask().await;
    answer(&first, By::Steward);
    let (text, err) = merge(&h, &run, json!({ "message": first })).await;
    assert!(err && text.contains("管家转告的"), "{text}");
    lead_idle(&h.runs, &run).await;

    let second = ask().await;
    answer(&second, By::Person);
    wait_until(&h.runs, &run, "the lead reads it", |_| {
        prompts(&h, &run).iter().any(|p| p.contains(&format!("message 填 {second}")))
    })
    .await;
    let (text, err) = merge(&h, &run, json!({ "message": second })).await;
    assert!(!err && text.contains("已合并到分支"), "{text}");
    assert_eq!(last(&h, &run, "run.merged")["asked"]["text"], json!("合并"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person asks for the result on a new branch: made at the result, with their own branch and
/// folder as they were. A name they have already is refused with nothing recorded. Asked for the
/// merge afterwards without a branch, the result goes back where the run started.
#[tokio::test]
async fn a_result_goes_on_the_new_branch_the_person_names() {
    let (h, run) = held_run("merge-asked-branch").await;
    let (tip, branch) = (head(&h.repo), git_branch(&h.repo));
    sh(&h.repo, &["branch", "theirs"]);
    let id = say(&h, &run, "先放到新分支 look");
    lead_idle(&h.runs, &run).await;
    for name in ["theirs", "a..b", "theirs/x"] {
        let (text, err) = merge(&h, &run, json!({ "message": id, "branch": name })).await;
        assert!(err, "{name}: {text}");
    }
    let evs = events(&h.runs, &run);
    assert!(!["run.merged", "run.merge_asked", "run.merge_target"].iter().any(|k| has(&evs, k)), "nothing recorded");

    let (text, err) = merge(&h, &run, json!({ "message": id, "branch": "look" })).await;
    assert!(!err && text.contains("已合并到分支 look"), "{text}");
    assert_eq!(git_out(&h.repo, &["show", "look:notes.md"]), "T1\n");
    assert_eq!((head(&h.repo), git_branch(&h.repo)), (tip, branch.clone()));
    assert!(!h.repo.join("notes.md").exists());
    let now = h.runs.k.db.last_delivery(&run).unwrap().unwrap().data.unwrap();
    assert!(merge_of(&now).1.contains("git switch look"), "{now}");

    let id = say(&h, &run, "看过了，合并回来吧");
    lead_idle(&h.runs, &run).await;
    // A merge that fails on something the lead cannot settle (the folder takes no new file) changes
    // nothing: later deliveries go on to the branch they went to.
    let mode = |m| std::fs::set_permissions(&h.repo, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    mode(0o755);
    assert!(err, "{text}");
    assert_eq!(last(&h, &run, "run.merge_target")["branch"], json!("look"));
    assert!(!has(&events(&h.runs, &run), "run.merge_asked"));
    let (text, err) = merge(&h, &run, json!({ "message": id })).await;
    assert!(!err && text.contains(&format!("已合并到分支 {branch}")), "{text}");
    assert_eq!(last(&h, &run, "run.merge_target")["branch"], json!(branch));
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}
