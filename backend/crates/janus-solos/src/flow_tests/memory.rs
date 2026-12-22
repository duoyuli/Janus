//! A project memory as the person keeps it: the memories they rewrite and delete.

use super::*;
use crate::testkit::write_memory;
use janus_model::memory::{MemoryBasis, MemoryKind};

/// The person's changes: a memory they rewrite is theirs from then on; one they delete is gone.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_edits_and_deletes_memories() {
    let h = harness("memory-person", &[("lead", false)], json!({}));
    write_memory(&h.solos.k.db, "ws", "m-a", "测试命令");
    let edited =
        h.solos.memories.edit_memory("m-a", &json!({ "body": "用 just test", "kind": "howto" })).unwrap().unwrap();
    assert_eq!((edited.body.as_str(), edited.kind, edited.who.as_str()), ("用 just test", MemoryKind::HowTo, "user"));
    assert_eq!(edited.basis, MemoryBasis::Said, "the person vouches for what they wrote");
    assert_eq!(edited.title, "测试命令", "what is not sent stays");
    assert!(h.solos.memories.edit_memory("m-a", &json!({ "title": "" })).is_err());
    assert!(h.solos.memories.edit_memory("m-a", &json!({ "kind": "rumor" })).is_err());
    assert!(h.solos.memories.edit_memory("missing", &json!({})).unwrap().is_none());
    assert!(h.solos.memories.delete_memory("m-a").unwrap());
    assert!(!h.solos.memories.delete_memory("m-a").unwrap());
    assert!(h.solos.k.db.memories("ws").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}
