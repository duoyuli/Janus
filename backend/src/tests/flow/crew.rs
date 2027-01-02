//! Bringing others into a chat (`Solos::bring_in`, `Runs::take_chat`): the chat goes on as a goal
//! run, the same record with everything said, and its lead starts from the chat.

use super::*;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_library::project::ProjectInput;
use janus_model::chat::NewChat;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::{One, Who};
use janus_session::messages::HandedBy;

/// Project 「账本」, a Git repository under a `chats` folder: the scripted agent answers there as in a
/// chat, and leads as in any copy of it.
fn ledger(h: &Harness) -> (String, PathBuf) {
    let dir = h.dir.join("chats").join("ledger");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("total.ts"), "export {}\n").unwrap();
    init_repo(&dir);
    sh(&dir, &["add", "total.ts"]);
    sh(&dir, &["commit", "-qm", "init"]);
    let made = ProjectInput {
        name: Some("账本".into()),
        path: Some(dir.written()),
        who: Some(Who::Agent("fake".into())),
        ..ProjectInput::default()
    };
    (h.app.library.save_project(&made).unwrap().id, dir)
}

fn pair(lead: &str) -> Value {
    json!({ "lead": { "employee": lead }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] })
}

/// A chat with employee `who` in project `project` ("" for none) that answered 「税额差一分」.
async fn talked(h: &Harness, who: &str, project: &str) -> String {
    let body = json!({ "project": project, "who": { "employee": who }, "text": "税额差一分" });
    let id = post_ok(h, "/api/start", body).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "税额差一分")).await;
    idle(h, &id).await;
    id
}

/// Wait until chat `id` is between turns.
async fn idle(h: &Harness, id: &str) {
    settle(&h.app, Duration::from_secs(10), || {
        h.app.solos.solo(id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
    })
    .await;
}

async fn bring_in(h: &Harness, id: &str, team: Value) -> (u16, Value) {
    post(&h.app, &format!("/api/solos/{id}/actions"), json!({ "type": "crew", "team": team })).await
}

/// Whoever is listed in 「对话」 is not brought into a chat, nor put in a team to start with; the one
/// the chat is with, listed there too, stays and leads those who come.
#[tokio::test(flavor = "multi_thread")]
async fn those_who_chat_alone_bring_others_in_and_are_not_brought() {
    let h = harness("crew-chats-alone", &[("lead", false), ("m1", true)], json!({}));
    let (project, _) = ledger(&h);
    let list = |who: &str, group: &str| {
        let mut e = h.app.k.db.get_config(ConfigKind::Employee, who).unwrap().unwrap();
        e["group"] = json!(group);
        h.app.k.db.put_config(ConfigKind::Employee, who, &e, 0).unwrap();
    };
    list("lead", "对话");
    list("m1", "对话");
    let id = talked(&h, "lead", &project).await;
    let (code, said) = bring_in(&h, &id, pair("lead")).await;
    let said = said.to_string();
    assert!(code == 400 && said.contains("「m1」在「对话」分组里") && !said.contains("「lead」"), "{code} {said}");
    assert!(h.app.k.db.record(&id).unwrap().unwrap().kind == RecordKind::Solo(SoloKind::Chat), "still a chat");
    let mut body = json!({ "project": project, "who": { "team": pair("lead") } });
    let (code, said) = post(&h.app, "/api/start/draft", body.clone()).await;
    assert!(code == 200 && said["problems"].to_string().contains("「对话」分组里"), "{said}");
    body["text"] = json!("做");
    let (code, said) = post(&h.app, "/api/start", body).await;
    assert!(code == 400 && said.to_string().contains("「对话」分组里"), "{code} {said}");
    list("m1", "研发");
    let (code, said) = bring_in(&h, &id, pair("lead")).await;
    assert_eq!(code, 200, "{said}");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().kind, RecordKind::Goal);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat in its agent's plan mode goes on as a goal run out of it: nobody there would approve the plan.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_plans_leads_without_its_plan_mode() {
    let h = harness("crew-plans", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/plan-mode"), "").unwrap();
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["options"]["plan"] = json!({ "control": "mode", "at": 1, "option": { "value": "plan", "name": "Plan" } });
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, 0).unwrap();
    let (project, _) = ledger(&h);
    let body = json!({ "project": project, "who": { "employee": "lead" }, "text": "税额差一分", "controls": { "mode": "plan" } });
    let id = post_ok(&h, "/api/start", body).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "税额差一分")).await;
    idle(&h, &id).await;
    let members = || h.app.k.db.record(&id).unwrap().unwrap().snapshot["members"].to_string();
    assert!(members().contains(r#""mode":"plan""#), "{}", members());

    let (code, said) = bring_in(&h, &id, pair("lead")).await;
    assert_eq!(code, 200, "{said}");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().kind, RecordKind::Goal);
    assert!(!members().contains("plan"), "{}", members());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Whoever handed the chat out, what others come in for is the person's own goal, not said to be from them; the first
/// thing they said there still handed the chat out.
#[tokio::test(flavor = "multi_thread")]
async fn the_goal_others_are_brought_in_for_is_the_persons() {
    let h = harness("crew-dispatched", &[("lead", false), ("m1", true)], json!({}));
    let (project, _) = ledger(&h);
    let desk = talked(&h, "m1", "").await;
    let page = async |of: &str, id: &str, lang: &str| -> Value {
        let (status, view) = get(&h.app, &format!("/api/{of}/{id}/view?lang={lang}")).await;
        assert_eq!(status, 200, "{view}");
        serde_json::from_str(&view).unwrap()
    };
    let over = |view: &Value| -> Vec<String> {
        let lines = view["lines"].as_object().unwrap().values().filter(|l| l["kind"] == "bubbles");
        let said = lines.flat_map(|l| l["items"].as_array().unwrap().clone());
        let mut by: Vec<_> = said.filter_map(|b| b["by"]["line"].as_str().map(str::to_owned)).collect();
        // One message is of several events, each with the words over it.
        by.dedup();
        by
    };
    for (origin, from, line) in [
        (RecordOrigin::Steward { dispatch_key: None }, None, "管家派给 lead"),
        (RecordOrigin::Chat { chat_id: desk }, Some(HandedBy::Chat("m1")), "m1 派给 lead"),
        (
            RecordOrigin::Loop { loop_id: "gone".into(), dispatch_key: None, source_url: None },
            Some(HandedBy::Loop("分拣")),
            "来自已删除的值班「分拣」",
        ),
    ] {
        let text = if from.is_none() { "税额差一分" } else { "" };
        let c = NewChat {
            who: One::Employee("lead".into()),
            project: project.clone(),
            text: text.into(),
            ..NewChat::default()
        };
        let id = h.app.solos.start_chat(c, origin).unwrap();
        if let Some(from) = from {
            // As a dispatch does.
            h.app.k.db.set_solo_title_if_none(&id, "税额差一分").unwrap();
            let solo = h.app.solos.solo(&id).unwrap();
            let said = h.app.sessions.post_from_dispatcher(&*solo, from, "税额差一分");
            let said = janus_session::Steer::Message(said);
            h.app.sessions.send_steer(&*solo, janus_session::SendTo::LEAD, said).unwrap();
        }
        wait_until(&h.app, &id, "the first reply", |e| has(e, "member.message")).await;
        idle(&h, &id).await;
        assert_eq!(over(&page("solos", &id, "zh").await), [line]);

        let (status, said) = bring_in(&h, &id, pair("lead")).await;
        assert_eq!(status, 200, "{said}");
        wait_until(&h.app, &id, "the goal", |e| prompts(e).iter().any(|(c, _)| c == "goal")).await;
        for lang in ["zh", "en"] {
            let view = page("runs", &id, lang).await;
            assert!(view["page"]["goalBy"].is_null(), "{line}: {}", view["page"]["goalBy"]);
        }
        assert_eq!(over(&page("runs", &id, "zh").await), [line], "it did hand the chat out, to whom it was with");
        act(&h, &id, json!({ "type": "cancel" }));
        wait_status(&h.app, &id, "cancelled").await;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The prompts that went into the lead's session, without its system layer: channel and text.
fn prompts(evs: &[Event]) -> Vec<(String, String)> {
    evs.iter()
        .filter(|e| e.kind() == EventKind::SessionPrompt)
        .filter_map(|e| e.data.as_ref().filter(|d| !d["via"].is_string()))
        .map(|d| (d["channel"].as_str().unwrap_or("").into(), d["prompt"].as_str().unwrap_or("").into()))
        .collect()
}

/// The one the chat was with goes on in the session it had: told once that it leads and who is
/// with it, it says how it will divide the work and then gets the goal. The record keeps its id,
/// what was said, the files Janus kept for it, and what was left uncommitted in the folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_goes_on_as_a_goal_run_its_agent_leads() {
    let h = harness("crew", &[("lead", false), ("m1", true)], json!({}));
    let (project, folder) = ledger(&h);
    let id = talked(&h, "lead", &project).await;
    std::fs::write(folder.join("draft.md"), "half done\n").unwrap();
    let chat = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id);
    std::fs::create_dir_all(chat.attachments()).unwrap();
    std::fs::write(chat.attachments().join("shot.png"), "png").unwrap();
    let shot = chat.attachments().join("shot.png").written();
    let said = ev(EventKind::SessionNotice, Actor::Lead, format!("看了 {shot}")).data(json!({ "title": shot }));
    h.app.solos.sessions.record(&id, said).unwrap();
    // The page folds the log before it is rewritten.
    let (before, _) = get(&h.app, &format!("/api/solos/{id}/view")).await;
    assert_eq!(before, 200);
    let old_session = h.calls().lines().filter(|l| l.starts_with("chat session")).count();

    let (status, answer) = bring_in(&h, &id, pair("lead")).await;
    assert_eq!((status, &answer), (200, &json!({ "ok": true, "owner": "run" })));
    wait_until(&h.app, &id, "the goal", |e| prompts(e).iter().any(|(c, _)| c == "goal")).await;
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!((row.kind, row.title.as_str()), (RecordKind::Goal, "税额差一分"));
    assert!(h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().is_empty(), "it is no chat any more");

    let evs = events(&h.app, &id);
    assert!(replied(&evs, "税额差一分"), "what was said is still there");
    assert!(evs.iter().all(|e| e.owner == LogOwner::Run));
    let sent = prompts(&evs);
    let channels: Vec<&str> = sent.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(channels, ["followup", "crew", "goal"], "{sent:?}");
    assert!(sent[1].1.contains("协作者：\n- m1") && sent[1].1.contains("不动手"), "{}", sent[1].1);
    assert_eq!(sent[2].1, "/goal 把前面聊的这件事做完：税额差一分");
    let log = h.calls();
    assert_eq!(log.lines().filter(|l| l.starts_with("chat session")).count(), old_session, "no new session: {log}");
    let copy = PathBuf::from(&row.workdir);
    assert!(log.contains(&format!("loaded in {}", copy.display())), "the chat's own session, in the copy: {log}");
    assert_eq!(std::fs::read_to_string(copy.join("draft.md")).unwrap(), "half done\n");

    // Its files are where a goal run's are, and its log names them there.
    let goal = RecordKind::Goal.dirs(&h.app.k.cfg.layout, &id);
    assert!(goal.attachments().join("shot.png").exists() && !chat.data.exists());
    let notice = evs.iter().find(|e| e.kind() == EventKind::SessionNotice).unwrap();
    let now = goal.attachments().join("shot.png").written();
    assert_eq!((notice.text.as_str(), &notice.data.as_ref().unwrap()["title"]), (&*format!("看了 {now}"), &json!(now)));
    let (status, view) = get(&h.app, &format!("/api/runs/{id}/view?lang=zh")).await;
    assert_eq!(status, 200);
    // As JSON has them.
    let names = |path: &str| view.contains(json!(path).to_string().trim_matches('"'));
    assert!(view.contains("拉人进来") && names(&now) && !names(&shot), "{view}");

    finish_lead(&h);
    wait_delivered(&h.app, &id).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a chat takes the turn to write worktrees, then keeps everyone from its copy; so does
/// bringing others in: waiting for that turn it holds no copy, or the two would wait for each other for good.
#[tokio::test(flavor = "multi_thread")]
async fn bringing_others_in_waits_for_worktrees_before_it_holds_the_copies() {
    let h = harness("crew-locks", &[("lead", false), ("m1", true)], json!({}));
    let (project, folder) = ledger(&h);
    std::fs::write(folder.join("draft.md"), "half done\n").unwrap();
    let id = talked(&h, "lead", &project).await;
    // Its look at its copy after the turn is over.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (held, wait) = (std::sync::mpsc::channel::<()>(), std::sync::mpsc::channel::<()>());
    let writes = h.app.solos.worktree_writes.clone();
    let holder = std::thread::spawn(move || {
        let _writing = writes.take();
        held.0.send(()).unwrap();
        wait.1.recv().unwrap();
    });
    held.1.recv().unwrap();
    let (app, path) = (h.app.clone(), format!("/api/solos/{id}/actions"));
    let bringing =
        tokio::spawn(async move { post(&app, &path, json!({ "type": "crew", "team": pair("lead") })).await });
    eventually("its session closed for the team", || h.app.solos.solo(&id).is_none()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    // A look at some copy may hold them for a moment; what waits for the worktrees would for good.
    let free = settle(&h.app, Duration::from_secs(5), || janus_solos::testkit::copies_free(&h.app.solos)).await;
    assert!(!bringing.is_finished(), "it waits for the worktrees");
    wait.0.send(()).unwrap();
    holder.join().unwrap();
    let (status, said) = bringing.await.unwrap();
    assert_eq!(status, 200, "{said}");
    assert!(free, "it held the copies while it waited for the worktrees");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Someone else leads: they start a session of their own and read what was said to whom.
#[tokio::test(flavor = "multi_thread")]
async fn another_lead_reads_what_was_said() {
    let h = harness("crew-other", &[("lead", false), ("m1", true)], json!({}));
    let (project, _) = ledger(&h);
    let id = talked(&h, "m1", &project).await;
    let (status, answer) = bring_in(&h, &id, pair("lead")).await;
    assert_eq!(status, 200, "{answer}");
    wait_until(&h.app, &id, "the goal", |e| prompts(e).iter().any(|(c, _)| c == "goal")).await;
    let channels: Vec<String> = prompts(&events(&h.app, &id)).into_iter().map(|(c, _)| c).collect();
    assert_eq!(channels, ["followup", "goal"]);
    let told = events(&h.app, &id)
        .into_iter()
        .rfind(|e| e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration"))
        .and_then(|e| e.data.unwrap()["prompt"].as_str().map(str::to_owned))
        .unwrap();
    assert!(told.contains("用户：税额差一分") && told.contains("用户先和「") && !told.contains("用户先和你"), "{told}");
    assert!(!h.calls().contains("loaded in"), "{}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.app, &id).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The addresses of a chat's artifact given out before others were brought in open it as before,
/// on this Mac and on other devices: the frame, the way to its versions, the page, and on this Mac
/// alone its comments, which reach the lead. The key still counts, and no other id opens with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chats_artifact_links_open_it_once_it_is_a_run() {
    let h = harness_with("crew-artifact", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.shared.features.other_devices = true;
    });
    let c = super::chats::tool_chat(&h, false).await;
    let (project, _) = ledger(&h);
    let (text, err) = c.call("publish_artifact", json!({ "title": "对账", "html": "<h1>one</h1>" })).await;
    assert!(!err, "{text}");
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();
    let (text, err) =
        c.call("publish_artifact", json!({ "artifact": artifact, "base_version": 1, "html": "<h1>two</h1>" })).await;
    assert!(!err, "{text}");
    let here = format!("http://{}", h.app.k.cfg.addr);
    let link = async |owner: &str| {
        let url = format!("{here}/api/{owner}/{}/artifacts/{artifact}/link", c.id);
        let r = crate::api::as_this_mac(&h.app.k.cfg.layout).get(url).send().await.unwrap();
        r.json::<Value>().await.unwrap()["path"].as_str().unwrap().to_string()
    };
    let v2 = link("solos").await;
    crate::api::other_devices::listen(&h.app).await;
    let elsewhere = format!("http://[::1]:{}", h.app.other_devices.reach(Default::default()).await.port);
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let got = async |base: &str, path: &str| {
        let r = browser.get(format!("{base}{path}")).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    };

    idle(&h, &c.id).await;
    let into = json!({ "type": "project", "project": project });
    let (status, answer) = post(&h.app, &format!("/api/solos/{}/actions", c.id), into).await;
    assert_eq!(status, 200, "{answer}");
    idle(&h, &c.id).await;
    let (status, answer) = bring_in(&h, &c.id, pair("lead")).await;
    assert_eq!(status, 200, "{answer}");
    wait_until(&h.app, &c.id, "the goal", |e| prompts(e).iter().any(|(c, _)| c == "goal")).await;
    assert_eq!(h.app.k.db.record(&c.id).unwrap().unwrap().kind, RecordKind::Goal);

    for base in [&here, &elsewhere] {
        let (status, frame) = got(base, &v2).await;
        assert!(status == 200 && frame.contains("对账"), "{base}: {frame}");
        assert!(got(base, &format!("{v2}index.html")).await.1.contains("two"));
        let (status, list) = got(base, &format!("{v2}.versions")).await;
        assert_eq!(status, 200, "{list}");
        let list: Value = serde_json::from_str(&list).unwrap();
        let v1 = list["list"].as_array().unwrap().last().unwrap()["path"].as_str().unwrap().to_string();
        assert!(got(base, &format!("{v1}index.html")).await.1.contains("one"), "to another version from there");
        // The address the chat's app gave of v1 is no other than the run's but for what it was.
        assert!(got(base, &v1.replacen("/run/", "/solo/", 1)).await.0 == 200);
        let key = v2.trim_end_matches('/').rsplit('/').next().unwrap();
        for forged in [v2.replace(key, &"0".repeat(32)), v2.replace("/2/", "/1/"), v2.replace(&c.id, "rnowhere")] {
            assert_eq!(got(base, &forged).await.0, 404, "{forged}");
        }
    }

    // A comment from the page that was open all along, and one from another device.
    let frame = super::artifacts::Frame::open(&h.app, &v2).await;
    let said = json!({ "do": "start", "text": "从手机上写的", "send": true });
    let there = browser.post(format!("{elsewhere}{v2}.comments")).header("origin", &elsewhere);
    let there = there.header("x-janus-frame", &frame.key).json(&said).send().await.unwrap();
    assert!(!there.status().is_success());
    frame.does(json!({ "do": "start", "text": "合计再核一遍", "send": true })).await;
    let heard = |e: &[Event], text: &str| {
        e.iter()
            .any(|e| e.kind.as_str() == "user.message" && e.data.as_ref().is_some_and(|d| d.to_string().contains(text)))
    };
    wait_until(&h.app, &c.id, "the comment to the lead", |e| heard(e, "合计再核一遍")).await;
    assert!(!heard(&events(&h.app, &c.id), "从手机上写的"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What comes for the chat while others are brought into it finds a goal run: asked again and sent
/// again there, it is refused with that, and the run has what the chat had.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_becoming_a_run_refuses_what_comes_meanwhile() {
    let h = harness("crew-meanwhile", &[("lead", false), ("m1", true)], json!({}));
    let (project, _) = ledger(&h);
    let id = talked(&h, "lead", &project).await;
    // Its session is closed: a message would open it again.
    janus_solos::testkit::restart(&h.app.solos, &id).await;
    let turn = h.app.solos.registry.revival(&id).await;
    let asked = |body: Value| {
        let (app, path) = (h.app.clone(), format!("/api/solos/{id}/actions"));
        tokio::spawn(async move { post(&app, &path, body).await })
    };
    // One after another they wait for the chat.
    let mut waiting = vec![];
    for body in [
        json!({ "type": "crew", "team": pair("lead") }),
        json!({ "type": "crew", "team": pair("lead") }),
        json!({ "type": "message", "member": "lead", "text": "还有一件事" }),
    ] {
        waiting.push(asked(body));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop(turn);
    let mut said = vec![];
    for answer in waiting {
        said.push(answer.await.unwrap());
    }
    // Either of the two may get there first on a busy machine; the message finds a run in any case.
    let refused = |(status, why): &(_, Value)| *status == 409 && why.to_string().contains("已经是任务了");
    assert_eq!(said[..2].iter().filter(|s| s.0 == 200).count(), 1, "{said:?}");
    assert!(said[..2].iter().filter(|s| refused(s)).count() == 1 && refused(&said[2]), "{said:?}");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().kind, RecordKind::Goal);
    let evs = events(&h.app, &id);
    assert_eq!(count(&evs, "run.crew"), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Refused, the chat stays as it was, its session open: a temporary chat, one nothing was said in,
/// a team with no one but the lead or a lead who cannot. A goal run already gets another team, not
/// another lead.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_cannot_take_others_stays_a_chat() {
    let h = harness("crew-refused", &[("lead", false), ("m1", true)], json!({}));
    let (project, _) = ledger(&h);
    let temporary = talked(&h, "m1", "").await;
    let empty = post_ok(&h, "/api/start", json!({ "project": project, "who": { "employee": "m1" } })).await;
    let empty = empty["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &empty, "its session", |e| has(e, "session.controls")).await;
    let chat = talked(&h, "m1", &project).await;
    let alone = json!({ "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }] });
    for (id, team, why) in [
        (&temporary, pair("lead"), "先放进项目"),
        (&empty, pair("lead"), "先说说要做什么"),
        (&chat, alone, "至少还需要一名成员"),
        (&chat, pair("m1"), "可以担任负责人"),
    ] {
        let (status, said) = bring_in(&h, id, team).await;
        assert_eq!(status, 400, "{said}");
        assert!(said.to_string().contains(why), "{why}: {said}");
        assert!(h.app.solos.solo(id).is_some(), "still open: {why}");
        assert_eq!(h.app.k.db.record(id).unwrap().unwrap().kind, RecordKind::Solo(SoloKind::Chat));
    }
    let run = new_run(&h.app, "一件事").await;
    wait_live(&h.app, &run).await;
    let crew = |team: Value| {
        let (app, path) = (h.app.clone(), format!("/api/runs/{run}/actions"));
        async move { post(&app, &path, json!({ "type": "crew", "team": team })).await }
    };
    let (status, said) = crew(json!({ "lead": { "employee": "m1" }, "seats": pair("m1")["seats"] })).await;
    assert!(status == 400 && said.to_string().contains("负责人还是「lead」"), "{status} {said}");
    let more =
        json!({ "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1", "clones": 2 }] });
    assert_eq!(crew(more).await, (200, json!({ "ok": true, "owner": "run" })));
    let view = h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let view = serde_json::to_string(&view).unwrap();
    assert!(view.contains("队伍改了") && view.contains("负责人会把新人排进来"), "{view}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
