use super::*;
use janus_model::record::LogOwner;

fn comments(v: Value) -> Vec<PageComment> {
    serde_json::from_value(v).unwrap()
}

/// A batch from a page is one message: what came, each comment with where it is on the page, a
/// comment on the whole page, and each form with what was filled in as JSON, in the order it was filled in.
#[test]
fn the_comments_are_one_message_saying_where_each_is() {
    let batch = comments(json!([
        { "kind": "comment", "text": " 标题再大一点 ", "anchor": { "selector": "h1#t", "quote": "季度报告 v1", "html": "<h1 id=\"t\">季度报告 v1</h1>" } },
        { "kind": "comment", "text": "配色太暗" },
        { "kind": "form", "label": "报名", "data": { "name": "张三", "days": ["一", "三"] } }
    ]));
    let by = |who: Actor| ev(EventKind::ArtifactPublished, who, "").into_event("r1", LogOwner::Run);
    let whose = whose_page(&by(Actor::Lead), "季度报告", "a0123456789abcdef", 1, 1, Lang::Zh);
    let said = comments_message(&whose, &batch, Lang::Zh);
    assert_eq!(
        said,
        "用户在你发布的 Artifact「季度报告」（a0123456789abcdef v1）的页面上发来 2 条评论和 1 份表单：\n\n\
         评论 1 · 在 `h1#t` 上，选中了「季度报告 v1」\n元素：`<h1 id=\"t\">季度报告 v1</h1>`\n标题再大一点\n\n\
         评论 2 · 整个页面\n配色太暗\n\n\
         表单「报名」\n```json\n{\n  \"name\": \"张三\",\n  \"days\": [\n    \"一\",\n    \"三\"\n  ]\n}\n```"
    );
    let form = comments(json!([{ "kind": "form", "data": { "pick": "B" } }]));
    let whose = whose_page(&by(Actor::Lead), "Plan", "a0123456789abcdef", 2, 3, Lang::En);
    let said = comments_message(&whose, &form, Lang::En);
    assert!(
        said.starts_with("The person sent 1 form(s) from the page of the artifact you published, \"Plan\""),
        "{said}"
    );
    assert!(said.contains("\n\nForm\n```json"), "{said}");
    let whose = whose_page(&by(Actor::Janus), "没解决的问题", "a0123456789abcdef", 1, 1, Lang::Zh);
    assert_eq!(whose, " Janus 列的「没解决的问题」（a0123456789abcdef v1）上", "not the lead's own page");
}

/// What a batch may not be: empty, too many, an empty or too long comment, a form too big.
#[test]
fn a_batch_is_checked() {
    assert!(comments_refused(&[]).is_some());
    assert!(comments_refused(&comments(json!([{ "kind": "comment", "text": " " }]))).is_some());
    let long = "字".repeat(MAX_COMMENT_CHARS + 1);
    assert!(comments_refused(&comments(json!([{ "kind": "comment", "text": long }]))).is_some());
    let big = "x".repeat(MAX_FORM_BYTES);
    assert!(comments_refused(&comments(json!([{ "kind": "form", "data": { "v": big } }]))).is_some());
    let many: Vec<Value> = (0..=MAX_COMMENTS).map(|_| json!({ "kind": "comment", "text": "x" })).collect();
    assert!(comments_refused(&comments(Value::Array(many))).is_some());
    assert!(
        comments_refused(&comments(json!([{ "kind": "form", "data": {} }, { "kind": "comment", "text": "x" }])))
            .is_none()
    );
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
