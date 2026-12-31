//! Flow tests of critiques: what the team changed is
//! looked at by someone else before it is delivered, twice at most; what they find goes back to
//! whoever did it or to the lead; and what nobody confirmed gone keeps the result off the user's branch.

use super::*;
use janus_session::action::{By, RecordAction, SessionTarget};

/// A run whose T1 writes `a.txt`, ended by its lead, with `script` for the critiques (`C1` and so
/// on), what T1 does when sent back, and the lead (`lead-told`).
async fn changed(name: &str, members: &[(&str, bool)], script: Value) -> (Harness, String) {
    let mut steps = json!({ "T1": ["write:a.txt"] });
    steps.as_object_mut().unwrap().extend(script.as_object().unwrap().clone());
    let h = harness(name, members, steps);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    (h, run)
}

const THREE: &[(&str, bool)] = &[("lead", false), ("m1", true), ("m2", true)];

/// What attempt `n` of `id` started with (`attempt.started` data).
fn started(evs: &[Event], id: &str, n: i64) -> Value {
    evs.iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id) && e.attempt == Some(n))
        .and_then(|e| e.data.clone())
        .unwrap_or_else(|| panic!("{id} attempt {n} did not start"))
}

fn prompt(evs: &[Event], id: &str, n: i64) -> String {
    started(evs, id, n)["prompt"].as_str().unwrap().to_string()
}

fn delivered(evs: &[Event]) -> Value {
    data_of(evs, "run.delivered").pop().expect("a delivery")
}

/// The ids of the issues a delivery lists.
fn open(d: &Value) -> Vec<&str> {
    d["issues"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect()
}

/// What Janus told the lead before the delivery, in order.
fn lead_told(h: &Harness) -> Vec<String> {
    h.calls().lines().filter_map(|l| serde_json::from_str(l.strip_prefix("lead told ")?).ok()).collect()
}

async fn wait_deliveries(h: &Harness, run: &str, n: usize) {
    wait_until(&h.runs, run, "the delivery", |e| count(e, "run.delivered") == n).await;
    wait_status(&h.runs, run, "delivered").await;
}

/// Ends the run without waiting for its agents.
fn over(h: &Harness, run: &str) {
    if let Some(run) = h.runs.run(run) {
        run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round that changed the result is critiqued before it is delivered, by someone who did none of
/// it, and the delivery says so. The next one, which only talks, is not: nothing changed since.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_changed_result_is_critiqued() {
    let (h, run) = changed("critique-changed", THREE, json!({})).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let at = |kind: &str| evs.iter().position(|e| e.kind == kind).unwrap();
    assert!(at("critique.opened") < at("run.delivered"));
    assert_eq!(count(&evs, "critique.opened"), 1, "nothing found, so one round");
    assert_eq!(data_of(&evs, "critique.opened")[0]["subtasks"][0]["member"], "m2", "not m1, who did it");
    let d = delivered(&evs);
    assert_eq!((d["critique"]["rounds"].as_i64(), d["issues"].clone()), (Some(1), json!([])), "{d}");
    assert!(d["critique"]["missing"].is_null(), "{d}");
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    assert!(lead_told(&h).is_empty(), "nothing for the lead to do");

    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "谢谢，解释一下 a.txt" }));
    wait_until(&h.runs, &run, "the answer", |e| {
        e.iter().any(|e| {
            e.kind == "session.prompt" && e.data.as_ref().is_some_and(|d| d["prompt"] == "谢谢，解释一下 a.txt")
        })
    })
    .await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(count(&events(&h.runs, &run), "critique.opened"), 1, "nothing changed, nobody looks again");
    over(&h, &run);
}

/// A round that changed no file and published nothing goes to the user as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_round_that_changed_nothing_is_delivered_at_once() {
    let h = harness("critique-unchanged", THREE, json!({}));
    let run = delivered_run(&h).await;
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "critique.opened"));
    let d = delivered(&evs);
    assert!(d["critique"].is_null(), "nothing to say of a critique: {d}");
    over(&h, &run);
}

/// A page the lead published is a result too, though no file of the working directory changed.
#[tokio::test(flavor = "multi_thread")]
async fn a_published_page_is_critiqued() {
    let h = harness("critique-artifact", THREE, json!({}));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    release(&h, "lead-go", "## 结论\n报告在页面里。[artifact]");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(count(&evs, "critique.opened"), 1);
    let p = prompt(&evs, "C1", 1);
    let page = p.lines().find_map(|l| l.strip_prefix("- Artifact「季度报告」v1：")).expect("the page is named");
    assert!(Path::new(page).is_file(), "{page}");
    assert_eq!(delivered(&evs)["critique"]["rounds"], 1);
    over(&h, &run);
}

/// Whoever critiques has the goal, all the user said and answered, the criteria, the work as it is and
/// what Janus recorded while it was done, marked as a record. What whoever did the work, or the
/// lead, says of it is not in there: not a result, nor the report.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_sees_the_work_and_the_record_never_what_its_makers_say() {
    let h = harness("critique-sees", THREE, json!({ "T1": ["interface"], "T2": ["rich"], "C1": ["find:T1"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({ "accept": ["parse 接口完整"] }))])).await;
    let asks = json!({ "question": "用哪种颜色？", "options": ["红", "蓝"] });
    let (text, err) = tool(&h.runs, &run, "lead", "ask", asks).await;
    assert!(!err, "{text}");
    let key = data_of(&events(&h.runs, &run), "question.escalated")[0]["key"].clone();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "蓝", "note": "深一点" }));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "标题写成「周报」" }));
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 and T2", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    release(&h, "lead-go", "## 结论\n负责人说全都做好了。");
    wait_delivered(&h.runs, &run).await;

    let evs = events(&h.runs, &run);
    let p = prompt(&evs, "C1", 1);
    for want in [
        "目标：\n测试",
        "对提问「用哪种颜色？」的回答：蓝",
        "补充：深一点",
        "- 标题写成「周报」",
        "- parse 接口完整",
        "改过的文件：api.rs",
        "改动的 diff：",
        "是运行记录，不是结论",
        "npm test",
        "1 failing",
        "退出码 2",
    ] {
        assert!(p.contains(want), "{want}: {p}");
    }
    let workdir = cwd_of(&h, &run);
    assert!(p.contains(&format!("- 工作目录：{}", workdir.display())), "{p}");
    let layer = layer(&h.runs, &run, Some("C1"));
    for never in ["完成核心接口", "接口签名", "负责人说全都做好了"] {
        assert!(!p.contains(never) && !layer.contains(never), "{never}: {p}");
    }
    assert!(layer.contains("只检查，不改"), "{layer}");
    // What the executor says is missing is not wrong: the round judges whether it is to be closed, once.
    let (_, gaps) = p.split_once("做的人自己写明的缺口").expect("the gaps apart");
    assert!(gaps.contains("- I1：\n  > 空字符串边界还没测") && !p.contains("还没解决的问题"), "{p}");
    // The next round is told what the last one found.
    let p = prompt(&evs, "C2", 1);
    let (wrong, left) = p.split_once("之前看过、照原样留着的缺口").expect("not to be judged again");
    assert!(wrong.contains("还没解决的问题") && wrong.contains("- I2：\n  > C1 发现的第 1 个问题"), "{p}");
    assert!(left.contains("- I1：") && !p.contains("只把要补的写进 gaps"), "{p}");
    // The first looks for everything; the second checks that it is fixed and what fixing it changed.
    let first = prompt(&evs, "C1", 1);
    assert!(
        first.starts_with("第 1 轮挑错（C1）：找出这个任务的成果哪里不对") && first.contains("全面检查"),
        "{first}"
    );
    assert!(p.starts_with("第 2 轮挑错（C2）：核对这个任务的成果上一轮的问题改好没有"), "{p}");
    assert!(p.contains("除非它会让成果不能用") && !p.contains("全面检查"), "{p}");
    over(&h, &run);
}

/// Each round is a new session, and one that changes files though it was only to check has that on
/// record as an issue, with the files, found by Janus.
#[tokio::test(flavor = "multi_thread")]
async fn each_round_is_a_new_session_that_changes_nothing() {
    let (h, run) = changed(
        "critique-sessions",
        THREE,
        json!({ "C1": ["find"], "C2": ["write:sneaky.txt"], "lead-told": ["write:b.txt", "ok"] }),
    )
    .await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let sessions: Vec<Value> = ["T1", "C1", "C2"].map(|id| started(&evs, id, 1)["session"].clone()).to_vec();
    for (i, s) in sessions.iter().enumerate() {
        assert!(!sessions[..i].contains(s), "{sessions:?}");
    }
    let raised = data_of(&evs, "issue.raised");
    assert_eq!(raised.len(), 2, "{raised:?}");
    assert!(raised[1]["basis"].as_str().unwrap().contains("sneaky.txt"), "{}", raised[1]);
    let by: Vec<&str> = evs.iter().filter(|e| e.kind == "issue.raised").map(|e| e.actor.as_str()).collect();
    assert_eq!(by, ["m2", "janus"], "who found each is on record");
    over(&h, &run);
}

/// The lead answers the person while the whole result is critiqued, and changes a file: that is not
/// put on whoever critiques it. The result is not what was critiqued, so another round looks at it.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_lead_changes_during_a_critique_is_not_the_critics() {
    let (h, run) = changed("critique-beside", THREE, json!({ "C1": ["hold:c1-go"] })).await;
    wait_logged(&h, "C1 hold:c1-go").await;
    let live = h.runs.run(&run).unwrap();
    let to = SessionTarget { member: "lead".into(), subtask: String::new() };
    let message = RecordAction::Message {
        text: "顺手补上说明".into(),
        images: vec![],
        to,
        by: By::Person,
        passed: None,
        comments: None,
    };
    h.runs.action(&live, &message).unwrap();
    let told = |e: &[Event]| {
        let to_lead = e.iter().filter(|e| e.kind == "session.prompt" && e.subtask.is_none());
        to_lead.filter_map(|e| e.data.as_ref()?["prompt"].as_str()).any(|p| p.contains("顺手补上说明"))
    };
    wait_until(&h.runs, &run, "the lead reads it", told).await;
    std::fs::write(live.hub.workdir.join("README.md"), "more\n").unwrap();
    release(&h, "c1-go", "");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "issue.raised"), count(&evs, "critique.opened")), (0, 2));
    assert_eq!(merge_of(&delivered(&evs)).0, "merged");
    over(&h, &run);
}

/// Someone who did none of the work on another kind of Agent critiques it, before someone on the
/// same kind; the delivery says when it was the same.
#[tokio::test(flavor = "multi_thread")]
async fn another_kind_of_agent_critiques_when_the_team_has_one() {
    let h = harness(
        "critique-kinds",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["write:a.txt"] }),
    );
    account(&h, "cx", "codex");
    on_agent(&h, "m3", "cx");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let opened = &data_of(&evs, "critique.opened")[0];
    assert_eq!((&opened["subtasks"][0]["member"], &opened["sameKind"]), (&json!("m3"), &json!(false)), "{opened}");
    assert_eq!(delivered(&evs)["critique"]["sameKind"], false);
    over(&h, &run);

    let (h, run) = changed("critique-same-kind", THREE, json!({})).await;
    wait_delivered(&h.runs, &run).await;
    assert_eq!(delivered(&events(&h.runs, &run))["critique"]["sameKind"], true, "all on the same kind");
    over(&h, &run);
}

/// With nobody else, the lead's Agent critiques what the lead did not do, in a new session of its
/// own: without the lead's instructions, and with nothing but the tool to hand in with. Its credential
/// opens no tool of the lead's (rule 1).
#[tokio::test(flavor = "multi_thread")]
async fn the_leads_agent_critiques_without_the_leads_part() {
    let h = harness(
        "critique-by-lead",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:a.txt"], "C1": ["hold:c1-go"] }),
    );
    let mut lead = h.runs.k.db.get_config(ConfigKind::Employee, "lead").unwrap().unwrap();
    lead["prompt"] = json!("你是一位只看大局的负责人。");
    h.runs.k.db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_logged(&h, "C1 hold:c1-go").await;
    // Everything put in the session of `id`, its system layer included.
    let given = |id: Option<&str>| -> String {
        let evs = events(&h.runs, &run);
        let of = evs.iter().filter(|e| e.kind == "session.prompt" && e.subtask.as_deref() == id);
        of.filter_map(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned)).collect::<Vec<_>>().join("\n")
    };
    assert!(given(None).contains("只看大局"), "the lead itself has its instructions");
    let own = given(Some("C1"));
    assert!(own.contains("只检查，不改") && !own.contains("只看大局") && !own.contains("负责人，"), "{own}");

    let seat = SessionKey::subtask("C1");
    let tools = mcp_as(&h.runs, &run, &seat, "tools/list", json!({})).await;
    let names: Vec<&str> = tools["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["report_issues"]);
    let (token, held) = client_mcp_cred(&h, "C1").await;
    assert_eq!(held, seat);
    for (name, args) in [
        ("orchestrate", json!({ "subtasks": [] })),
        ("issues", json!({ "decline": [{ "issue": "I1", "reason": "不用改" }] })),
        ("submit", json!({ "summary": "好" })),
    ] {
        let (text, err) = call_with_cred(&h.runs, &run, &token, &seat, name, args.clone()).await.unwrap();
        assert!(err && text.contains("没有这个工具"), "{name}: {text}");
        assert!(call_with_cred(&h.runs, &run, &token, &SessionKey::Lead, name, args).await.is_err(), "not the lead's");
    }
    release(&h, "c1-go", "");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let opened = &data_of(&evs, "critique.opened")[0];
    assert_eq!((&opened["subtasks"][0]["member"], &opened["sameKind"]), (&json!("lead"), &json!(true)), "{opened}");
    assert_ne!(started(&evs, "C1", 1)["session"], data_of(&evs, "session.prompt")[0]["session"], "a new session");
    over(&h, &run);
}

/// An issue without a basis is refused, and nothing of that hand-in is on record; with one it is
/// taken. Every earlier issue has to be answered for.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_needs_a_basis() {
    let (h, run) =
        changed("critique-basis", THREE, json!({ "C1": ["no-basis find"], "C2": ["hold:c2-go"], "lead-told": ["ok"] }))
            .await;
    wait_until(&h.runs, &run, "C2 at work", |e| subtask_event(e, "attempt.started", "C2")).await;
    let calls = h.calls();
    assert!(calls.contains("critique C1 refused") && calls.contains("critique C1 taken"), "{calls}");
    let raised = data_of(&events(&h.runs, &run), "issue.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    let i = &raised[0];
    assert!(["what", "basis"].iter().all(|k| i[*k].as_str().is_some_and(|s| !s.is_empty())), "{i}");
    let (text, err) = tool(&h.runs, &run, "C2", "report_issues", json!({ "found": [], "earlier": [] })).await;
    assert!(err && text.contains("I1"), "I1 has to be answered for: {text}");
    let odd = json!({ "found": [{ "what": "不对", "basis": "看得到", "subtask": "C1" }], "earlier": [{ "issue": "I1", "still": false }] });
    let (text, err) = tool(&h.runs, &run, "C2", "report_issues", odd).await;
    assert!(err && text.contains("C1"), "a critique is nobody's work: {text}");
    over(&h, &run);
}

/// Ending a turn without handing in is not finding nothing: it is reminded, and one that never hands in
/// fails. Someone is asked once more, and then the delivery says nobody critiqued it.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_that_hands_nothing_in_is_not_one_that_found_nothing() {
    let (h, run) = changed("critique-mute", THREE, json!({ "C1": ["mute"], "C2": ["mute"], "C3": ["ok"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    for id in ["C1", "C2"] {
        assert!(subtask_event(&evs, "subtask.failed", id) && !subtask_event(&evs, "subtask.succeeded", id), "{id}");
    }
    assert_eq!(count(&evs, "critique.opened"), 2, "twice, then no more");
    let by: Vec<Value> = data_of(&evs, "critique.opened").iter().map(|d| d["subtasks"][0]["member"].clone()).collect();
    assert_ne!(by[0], by[1], "someone else the second time");
    let d = delivered(&evs);
    assert_eq!(d["critique"]["missing"], "failed", "{d}");
    assert_eq!((&d["merge"]["state"], &d["issues"]), (&json!("merged"), &json!([])), "said, and not held for it: {d}");
    over(&h, &run);
}

/// The lead can add to the list and say why an issue stays, with its own credential, and neither
/// delete one, change one nor call it solved; a collaborator can do nothing to it.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_cannot_take_an_issue_off_the_list() {
    let (h, run) = changed("critique-list", THREE, json!({ "C1": ["find"], "lead-told": ["hold:told-go"] })).await;
    wait_until(&h.runs, &run, "the lead told", |e| has(e, "issue.sent_back")).await;
    wait_logged(&h, "lead-told hold:told-go").await;
    let (token, seat) = client_mcp_cred(&h, "lead").await;
    assert_eq!(seat, SessionKey::Lead);
    let call = |name: &'static str, args: Value| {
        let (h, run, token, seat) = (&h, &run, &token, &seat);
        async move { call_with_cred(&h.runs, run, token, seat, name, args).await.unwrap() }
    };
    let (text, err) =
        call("report_issues", json!({ "found": [], "earlier": [{ "issue": "I1", "still": false }] })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");
    for change in [json!({ "resolve": ["I1"] }), json!({ "delete": ["I1"] }), json!({ "id": "I1", "what": "没事" })] {
        call("issues", change).await;
    }
    let (text, err) = call("issues", json!({ "decline": [{ "issue": "I1" }] })).await;
    assert!(err && text.contains("reason"), "{text}");
    let (list, err) = call("issues", json!({})).await;
    assert!(!err && list.contains("I1") && list.contains("C1 发现的第 1 个问题"), "{list}");
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "issue.resolved") && !has(&evs, "issue.declined"));

    let (text, err) = call(
        "issues",
        json!({ "raise": [{ "what": "漏了说明", "basis": "README 没提到" }], "decline": [{ "issue": "I1", "reason": "用户要的就是这样" }] }),
    )
    .await;
    assert!(!err && text.contains("I2"), "{text}");
    let evs = events(&h.runs, &run);
    assert_eq!(data_of(&evs, "issue.declined")[0], json!({ "id": "I1", "reason": "用户要的就是这样" }));
    assert_eq!(evs.iter().rfind(|e| e.kind == "issue.raised").unwrap().actor, "lead");
    let (token, seat) = client_mcp_cred(&h, "T1").await;
    let (text, err) = call_with_cred(&h.runs, &run, &token, &seat, "issues", json!({})).await.unwrap();
    assert!(err && text.contains("没有这个工具"), "{text}");
    over(&h, &run);
}

/// An issue in a subtask's work goes straight back into the session that did it, and the lead is told
/// it did; one that is nobody's in particular is the lead's. Once they are gone the result is
/// delivered and merged.
#[tokio::test(flavor = "multi_thread")]
async fn issues_go_back_to_whoever_did_the_work() {
    let (h, run) =
        changed("critique-back", THREE, json!({ "C1": ["find:T1 find"], "lead-told": ["write:b.txt", "ok"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let sent = &data_of(&evs, "issue.sent_back")[0];
    assert_eq!((&sent["lead"], &sent["subtasks"]), (&json!(["I2"]), &json!([{ "subtask": "T1", "issues": ["I1"] }])));
    let again = started(&evs, "T1", 2);
    assert_eq!(again["session"], started(&evs, "T1", 1)["session"], "its own session");
    assert_eq!(again["reopen"], json!({ "reason": "issues", "issues": ["I1"] }));
    let p = again["prompt"].as_str().unwrap();
    assert!(p.contains("C1 发现的第 1 个问题") && p.contains("照 C1 的步骤能看到") && !p.contains("第 2 个"), "{p}");
    let told = lead_told(&h);
    assert_eq!(told.len(), 2, "its issue, then to write its report again: {told:?}");
    assert!(told[0].contains("C1 发现的第 2 个问题") && !told[0].contains("第 1 个问题"), "{}", told[0]);
    assert!(told[0].contains("已经由 Janus 发回执行者去改：T1（改 I1）"), "{}", told[0]);
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    assert_eq!(std::fs::read_to_string(h.repo.join("a.txt")).unwrap(), "T1\nT1\n");
    over(&h, &run);
}

/// Whoever did it left the team: the issue is the lead's to deal with.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_of_someone_who_left_is_the_leads() {
    let (h, run) =
        changed("critique-left", THREE, json!({ "C1": ["hold:c1-go find:T1"], "lead-told": ["hold:told-go"] })).await;
    wait_until(&h.runs, &run, "C1 at work", |e| subtask_event(e, "attempt.started", "C1")).await;
    let seats = json!([{ "employee": "lead" }, { "employee": "m2" }]);
    let team = json!({ "type": "crew", "team": { "lead": { "employee": "lead" }, "seats": seats } });
    h.runs.act_on_run(&run, &action_of(team)).await.unwrap();
    release(&h, "c1-go", "");
    wait_until(&h.runs, &run, "sent back", |e| has(e, "issue.sent_back")).await;
    let sent = &data_of(&events(&h.runs, &run), "issue.sent_back")[0];
    assert_eq!((&sent["lead"], &sent["subtasks"]), (&json!(["I1"]), &json!([])), "{sent}");
    over(&h, &run);
}

/// What the second round finds is fixed as well, by whoever did it, and then delivered with no third.
/// Nobody confirmed it, so it is listed, saying that it was changed, and stays off the user's branch until
/// they ask for it.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_last_round_finds_is_fixed_and_delivered_unconfirmed() {
    let (h, run) = changed(
        "critique-two",
        THREE,
        json!({ "T1": ["write:a.txt", "edit:a.txt"], "C1": ["find:T1 find:T1"], "C2": ["still:I1 find"] }),
    )
    .await;
    let tip = head(&h.repo);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "issue.sent_back")), (2, 2));
    assert_eq!(data_of(&evs, "issue.resolved"), [json!({ "id": "I2", "critique": "C2" })]);
    let last = &data_of(&evs, "issue.sent_back")[1];
    assert_eq!((&last["last"], &last["lead"]), (&json!(true), &json!(["I3"])), "{last}");
    assert_eq!(started(&evs, "T1", 3)["reopen"], json!({ "reason": "issues", "issues": ["I1"] }));
    let told = lead_told(&h);
    assert!(told[0].contains("改完不再挑错") && told[0].contains("这一轮结束后就交付，不再挑错"), "{}", told[0]);
    let again = &told[1];
    assert!(again.contains("- I1：") && again.contains("已经改过，还没有人再确认"), "{again}");
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec!["I1", "I3"], Some(2)), "{d}");
    let reworked: Vec<bool> = d["issues"].as_array().unwrap().iter().map(|i| i["reworked"] == true).collect();
    assert_eq!(reworked, [true, false], "T1 changed its own; the lead only said it would: {d}");
    assert_eq!(d["critique"]["missing"], "changed_since", "{d}");
    let (state, note) = merge_of(&d);
    assert!(state == "held" && note.contains("1 个问题没解决、1 个问题改过但还没有人确认"), "{d}");
    assert_eq!(head(&h.repo), tip, "the branch did not move");
    over(&h, &run);
}

/// Whoever is sent an issue back and leaves it says so when handing in: it does not read as changed,
/// though something else was.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_its_assignee_left_does_not_read_as_changed() {
    let script = json!({ "T1": ["hold:t1-go", "leave:I2,a.txt"], "C1": ["find:T1 find:T1"], "C2": ["still"] });
    let h = harness("critique-left-issue", THREE, script);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let unknown = json!({ "summary": "好", "unchanged": ["I9"] });
    let (text, err) = tool(&h.runs, &run, "T1", "submit", unknown).await;
    assert!(err && text.contains("I9"), "only an issue in its work: {text}");
    std::fs::write(cwd_of(&h, &run).join("a.txt"), "T1\n").unwrap();
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let d = delivered(&events(&h.runs, &run));
    let reworked: Vec<bool> = d["issues"].as_array().unwrap().iter().map(|i| i["reworked"] == true).collect();
    assert_eq!((open(&d), reworked), (vec!["I1", "I2"], vec![true, false]), "{d}");
    over(&h, &run);
}

/// The first round came to nothing: the second looks for everything, and what it finds is fixed once
/// like what any last round finds.
#[tokio::test(flavor = "multi_thread")]
async fn a_round_nobody_handed_in_is_one_of_the_two() {
    let (h, run) = changed("critique-first-mute", THREE, json!({ "C1": ["mute"], "C2": ["find:T1"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "issue.sent_back")), (2, 1));
    let p = prompt(&evs, "C2", 1);
    assert!(p.contains("第 2 轮挑错（C2）：找出这个任务的成果哪里不对") && p.contains("全面检查"), "{p}");
    let d = delivered(&evs);
    assert_eq!((open(&d), &d["issues"][0]["reworked"]), (vec!["I1"], &json!(true)), "{d}");
    assert_eq!((merge_of(&d).0.as_str(), &d["critique"]["missing"]), ("held", &json!("changed_since")), "{d}");
    over(&h, &run);
}

/// A run an earlier Janus left past two rounds, the lead at work on what the third found: started again
/// it is brought to its delivery with no further round, and the kinds of event no longer written read
/// back.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_past_two_rounds_is_delivered_after_an_upgrade() {
    let (h, run) =
        changed("critique-upgrade", THREE, json!({ "C1": ["find"], "lead-told": ["hold:never", "write:b.txt"] })).await;
    wait_logged(&h, "lead-told hold:never").await;
    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    let add = |e: janus_model::testkit::E| {
        runs.k.db.insert_event(&Event { record_id: run.clone(), ts: now_ms(), ..e.0 }).unwrap();
    };
    use janus_kernel::records::RecordsDb;
    use janus_model::testkit::ev;
    for n in 2..=3 {
        let id = format!("C{n}");
        let def = json!({ "id": id, "title": format!("第 {n} 轮挑错"), "description": "", "deps": [], "accept": [],
            "member": "m2", "maxAttempts": 2, "critique": { "round": n } });
        let opened = json!({ "subtasks": [def], "outcome": "git:old", "sameKind": true, "changed": [], "version": "refs/janus/x/C" });
        add(ev("critique.opened").data(opened));
        let ended = json!({ "critique": { "round": n }, "skipped": false, "summary": "没有发现新问题" });
        add(ev("subtask.succeeded").subtask(&id).attempt(1).data(ended));
    }
    let stalled = json!({ "critique": "C3", "issues": ["I1"], "asMessage": true });
    add(ev("critique.stalled").to("lead").data(stalled));
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs.resume_run(&run).await.unwrap();
    wait_until(&runs, &run, "the delivery", |e| has(e, "run.delivered")).await;
    let evs = events(&runs, &run);
    assert_eq!(count(&evs, "critique.opened"), 3, "no fourth round");
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec!["I1"], Some(3)), "{d}");
    if let Some(run) = runs.run(&run) {
        run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus stops while a round is under way, and again while the lead is on what it found: each time
/// the rounds go on where they were, none of them twice.
#[tokio::test(flavor = "multi_thread")]
async fn the_rounds_go_on_after_a_restart() {
    let (h, run) = changed(
        "critique-restart",
        THREE,
        json!({ "C1": ["hold:never", "find"], "lead-told": ["hold:never", "write:b.txt"] }),
    )
    .await;
    let restart = async |runs: &Arc<Runs>| {
        stop_runs(runs).await;
        let runs = served_runs(&h.dir, |_| {});
        runs.recover().unwrap();
        runs.sessions.recover().unwrap();
        runs.resume_run(&run).await.unwrap();
        runs
    };
    wait_logged(&h, "C1 hold:never").await;
    let runs = restart(&h.runs).await;
    wait_until(&runs, &run, "the lead told", |e| has(e, "issue.sent_back")).await;
    wait_logged(&h, "lead-told hold:never").await;
    let runs = restart(&runs).await;
    wait_until(&runs, &run, "the delivery", |e| has(e, "run.delivered")).await;
    let evs = events(&runs, &run);
    let ids: Vec<Value> = data_of(&evs, "critique.opened").iter().map(|d| d["subtasks"][0]["id"].clone()).collect();
    assert_eq!(ids, ["C1", "C2"]);
    assert_eq!((count(&evs, "issue.raised"), count(&evs, "issue.sent_back"), count(&evs, "issue.resolved")), (1, 1, 1));
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    if let Some(run) = runs.run(&run) {
        run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An issue the lead leaves as it is, saying why, is sent back no more, but it is still open: it keeps
/// the result off the branch. Whoever critiques next is told only that it was not changed, not why; the
/// user is told both.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_left_with_a_reason_stays_open() {
    let script = json!({ "C1": ["find find"], "C2": ["still"], "lead-told": ["decline:I1", "write:b.txt"] });
    let (h, run) = changed("critique-declined", THREE, script).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let sent: Vec<Value> = data_of(&evs, "issue.sent_back").iter().map(|d| d["lead"].clone()).collect();
    assert_eq!(sent, [json!(["I1", "I2"]), json!(["I2"])], "I1 is not sent back again");
    let p = prompt(&evs, "C2", 1);
    assert!(p.contains("- I1：") && p.contains("这条没有改。") && !p.contains("用户要的就是这样"), "{p}");
    let d = delivered(&evs);
    assert_eq!(open(&d), ["I1", "I2"], "{d}");
    assert_eq!(d["issues"][0]["declined"], "用户要的就是这样", "the user reads the reason: {d}");
    assert_eq!((&d["issues"][0]["reworked"], &d["issues"][1]["reworked"]), (&Value::Null, &json!(true)), "{d}");
    assert_eq!(merge_of(&d).0, "held", "{d}");
    over(&h, &run);
}

/// What a delivery leaves unresolved is a page Janus publishes, each issue in its own words with why
/// the lead leaves it; the next delivery with something left is a new version of the same page. It is
/// no result: a turn that changes nothing is not critiqued for it, and whoever critiques next is
/// not pointed to it.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_unresolved_is_a_page_that_is_no_result() {
    let script = json!({ "C1": ["find"], "C2": ["still find"], "lead-told": ["decline:I1", "decline:I2"] });
    let (h, run) = changed("critique-issues-page", THREE, script).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let pages = |evs: &[Event]| -> Vec<Value> {
        let by_janus = |e: &&Event| e.kind() == EventKind::ArtifactPublished && e.actor() == Actor::Janus;
        evs.iter().filter(by_janus).filter_map(|e| e.data.clone()).collect()
    };
    let first = pages(&evs);
    assert_eq!((first.len(), &first[0]["version"], &first[0]["title"]), (1, &json!(1), &json!("没解决的问题")));
    let at = |kind: &str| evs.iter().position(|e| e.kind == kind).unwrap();
    assert!(at("artifact.published") < at("run.delivered"), "in the round it is about");
    let artifact = first[0]["artifact"].as_str().unwrap();
    let live = h.runs.run(&run).unwrap();
    let root = h.runs.sessions.dirs(&*live).artifacts();
    let file = |v: u32| janus_library::artifacts::file(&root, artifact, v, "index.html").unwrap();
    let page = std::fs::read_to_string(file(1)).unwrap();
    for said in ["I1 C1 发现的第 1 个问题", "照 C1 的步骤能看到", "用户要的就是这样", "第 1 次交付：1 个问题没解决"]
    {
        assert!(page.contains(said), "{said}: {page}");
    }
    assert!(page.contains("value=\"要改\"") && page.contains("value=\"可以不改\"") && !page.contains("{{"), "{page}");

    let critiques = count(&evs, "critique.opened");
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "I1 是什么意思" }));
    wait_until(&h.runs, &run, "the answer", |e| {
        e.iter().any(|e| {
            e.kind == "session.prompt"
                && e.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|p| p.starts_with("I1 是什么意思")))
        })
    })
    .await;
    lead_idle(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "run.delivered")), (critiques, 1), "nothing changed");

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再写一份 [write more.md]" }));
    wait_deliveries(&h, &run, 2).await;
    let evs = events(&h.runs, &run);
    let all = pages(&evs);
    assert_eq!(all.len(), 2);
    assert_eq!((&all[1]["artifact"], &all[1]["version"]), (&first[0]["artifact"], &json!(2)), "the same page");
    let page = std::fs::read_to_string(file(2)).unwrap();
    assert!(page.contains("I1 C1 发现的第 1 个问题") && page.contains("I2 C2 发现的第 1 个问题"), "{page}");
    assert!(!prompt(&evs, "C2", 1).contains("Artifact"), "not among the work to look at");
    over(&h, &run);
}

/// Left as it is, and then whoever critiques finds it is not one after all: it is resolved like any
/// other, and holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_left_as_it_is_may_still_turn_out_to_be_none() {
    let (h, run) =
        changed("critique-declined-gone", THREE, json!({ "C1": ["find find"], "lead-told": ["decline:I1"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let gone = |id: &str| json!({ "id": id, "critique": "C2" });
    assert_eq!(data_of(&evs, "issue.resolved"), [gone("I1"), gone("I2")]);
    let d = delivered(&evs);
    assert_eq!((open(&d), merge_of(&d).0.as_str()), (vec![], "merged"), "{d}");
    over(&h, &run);
}

/// The rounds changed the work after the lead had written its report: once they are over it writes
/// it again, given the facts alone, and that is the report delivered.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_writes_its_conclusion_again_once_the_work_changed() {
    let (h, run) =
        changed("critique-conclude", THREE, json!({ "T1": ["write:a.txt", "edit:a.txt"], "C1": ["find:T1"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "critique.settled")), (2, 1));
    let told = lead_told(&h);
    assert_eq!(told.len(), 1, "asked nothing while T1 was fixing it: {told:?}");
    assert!(told[0].contains("改过的文件：a.txt") && told[0].contains("没有还没解决的问题"), "{}", told[0]);
    assert!(!told[0].contains("C1 发现的"), "the facts, not how it went: {}", told[0]);
    let d = delivered(&evs);
    assert!(d["headline"].as_str().unwrap().contains("按现在的成果重写"), "{d}");
    over(&h, &run);
}

/// Writing it again, the lead changes the result once more, a page it had published too: that starts no
/// round, and the delivery says that nobody looked since. With no issue left it is merged.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_made_while_concluding_starts_no_round() {
    let script = json!({ "T1": ["write:a.txt", "edit:a.txt"], "C1": ["find:T1"], "lead-told": ["publish"] });
    let h = harness("critique-conclude-page", THREE, script);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    release(&h, "lead-go", "## 结论\n见页面。[artifact]");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let versions: Vec<Value> = data_of(&evs, "artifact.published").iter().map(|d| d["version"].clone()).collect();
    assert_eq!(versions, [json!(1), json!(2)]);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "critique.settled")), (2, 1));
    let told = lead_told(&h);
    assert_eq!(told.len(), 1);
    assert!(told[0].contains("发布过的 Artifact 也跟着更新") && told[0].contains("改了也没有人再看"), "{}", told[0]);
    let d = delivered(&evs);
    assert_eq!((&d["critique"]["missing"], &d["issues"]), (&json!("changed_since"), &json!([])), "{d}");
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    over(&h, &run);
}

/// A subtask the lead asked to have critiqued is looked at before what builds on it starts: what is
/// found goes back into its session, and the next one starts only once that is over.
#[tokio::test(flavor = "multi_thread")]
async fn what_builds_on_a_critiqued_subtask_waits_for_it() {
    let h = harness("critique-subtask", THREE, json!({ "C1": ["find"] }));
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({ "critique": true })), subtask("D1", "m1", json!({ "deps": ["T1"] }))]),
    )
    .await;
    wait_until(&h.runs, &run, "D1", |e| subtask_event(e, "subtask.succeeded", "D1")).await;
    let evs = events(&h.runs, &run);
    let at = |kind: &str, id: &str| {
        evs.iter()
            .rposition(|e| e.kind == kind && e.subtask.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("{kind} {id}"))
    };
    assert_eq!(data_of(&evs, "critique.opened")[0]["subtasks"][0]["critique"], json!({ "round": 1, "target": "T1" }));
    assert_eq!(data_of(&evs, "critique.opened")[0]["subtasks"][0]["member"], "m2");
    assert!(prompt(&evs, "C1", 1).contains("找出子任务 T1 的成果哪里不对"));
    assert!(at("subtask.succeeded", "C1") < at("subtask.reopened", "T1"));
    assert!(at("subtask.succeeded", "T1") < at("attempt.started", "C2"));
    assert!(at("subtask.succeeded", "C2") < at("attempt.started", "D1"), "D1 waited for the second round");
    assert_eq!(count(&evs, "attempt.started"), 5, "T1 twice, C1, C2, D1");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert!(!has(&events(&h.runs, &run), "critique.settled"), "nothing in the result changed");
    over(&h, &run);
}

/// A subtask's critique has two rounds as well: what the second finds is fixed, and then what builds on
/// it starts, with the issue still listed. The critique of the whole result comes on top.
#[tokio::test(flavor = "multi_thread")]
async fn a_critiqued_subtask_lets_go_after_two_rounds() {
    let h = harness(
        "critique-subtask-two",
        THREE,
        json!({ "T1": ["edit:a.txt"], "C1": ["find"], "C2": ["still"], "C3": ["still"] }),
    );
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({ "critique": true })), subtask("D1", "m1", json!({ "deps": ["T1"] }))]),
    )
    .await;
    wait_until(&h.runs, &run, "D1", |e| subtask_event(e, "subtask.succeeded", "D1")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(count(&evs, "critique.opened"), 2);
    assert_eq!(count(&evs, "attempt.started"), 6, "T1 three times, C1, C2, D1");
    let p = prompt(&evs, "C2", 1);
    assert!(p.contains("核对子任务 T1 的成果上一轮的问题改好没有") && p.contains("上一轮之后改过的文件：a.txt"), "{p}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let targets: Vec<Value> =
        data_of(&evs, "critique.opened").iter().map(|d| d["subtasks"][0]["critique"].clone()).collect();
    assert_eq!(targets[2..], [json!({ "round": 1 }), json!({ "round": 2 })], "the whole result's own two");
    let d = delivered(&evs);
    assert_eq!((&d["critique"]["rounds"], merge_of(&d).0.as_str()), (&json!(2), "merged"), "{d}");
    over(&h, &run);
}

/// With the slots taken, a critique that something waits for goes ahead of the subtasks put on the
/// board before it.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_goes_first_in_the_queue() {
    let h = harness_with(
        "critique-first",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["hold:t1-go"] }),
        |c| c.runs.max_concurrent_attempts = 1,
    );
    let run =
        start(&h, json!([subtask("T1", "m1", json!({ "critique": true })), subtask("T2", "m3", json!({}))])).await;
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "all done", |e| {
        ["T1", "T2", "C1"].iter().all(|t| subtask_event(e, "subtask.succeeded", t))
    })
    .await;
    let evs = events(&h.runs, &run);
    let at =
        |id: &str| evs.iter().position(|e| e.kind == "attempt.started" && e.subtask.as_deref() == Some(id)).unwrap();
    assert!(at("C1") < at("T2"));
    over(&h, &run);
}

/// The lead sends the work back while it is being critiqued: what that round saw is the old result, so
/// the new one is looked at again before anything builds on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_of_an_old_result_does_not_stand_for_the_new_one() {
    let h = harness("critique-old", THREE, json!({ "T1": ["ok", "hold:t1-go"], "C1": ["hold:c1-go"] }));
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({ "critique": true })), subtask("D1", "m1", json!({ "deps": ["T1"] }))]),
    )
    .await;
    wait_until(&h.runs, &run, "C1 at work", |e| subtask_event(e, "attempt.started", "C1")).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "continue", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    release(&h, "c1-go", "");
    wait_until(&h.runs, &run, "C1 done", |e| subtask_event(e, "subtask.succeeded", "C1")).await;
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "D1", |e| subtask_event(e, "attempt.started", "D1")).await;
    let evs = events(&h.runs, &run);
    let at =
        |kind: &str, id: &str| evs.iter().rposition(|e| e.kind == kind && e.subtask.as_deref() == Some(id)).unwrap();
    assert!(at("subtask.succeeded", "T1") < at("attempt.started", "C2"));
    assert!(at("subtask.succeeded", "C2") < at("attempt.started", "D1"));
    over(&h, &run);
}

/// The user ends the critique in its session: that is it for this delivery, which says so.
#[tokio::test(flavor = "multi_thread")]
async fn the_user_may_end_a_critique() {
    let (h, run) = changed("critique-skipped", THREE, json!({ "C1": ["slow"] })).await;
    wait_logged(&h, "C1 slow").await;
    act(&h, &run, json!({ "type": "finish", "subtask": "C1" }));
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(count(&evs, "critique.opened"), 1);
    assert_eq!(delivered(&evs)["critique"]["missing"], "skipped");
    over(&h, &run);
}

/// The person takes the lead over between its turns and lets go again: they ended no turn of its, so
/// what the team changes afterwards is critiqued as ever.
#[tokio::test(flavor = "multi_thread")]
async fn looking_in_on_an_idle_lead_skips_no_critique() {
    let h = harness("critique-looked-in", THREE, json!({ "T1": ["hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    finish_lead(&h);
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
    wait_until(&h.runs, &run, "taken over", |e| has(e, "session.taken_over")).await;
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    wait_until(&h.runs, &run, "let go", |e| has(e, "session.interrupted")).await;
    std::fs::write(h.runs.run(&run).unwrap().hub.workdir.join("a.txt"), "a\n").unwrap();
    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &run).await;
    assert_eq!(count(&events(&h.runs, &run), "critique.opened"), 1);
    over(&h, &run);
}

/// A collaborator fixing what a round found asks the lead while the person holds it, taken over
/// between its turns, whether or not they said something to it. Let go with what is there, the lead
/// answers: the question is still its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_left_while_the_lead_was_held_reaches_it() {
    for said in [false, true] {
        let script = json!({ "T1": ["write:a.txt", "hold:t1-go:ask", "ok"], "C1": ["find:T1 a.txt"] });
        let h = harness(&format!("critique-held-question-{said}"), THREE, script);
        std::fs::write(h.dir.join("fake/steer"), "").unwrap();
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
        finish_lead(&h);
        wait_logged(&h, "T1 hold:t1-go:ask").await;
        lead_idle(&h.runs, &run).await;
        act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
        let theirs = |n: usize| {
            move |e: &[Event]| {
                data_of(e, "member.status").iter().filter(|d| d["note"] == "turn_over_taken_over").count() == n
            }
        };
        wait_until(&h.runs, &run, "taken over", theirs(1)).await;
        if said {
            act(&h, &run, json!({ "type": "message", "member": "lead", "text": "做到哪了" }));
            wait_until(&h.runs, &run, "answered, and theirs again", theirs(2)).await;
        }
        release(&h, "t1-go", "");
        let queued = |e: &[Event]| data_of(e, "message.routed").iter().any(|d| d["delivery"] == "queued");
        wait_until(&h.runs, &run, "the question waiting for the lead", queued).await;
        act(&h, &run, json!({ "type": "finish", "member": "lead" }));
        wait_until(&h.runs, &run, "the question in the lead's turn", |e| followups(e, "[提问]") == 1).await;
        assert!(!has(&events(&h.runs, &run), "question.escalated"), "the lead's to answer");
        answer_question(&h.runs, &run, "T1", "按 A").await;
        wait_delivered(&h.runs, &run).await;
        over(&h, &run);
    }
}

/// How many prompts that started a turn of the lead's say `what`.
fn followups(evs: &[Event], what: &str) -> usize {
    let says = |d: &&Value| d["channel"] == "followup" && d["prompt"].as_str().unwrap().contains(what);
    data_of(evs, "session.prompt").iter().filter(says).count()
}

/// Let go when nobody reads the board any more, the question goes to the person, and what had
/// queued starts no turn of the lead's, whose reply would stand for its report: it goes in with
/// the next thing the lead is told.
#[tokio::test(flavor = "multi_thread")]
async fn what_queued_for_a_lead_off_the_board_starts_no_turn() {
    let h = harness("critique-held-off-board", THREE, json!({ "T1": ["hold:t1-go:ask", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    finish_lead(&h);
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
    wait_until(&h.runs, &run, "taken over", |e| has(e, "session.taken_over")).await;
    release(&h, "t1-go", "");
    let queued = |e: &[Event]| data_of(e, "message.routed").iter().any(|d| d["delivery"] == "queued");
    wait_until(&h.runs, &run, "the question waiting for the lead", queued).await;
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    wait_until(&h.runs, &run, "the person's to answer", |e| has(e, "question.escalated")).await;
    let key = data_of(&events(&h.runs, &run), "question.escalated")[0]["key"].clone();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "T1", "answer": "alpha" }));
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(followups(&evs, ""), 0, "no turn of the lead's since its report");
    assert!(delivered(&evs)["summary"].as_str().unwrap().contains("目标已完成"));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "辛苦了" }));
    wait_until(&h.runs, &run, "the next turn", |e| followups(e, "辛苦了") == 1).await;
    assert_eq!(followups(&events(&h.runs, &run), "[提问]"), 1, "with what had queued");
    over(&h, &run);
}

/// Ending the second round leaves what the first found as it is known to be: changed since, and
/// confirmed by nobody.
#[tokio::test(flavor = "multi_thread")]
async fn the_user_may_end_the_second_round() {
    let (h, run) = changed("critique-skipped-two", THREE, json!({ "C1": ["find:T1 a.txt"], "C2": ["slow"] })).await;
    wait_logged(&h, "C2 slow").await;
    act(&h, &run, json!({ "type": "finish", "subtask": "C2" }));
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(count(&evs, "critique.opened"), 2);
    let d = delivered(&evs);
    assert_eq!(d["critique"]["missing"], "skipped");
    assert_eq!((open(&d), &d["issues"][0]["reworked"]), (vec!["I1"], &json!(true)), "{d}");
    assert_eq!(merge_of(&d).0, "held");
    over(&h, &run);
}

/// After a delivery that was merged, more work leaves an issue open: only that later work stays off
/// the branch.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_issue_keeps_only_later_work_off_the_branch() {
    let (h, run) = changed("critique-later", THREE, json!({ "C2": ["find"], "lead-told": ["decline:I1"] })).await;
    wait_delivered(&h.runs, &run).await;
    assert!(has(&events(&h.runs, &run), "run.merged"));
    let tip = head(&h.repo);
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再写一份 [write more.md]" }));
    wait_deliveries(&h, &run, 2).await;
    let d = delivered(&events(&h.runs, &run));
    assert_eq!((open(&d), merge_of(&d).0.as_str()), (vec!["I1"], "held"), "{d}");
    assert_eq!(d["critique"]["rounds"], 1, "counted since the last delivery: {d}");
    assert_eq!(head(&h.repo), tip);
    assert!(!h.repo.join("more.md").exists());
    over(&h, &run);
}

/// The lead's agent exits halfway through fixing what a round found: what it had changed is not
/// delivered. It goes back into its session as it does before its goal is met, and the rounds go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_cut_off_while_fixing_goes_back_to_it() {
    let (h, run) = changed("critique-lead-dies", THREE, json!({ "C1": ["find"], "lead-told": ["die:b.txt"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert!(h.calls().contains("lead resumed "), "{}", h.calls());
    assert_eq!(data_of(&evs, "lead.failed")[0]["next"], "reopen");
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    assert_eq!(count(&evs, "run.delivered"), 1);
    over(&h, &run);
}

/// Its agent exits between turns, while a round is under way: it is opened again once there is something
/// for it, not before.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_gone_between_turns_comes_back_for_an_issue() {
    let script = json!({ "C1": ["hold:c1-go find"], "lead-told": ["write:b.txt"] });
    let (h, run) = changed("critique-lead-rests", THREE, script).await;
    wait_logged(&h, "C1 hold:c1-go find").await;
    let live = h.runs.run(&run).unwrap();
    let conn = live.hub.st.lock().unwrap().sessions[&SessionKey::Lead].conn.clone();
    conn.kill().await;
    assert!(settle(&h.runs, Duration::from_secs(10), || live.hub.st.lock().unwrap().main.sid().is_none()).await);
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(live.hub.st.lock().unwrap().main.sid().is_none(), "nothing for it yet");
    release(&h, "c1-go", "");
    wait_delivered(&h.runs, &run).await;
    let told = lead_told(&h);
    assert!(told.len() == 1 && told[0].contains("会话中断了") && told[0].contains("I1"), "{told:?}");
    let d = delivered(&events(&h.runs, &run));
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    over(&h, &run);
}

/// The same after an earlier delivery, in the conversation a restart opened.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_cut_off_in_a_later_round_goes_back_to_it() {
    let script = json!({ "C2": ["find"], "lead-told": ["die:b.txt"] });
    let (h, run) = changed("critique-later-dies", THREE, script).await;
    wait_delivered(&h.runs, &run).await;
    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    let h = Harness { runs, dir: h.dir.clone(), repo: h.repo.clone() };
    h.runs
        .act_on_run(
            &run,
            &action_of(json!({ "type": "message", "member": "lead", "text": "再写一份 [write more.md]" })),
        )
        .await
        .unwrap();
    wait_deliveries(&h, &run, 2).await;
    let evs = events(&h.runs, &run);
    assert!(h.calls().contains("lead resumed "), "{}", h.calls());
    let d = delivered(&evs);
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    over(&h, &run);
}

/// Its Agent runs out of quota instead: the run waits for the person with the report held, and goes
/// on from there once that is dealt with.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_out_of_quota_while_fixing_is_waited_for() {
    let (h, run) = changed("critique-lead-quota", THREE, json!({ "C1": ["find"], "lead-told": ["limit:b.txt"] })).await;
    wait_until(&h.runs, &run, "the lead stopped", |e| has(e, "lead.failed")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "run.delivered") && !has(&evs, "run.merged"), "half of it is not delivered");
    assert_eq!(data_of(&evs, "lead.failed")[0]["next"], "quota");
    let key = data_of(&evs, "quota.ran_out")[0]["key"].clone();
    h.runs.act_on_run(&run, &action_of(json!({ "type": "quota", "key": key }))).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    let d = delivered(&events(&h.runs, &run));
    assert_eq!((open(&d), d["critique"]["rounds"].as_i64()), (vec![], Some(2)), "{d}");
    over(&h, &run);
}

/// A turn of the lead's after a delivery ends just as something else wants the scheduler back (the
/// team changed, a quota settled): only one of them takes the round to its delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_round_after_delivery_has_one_driver() {
    let (h, run) = changed("critique-one-driver", THREE, json!({})).await;
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    for n in 0..5 {
        std::fs::write(r.hub.workdir.join("later.md"), format!("{n}\n")).unwrap();
        let (runs, live) = (h.runs.clone(), r.clone());
        let turn = std::thread::spawn({
            let on = tokio::runtime::Handle::current();
            move || {
                let _on = on.enter();
                runs.turn_after_delivery(&live, "## 结论\n又改了", false)
            }
        });
        while !turn.is_finished() {
            h.runs.ensure_driver(&r);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        turn.join().unwrap();
        wait_deliveries(&h, &run, n + 2).await;
        r.hub.driving.idle().await;
    }
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "run.delivered")), (6, 6));
    over(&h, &run);
}

/// Outside Git a result only in a folder of what is built, which is no part of the print otherwise,
/// is seen by who is on record as having written it.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_in_a_build_folder_outside_git_is_critiqued() {
    let h = harness("critique-dist", THREE, json!({ "T1": ["edit:dist/page.html"] }));
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    std::fs::create_dir_all(h.repo.join("dist")).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(delivered(&evs)["critique"], json!({ "rounds": 1, "sameKind": true }));
    over(&h, &run);
}

/// The lead has a subtask done again while its first result is being critiqued: what was found in that
/// one is checked in the new one first, not sent back to be fixed in it.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_found_in_an_older_result_is_checked_in_the_new_one() {
    let h = harness("critique-older", THREE, json!({ "T1": ["edit:a.txt", "edit:a.txt"], "C1": ["hold:c1-go find"] }));
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({ "critique": true })), subtask("D1", "m1", json!({ "deps": ["T1"] }))]),
    )
    .await;
    wait_logged(&h, "C1 hold:c1-go find").await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "continue", "note": "改用别的写法" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 again", |e| {
        e.iter().filter(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    release(&h, "c1-go", "");
    wait_until(&h.runs, &run, "D1", |e| subtask_event(e, "subtask.succeeded", "D1")).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "issue.raised"), count(&evs, "issue.sent_back"), count(&evs, "issue.resolved")), (1, 0, 1));
    assert_eq!(evs.iter().filter(|e| e.kind == "attempt.started" && e.subtask.as_deref() == Some("T1")).count(), 2);
    over(&h, &run);
}
