use super::*;
use janus_model::record::LogOwner;

/// The agent is told whose page the person writes on, and which version is the newest when it is not the one.
#[test]
fn the_message_says_whose_page_it_is() {
    let by = |who: Actor| ev(EventKind::ArtifactPublished, who, "").into_event("r1", LogOwner::Run);
    let whose = |who, title, version, l| whose_page(&by(who), title, "a0123456789abcdef", version, 3, l);
    let mine = whose(Actor::Lead, "季度报告", 3, Lang::Zh);
    assert_eq!(mine, "你发布的 Artifact「季度报告」（a0123456789abcdef v3）的页面上");
    let older = whose(Actor::Lead, "Plan", 2, Lang::En);
    assert_eq!(older, "the page of the artifact you published, \"Plan\" (a0123456789abcdef v2; the newest is v3)");
    let listed = whose(Actor::Janus, "没解决的问题", 3, Lang::Zh);
    assert_eq!(listed, " Janus 列的「没解决的问题」（a0123456789abcdef v3）上", "not the lead's own page");
}

/// An answer names its comment by number and nothing else; what it does not know is not passed over.
#[test]
fn answers_are_read_strictly() {
    let given = |replies: Value| answers(&json!({ "replies": replies }), Lang::Zh);
    let ok = given(json!([{ "thread": 3, "text": "改好了", "resolved": true }, { "thread": 4, "text": "为什么？" }]));
    assert_eq!(ok.unwrap().iter().map(|a| (a.thread, a.resolved)).collect::<Vec<_>>(), [(3, true), (4, false)]);
    for wrong in
        [json!([{ "comment": 3, "text": "x" }]), json!([{ "thread": 3, "text": "x", "resolve": true }]), json!("好")]
    {
        assert!(given(wrong.clone()).is_err(), "{wrong}");
    }
    assert!(answers(&json!({}), Lang::Zh).unwrap().is_empty());
}

/// Each file of a publish is given one way: whole, or as the passages to replace, each with what it
/// replaces and what takes its place. `edits` beside `text`, or not a list, is not passed over.
#[test]
fn a_file_is_given_whole_or_as_edits() {
    let work = janus_base::testkit::scratch::dir("artifacts_given_as_edits");
    let given = |f: Value| new_files(&json!({ "files": [f] }), &work, Lang::En);
    let edit = json!([{ "old_text": "a", "new_text": "" }]);
    let files = given(json!({ "path": "x.css", "edits": edit })).unwrap();
    assert!(matches!(&files[0].content, Content::Edits(e) if e.len() == 1 && e[0].old == "a" && e[0].new.is_empty()));
    for (f, why) in [
        (json!({ "path": "x.css", "text": "b", "edits": edit }), "one of text, base64, from and edits"),
        (json!({ "path": "x.css", "text": "b", "edits": "a" }), "one of text, base64, from and edits"),
        (json!({ "path": "x.css" }), "one of text, base64, from and edits"),
        (json!({ "path": "x.css", "edits": [] }), "at least one replacement"),
        (json!({ "path": "x.css", "edits": [edit[0], { "old_text": "b" }] }), "Replacement 2 in x.css needs"),
    ] {
        let refused = given(f.clone()).err().unwrap();
        assert!(refused.contains(why), "{f}: {refused}");
    }
    for files in [json!({ "path": "x.css", "edits": edit }), json!("[]")] {
        let refused = new_files(&json!({ "files": files }), &work, Lang::En).err().unwrap();
        assert_eq!(refused, "files must be an array");
    }
}

/// A file is read from a line on, as many lines as asked, saying where to go on.
#[test]
fn a_file_is_read_in_parts() {
    let text = "a\nb\nc\nd";
    assert_eq!(lines_from(text, "x.txt", 1, None, Lang::En), "x.txt, lines 1–4 of 4:\na\nb\nc\nd");
    assert_eq!(
        lines_from(text, "x.txt", 2, Some(2), Lang::En),
        "x.txt, lines 2–3 of 4:\nb\nc\n\n… 1 more lines: give offset 4 to go on."
    );
    assert_eq!(
        lines_from(text, "x.txt", 9, Some(5), Lang::En),
        "x.txt, lines 4–4 of 4:\nd",
        "past the end: the last line"
    );
    assert_eq!(lines_from("", "x.txt", 1, None, Lang::Zh), "x.txt 是空的。");
}

/// Files read from the working directory count toward a version's limits as they are read: past
/// 64 MiB the publish is refused before the files after are read.
#[test]
fn reading_from_the_working_directory_stops_past_the_limits() {
    let work = janus_base::testkit::scratch::dir("artifacts_from_limits");
    for i in 0..5 {
        let f = std::fs::File::create(work.join(format!("{i}.bin"))).unwrap();
        f.set_len(store::MAX_FILE_BYTES as u64).unwrap();
    }
    std::fs::write(work.join("unread.bin"), "x").unwrap();
    let mut files: Vec<Value> =
        (0..5).map(|i| json!({ "path": format!("{i}.bin"), "from": format!("{i}.bin") })).collect();
    files.push(json!({ "path": "unread.bin", "from": ".env" }));
    let refused = new_files(&json!({ "files": files }), &work, Lang::En).err().unwrap();
    assert!(refused.contains("add up to over 64 MiB"), "stopped at the fifth file, before the sixth: {refused}");
    let many: Vec<Value> = (0..=store::MAX_FILES).map(|i| json!({ "path": format!("{i}.txt"), "text": "" })).collect();
    let refused = new_files(&json!({ "files": many }), &work, Lang::En).err().unwrap();
    assert!(refused.contains("at most 255 files"), "{refused}");
}
