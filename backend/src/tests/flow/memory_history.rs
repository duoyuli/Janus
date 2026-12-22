//! What a consolidation changed, memory by memory, and undoing it; bringing back a memory a
//! consolidation took out.

use super::*;
use janus_base::lang::Lang;
use janus_solos::memory::store::MemoryDb;
use janus_solos::testkit::{remember, write_memory};

#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_is_listed_memory_by_memory_and_undone_whole() {
    let h = harness("memory-undo", &[("lead", false), ("m1", true)], json!({}));
    write_memory(&h.app.k.db, "ws", "m-a", "测试命令");
    write_memory(&h.app.k.db, "ws", "m-b", "测试命令（重复）");
    write_memory(&h.app.k.db, "ws", "m-c", "上周换了数据库");
    write_memory(&h.app.k.db, "other", "m-x", "别的项目的记忆");
    let consolidation = h.app.solos.consolidate("ws").await.unwrap();
    wait_until(&h.app, &consolidation, "the consolidation's layer", |_| {
        !layer(&h.app, &consolidation, None).is_empty()
    })
    .await;

    let mut merged = remember("测试命令（合并后）");
    merged["id"] = json!("m-a");
    let (said, err) = tool(&h.app, &consolidation, "lead", "remember", merged).await;
    assert!(!err, "{said}");
    let (said, err) =
        tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b", "reason": "重复", "into": "m-x" })).await;
    assert!(err && said.contains("没有记忆 m-x"), "never into another project's memory: {said}");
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
    let goal = h
        .app
        .runs
        .create_run(NewRun { goal: "目标".into(), project: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(matches!(h.app.solos.undo_consolidation(&goal), Err(Refused::NotFound)), "only a consolidation is undone");
    let _ = std::fs::remove_dir_all(&h.dir);
}
