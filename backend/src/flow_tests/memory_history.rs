//! What a consolidation changed, memory by memory, and undoing it; the versions of a memory, putting one
//! back, and bringing back a memory a consolidation took out.

use super::memory::{layer, remember, write_memory};
use super::*;
use janus_base::lang::Lang;
use janus_solos::memory::store::MemoryDb;
use janus_solos::memory::store::{ChangeBy, MemoryChange};

#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_is_listed_memory_by_memory_and_undone_whole() {
    let h = harness("memory-undo", &[("lead", false), ("m1", true)], json!({}));
    write_memory(&h, "ws", "m-a", "测试命令");
    write_memory(&h, "ws", "m-b", "测试命令（重复）");
    write_memory(&h, "ws", "m-c", "上周换了数据库");
    write_memory(&h, "other", "m-x", "别的团队的记忆");
    let consolidation = h.app.solos.consolidate("ws").await.unwrap();
    wait_until(&h.app, &consolidation, "the consolidation's layer", |_| !layer(&h, &consolidation, None).is_empty())
        .await;

    let mut merged = remember("测试命令（合并后）");
    merged["id"] = json!("m-a");
    let (said, err) = tool(&h.app, &consolidation, "lead", "remember", merged).await;
    assert!(!err, "{said}");
    let (said, err) =
        tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b", "reason": "重复", "into": "m-x" })).await;
    assert!(err && said.contains("没有记忆 m-x"), "never into another team's memory: {said}");
    let (said, err) =
        tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b", "reason": "重复", "into": "m-a" })).await;
    assert!(!err, "{said}");
    let mut fixed = remember("2026-11-16 换成了 Postgres");
    fixed["id"] = json!("m-c");
    let (said, err) = tool(&h.app, &consolidation, "lead", "remember", fixed).await;
    assert!(!err, "{said}");
    let (said, err) = tool(&h.app, &consolidation, "lead", "remember", remember("整理时补上的")).await;
    assert!(!err, "{said}");
    let added = h.app.k.db.memories("ws").unwrap().into_iter().find(|m| m.title == "整理时补上的").unwrap().id;
    // A memory taken out is nobody's to read any more, until the person brings it back.
    let (said, err) = tool(&h.app, &consolidation, "lead", "recall", json!({ "id": "m-b" })).await;
    assert!(err, "{said}");
    assert!(matches!(h.app.solos.undo_consolidation(&consolidation), Err(Refused::Conflict(_))), "not while it works");

    release(&h, "consolidation-go", "合并 1 条，改正 1 条，新写 1 条");
    wait_until(&h.app, &consolidation, "it is delivered", |_| status(&h.app, &consolidation) == "delivered").await;

    // Its page lists each memory it changed, before and after.
    let view = h.app.solos.memories.consolidation_changes(&consolidation, Lang::Zh).unwrap();
    let changes = view["changes"].as_array().unwrap();
    let ids: Vec<&str> = changes.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["m-a", "m-b", "m-c", added.as_str()]);
    let (a, b, c, n) = (&changes[0], &changes[1], &changes[2], &changes[3]);
    assert_eq!((a["did"].as_str(), a["before"]["title"].as_str()), (Some("改写"), Some("测试命令")));
    assert_eq!(a["after"]["title"], "测试命令（合并后）");
    assert_eq!((b["did"].as_str(), b["reason"].as_str()), (Some("并进「测试命令（合并后）」"), Some("重复")));
    assert!(b["after"].is_null() && b["before"]["title"] == "测试命令（重复）");
    assert_eq!((c["did"].as_str(), n["did"].as_str()), (Some("改写"), Some("新写")));
    assert_eq!([&a["tone"], &b["tone"], &n["tone"]], ["blue", "red", "blue"], "a memory taken out reads red");
    assert!(n["before"].is_null() && changes.iter().all(|c| c["still"] == true));
    assert_eq!((view["canUndo"].as_bool(), view["undone"].as_str()), (Some(true), None));

    // The person changes one of them since; undoing leaves that one and names it.
    h.app.solos.memories.edit_memory("m-c", &json!({ "body": "用的是 Postgres 16" })).unwrap();
    let c = h.app.solos.memories.consolidation_changes(&consolidation, Lang::Zh).unwrap()["changes"][2].clone();
    assert_eq!((c["still"].as_bool(), c["state"].as_str()), (Some(false), Some("之后又改过，撤销时不动它")));
    let undone = h.app.solos.undo_consolidation(&consolidation).unwrap();
    assert_eq!((undone["restored"].as_u64(), undone["left"].clone()), (Some(3), json!(["2026-11-16 换成了 Postgres"])));
    let a = h.app.k.db.memory("m-a").unwrap().unwrap();
    assert_eq!((a.title.as_str(), a.body.as_str(), a.who.as_str(), a.record_id), ("测试命令", "正文", "lead", None));
    assert_eq!(h.app.k.db.memory("m-b").unwrap().unwrap().title, "测试命令（重复）");
    assert!(h.app.k.db.memory(&added).unwrap().is_none(), "what it wrote is taken out");
    assert_eq!(h.app.k.db.memory("m-c").unwrap().unwrap().body, "用的是 Postgres 16", "the person's change stays");
    let view = h.app.solos.memories.consolidation_changes(&consolidation, Lang::Zh).unwrap();
    assert_eq!(view["canUndo"], false);
    assert!(view["undone"].as_str().unwrap().starts_with("撤销了这次整理：恢复了 3 条；1 条之后又改过"), "{view}");
    assert!(view["changes"].as_array().unwrap().iter().all(|c| c["state"] == ""), "said as a whole once undone");
    assert!(matches!(h.app.solos.undo_consolidation(&consolidation), Err(Refused::Conflict(_))), "once only");
    assert!(has(&events(&h.app, &consolidation), "memory.undone"));
    assert!(matches!(h.app.solos.memories.consolidation_changes("r-missing", Lang::Zh), Err(Refused::NotFound)));
    let goal =
        h.app.runs.create_run(NewRun { goal: "目标".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    assert!(matches!(h.app.solos.undo_consolidation(&goal), Err(Refused::NotFound)), "only a consolidation is undone");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_memory_keeps_its_versions_and_one_can_be_put_back() {
    let h = harness("memory-versions", &[("lead", false)], json!({}));
    write_memory(&h, "ws", "m-a", "测试命令");
    h.app.solos.memories.edit_memory("m-a", &json!({ "body": "第二版" })).unwrap();
    h.app.solos.memories.edit_memory("m-a", &json!({ "body": "第三版" })).unwrap();
    let history = h.app.solos.memories.memory_history("m-a", Lang::Zh).unwrap().unwrap();
    assert_eq!(history["current"]["body"], "第三版");
    let versions = history["versions"].as_array().unwrap();
    assert_eq!(versions.iter().map(|v| v["body"].as_str().unwrap()).collect::<Vec<_>>(), ["第二版", "正文"]);
    assert!(
        versions[1]["ended"].as_str().unwrap().ends_with(" 你改写") && versions[1]["source"] == "负责人 · 已删除的任务"
    );

    // The first version comes back with who wrote it; the one it replaces is kept.
    let first = versions[1]["seq"].as_i64().unwrap();
    let back = h.app.solos.memories.restore_memory("m-a", Some(first)).unwrap().unwrap();
    assert_eq!((back.body.as_str(), back.who.as_str()), ("正文", "lead"));
    let history = h.app.solos.memories.memory_history("m-a", Lang::Zh).unwrap().unwrap();
    assert_eq!(history["versions"][0]["body"], "第三版");
    assert!(history["versions"][0]["ended"].as_str().unwrap().ends_with("你恢复了更早的版本"));
    assert!(h.app.solos.memories.restore_memory("m-a", None).is_err(), "a memory still there is not brought back");
    assert!(h.app.solos.memories.restore_memory("m-a", Some(9999)).unwrap().is_none());

    // A memory a consolidation took out comes back; one taken out long ago is gone for good.
    write_memory(&h, "ws", "m-b", "过时的记忆");
    let out =
        ChangeBy {
            change: MemoryChange::Removed, changed_in: Some("r-consolidation"), reason: "过时", into_id: None
        };
    h.app.k.db.take_out_memory("m-b", &out, now_ms()).unwrap();
    assert_eq!(h.app.solos.memories("ws", Lang::Zh).unwrap()["takenOut"][0]["id"], "m-b");
    assert!(h.app.solos.memories.memory_history("m-b", Lang::Zh).unwrap().unwrap()["current"].is_null());
    assert_eq!(h.app.solos.memories.restore_memory("m-b", None).unwrap().unwrap().title, "过时的记忆");
    assert!(h.app.solos.memories("ws", Lang::Zh).unwrap()["takenOut"].as_array().unwrap().is_empty());
    h.app.k.db.take_out_memory("m-b", &out, now_ms() - 31 * 24 * 3600 * 1000).unwrap();
    assert_eq!(h.app.k.db.purge_taken_out_memories(now_ms() - 30 * 24 * 3600 * 1000).unwrap(), 2);
    assert!(h.app.solos.memories.memory_history("m-b", Lang::Zh).unwrap().is_none());

    // What the person deletes goes with its versions; only its title waits for the consolidation.
    assert!(h.app.solos.memories.delete_memory("m-a").unwrap());
    assert!(h.app.solos.memories.memory_history("m-a", Lang::Zh).unwrap().is_none());
    assert!(h.app.solos.memories.restore_memory("m-a", Some(first)).unwrap().is_none());
    assert_eq!(h.app.k.db.user_deleted_memories("ws").unwrap(), ["测试命令"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
