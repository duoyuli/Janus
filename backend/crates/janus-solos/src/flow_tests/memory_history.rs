//! The versions of a memory, and putting one back.

use super::*;
use crate::memory::store::{ChangeBy, MemoryChange};
use crate::testkit::write_memory;
use janus_base::lang::Lang;

#[tokio::test(flavor = "multi_thread")]
async fn a_memory_keeps_its_versions_and_one_can_be_put_back() {
    let h = harness("memory-versions", &[("lead", false)], json!({}));
    write_memory(&h.solos.k.db, "ws", "m-a", "测试命令");
    h.solos.memories.edit_memory("m-a", &json!({ "body": "第二版" })).unwrap();
    h.solos.memories.edit_memory("m-a", &json!({ "body": "第三版" })).unwrap();
    let history = h.solos.memories.memory_history("m-a", Lang::Zh).unwrap().unwrap();
    assert_eq!(history["current"]["body"], "第三版");
    let versions = history["versions"].as_array().unwrap();
    assert_eq!(versions.iter().map(|v| v["body"].as_str().unwrap()).collect::<Vec<_>>(), ["第二版", "正文"]);
    assert!(
        versions[1]["ended"].as_str().unwrap().ends_with(" 你改写") && versions[1]["source"] == "负责人 · 已删除的任务"
    );

    // The first version comes back with who wrote it; the one it replaces is kept.
    let first = versions[1]["seq"].as_i64().unwrap();
    let back = h.solos.memories.restore_memory("m-a", Some(first)).unwrap().unwrap();
    assert_eq!((back.body.as_str(), back.who.as_str()), ("正文", "lead"));
    let history = h.solos.memories.memory_history("m-a", Lang::Zh).unwrap().unwrap();
    assert_eq!(history["versions"][0]["body"], "第三版");
    assert!(history["versions"][0]["ended"].as_str().unwrap().ends_with("你恢复了更早的版本"));
    assert!(h.solos.memories.restore_memory("m-a", None).is_err(), "a memory still there is not brought back");
    assert!(h.solos.memories.restore_memory("m-a", Some(9999)).unwrap().is_none());

    // A memory a consolidation took out comes back; one taken out long ago is gone for good.
    write_memory(&h.solos.k.db, "ws", "m-b", "过时的记忆");
    let out =
        ChangeBy {
            change: MemoryChange::Removed, changed_in: Some("r-consolidation"), reason: "过时", into_id: None
        };
    h.solos.k.db.take_out_memory("m-b", &out, now_ms()).unwrap();
    assert_eq!(h.solos.memories("ws", Lang::Zh).unwrap()["takenOut"][0]["id"], "m-b");
    assert!(h.solos.memories.memory_history("m-b", Lang::Zh).unwrap().unwrap()["current"].is_null());
    assert_eq!(h.solos.memories.restore_memory("m-b", None).unwrap().unwrap().title, "过时的记忆");
    assert!(h.solos.memories("ws", Lang::Zh).unwrap()["takenOut"].as_array().unwrap().is_empty());
    h.solos.k.db.take_out_memory("m-b", &out, now_ms() - 31 * 24 * 3600 * 1000).unwrap();
    assert_eq!(h.solos.k.db.purge_taken_out_memories(now_ms() - 30 * 24 * 3600 * 1000).unwrap(), 2);
    assert!(h.solos.memories.memory_history("m-b", Lang::Zh).unwrap().is_none());

    // What the person deletes goes with its versions; only its title waits for the consolidation.
    assert!(h.solos.memories.delete_memory("m-a").unwrap());
    assert!(h.solos.memories.memory_history("m-a", Lang::Zh).unwrap().is_none());
    assert!(h.solos.memories.restore_memory("m-a", Some(first)).unwrap().is_none());
    assert_eq!(h.solos.k.db.user_deleted_memories("ws").unwrap(), ["测试命令"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
