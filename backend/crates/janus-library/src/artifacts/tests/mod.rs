mod comments;
mod looks;

use super::*;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use serde_json::Value;

fn page(html: &str) -> Vec<NewFile> {
    vec![NewFile::whole(ENTRY, html)]
}

/// A new artifact titled `title` with `files`.
fn new(title: &str, files: Vec<NewFile>) -> Publish<'_> {
    Publish { artifact: None, base: None, title, description: "", files, remove: vec![] }
}

/// A new version of `artifact` built on `base`.
fn next<'a>(artifact: &'a str, base: u32, files: Vec<NewFile>) -> Publish<'a> {
    Publish { artifact: Some(artifact), base: Some(base), title: "", description: "", files, remove: vec![] }
}

fn ok(r: Result<std::result::Result<Version, String>>) -> Version {
    r.unwrap().unwrap()
}

fn refused(r: Result<std::result::Result<Version, String>>) -> String {
    r.unwrap().unwrap_err()
}

fn read(root: &Path, v: &Version, path: &str) -> Option<String> {
    file(root, &v.artifact, v.version, path).map(|f| std::fs::read_to_string(f).unwrap())
}

/// A new artifact starts at v1 with an id Janus made; a new version keeps the files it does not
/// give, drops those it removes, keeps the title when it gives none, and each version keeps its
/// own files and record.
#[test]
fn versions_are_kept_one_after_another() {
    let root = janus_base::testkit::scratch::dir("artifacts_versions");
    let mut files = page("<h1>one</h1>");
    files.push(NewFile::whole("css/site.css", b"h1{}"));
    files.push(NewFile::whole("data.json", b"[]"));
    let first = ok(publish(&root, new(" Report ", files), Lang::Zh));
    assert!(is_id(&first.artifact), "{}", first.artifact);
    assert_eq!((first.version, first.title.as_str(), first.files.len(), first.size), (1, "Report", 3, 18));

    let mut changed = next(&first.artifact, 1, page("<h1>two</h1>"));
    changed.description = "now with a chart";
    changed.remove = vec!["data.json".into()];
    let second = ok(publish(&root, changed, Lang::Zh));
    assert_eq!(
        (second.artifact.as_str(), second.version, second.title.as_str()),
        (first.artifact.as_str(), 2, "Report")
    );
    assert_eq!(read(&root, &second, ENTRY).as_deref(), Some("<h1>two</h1>"));
    assert_eq!(read(&root, &second, "css/site.css").as_deref(), Some("h1{}"), "kept from v1");
    assert_eq!(read(&root, &second, "data.json"), None, "removed");
    let css = vec![NewFile::whole("css/site.css", b"h1{color:red}")];
    let third = ok(publish(&root, next(&first.artifact, 2, css), Lang::Zh));
    assert_eq!(read(&root, &third, ENTRY).as_deref(), Some("<h1>two</h1>"), "the page kept from v2");

    let all = versions(&root, &first.artifact);
    assert_eq!(all.iter().map(|v| v.version).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(all[1].description, "now with a chart");
    assert_eq!(read(&root, &first, ENTRY).as_deref(), Some("<h1>one</h1>"), "v1 as it was");
    assert_eq!(read(&root, &first, "data.json").as_deref(), Some("[]"));
    assert_eq!(latest(&root).iter().map(|v| v.version).collect::<Vec<_>>(), [3]);
    // Nothing is left half-written beside the versions.
    let left: Vec<_> =
        std::fs::read_dir(root.join(&first.artifact)).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 3, "{left:?}");
}

/// A new version is built on the newest: without saying which version it built on, or built on
/// one that is no longer the newest, nothing is published.
#[test]
fn a_new_version_must_be_built_on_the_newest() {
    let root = janus_base::testkit::scratch::dir("artifacts_base");
    let v1 = ok(publish(&root, new("t", page("one")), Lang::En));
    let mut unsaid = next(&v1.artifact, 1, page("two"));
    unsaid.base = None;
    assert!(refused(publish(&root, unsaid, Lang::En)).contains("base_version"));
    ok(publish(&root, next(&v1.artifact, 1, page("two")), Lang::En));
    let stale = refused(publish(&root, next(&v1.artifact, 1, page("three")), Lang::En));
    assert!(stale.contains("v2") && stale.contains("read_artifact"), "{stale}");
    assert_eq!(versions(&root, &v1.artifact).len(), 2, "the stale one was not stored");
}

/// A new version with nothing changed is refused, the files given or not; a new title or
/// description alone is a change.
#[test]
fn a_new_version_must_change_something() {
    let root = janus_base::testkit::scratch::dir("artifacts_unchanged");
    let v1 = ok(publish(&root, new("t", page("one")), Lang::En));
    for files in [vec![], page("one")] {
        let same = refused(publish(&root, next(&v1.artifact, 1, files), Lang::En));
        assert!(same.contains("the same as v1"), "{same}");
    }
    assert_eq!(versions(&root, &v1.artifact).len(), 1, "nothing was stored");
    let mut described = next(&v1.artifact, 1, vec![]);
    described.description = "what it shows";
    ok(publish(&root, described, Lang::En));
    let mut renamed = next(&v1.artifact, 2, vec![]);
    renamed.title = "u";
    assert_eq!(ok(publish(&root, renamed, Lang::En)).version, 3);
}

/// Without a title the page's `<title>` names it; without either it is refused.
#[test]
fn the_title_comes_from_the_page() {
    let root = janus_base::testkit::scratch::dir("artifacts_title");
    let html = "<html><head><TITLE>\n  Q4 &amp; Q1\n</TITLE></head></html>";
    assert_eq!(ok(publish(&root, new("", page(html)), Lang::En)).title, "Q4 & Q1");
    assert!(refused(publish(&root, new(" ", page("<h1>x</h1>")), Lang::En)).contains("title"));
    assert_eq!(page_title("<title></title>"), None);
}

/// What a publish must have and must not have: a title, `index.html`, plain relative paths, each
/// file once, removals of files the version before has, and an artifact that exists.
#[test]
fn a_publish_is_checked_before_anything_is_stored() {
    let root = janus_base::testkit::scratch::dir("artifacts_checks");
    let no_page = vec![NewFile::whole("page.html", "")];
    assert!(refused(publish(&root, new("t", no_page), Lang::En)).contains("index.html"));
    for bad in ["../x.html", "/etc/passwd", "a/../../x", ".hidden", "a//b", "a\\b", ""] {
        let mut files = page("x");
        files.push(NewFile::whole(bad, ""));
        assert!(refused(publish(&root, new("t", files), Lang::En)).contains("not allowed"), "{bad}");
    }
    let mut twice = page("x");
    twice.push(NewFile::whole("INDEX.html", ""));
    assert!(refused(publish(&root, new("t", twice), Lang::En)).contains("twice"));
    let big = vec![NewFile::whole(ENTRY, vec![0; MAX_FILE_BYTES + 1])];
    assert!(refused(publish(&root, new("t", big), Lang::En)).contains("MiB"));
    for missing in ["a0000000000000000", "../../etc", "x"] {
        assert!(refused(publish(&root, next(missing, 1, page("x")), Lang::En)).contains("no artifact"), "{missing}");
    }
    let mut removing = new("t", page("x"));
    removing.remove = vec!["x.css".into()];
    assert!(refused(publish(&root, removing, Lang::En)).contains("remove"), "a new artifact has nothing to remove");
    assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none(), "nothing was stored");

    let v1 = ok(publish(&root, new("t", page("x")), Lang::En));
    let mut gone = next(&v1.artifact, 1, vec![]);
    gone.remove = vec![ENTRY.into()];
    assert!(refused(publish(&root, gone, Lang::En)).contains("index.html"), "the page cannot be removed");
    let mut both = next(&v1.artifact, 1, page("y"));
    both.remove = vec![ENTRY.into()];
    assert!(refused(publish(&root, both, Lang::En)).contains("remove"), "nor given and removed at once");
}

/// A file is read only from inside its version's folder: no climbing out, no link that leads out,
/// no record, no id Janus did not make.
#[test]
fn a_file_is_read_only_from_its_version() {
    let root = janus_base::testkit::scratch::dir("artifacts_reads");
    let v = ok(publish(&root, new("t", page("x")), Lang::Zh));
    let dir = root.join(&v.artifact).join("v1");
    std::fs::write(root.join("secret.txt"), "s").unwrap();
    janus_base::sys::link(root.join("secret.txt"), dir.join("link.txt")).unwrap();
    assert!(file(&root, &v.artifact, 1, "index.html").is_some());
    for bad in ["../../secret.txt", "link.txt", RECORD, "", "nope.html"] {
        assert!(file(&root, &v.artifact, 1, bad).is_none(), "{bad}");
    }
    assert!(file(&root, &v.artifact, 2, "index.html").is_none());
    assert!(file(&root, "../a", 1, "index.html").is_none());
    assert!(versions(&root, "..").is_empty());
}

/// A new artifact whose page is the file `from` in `workdir`, as `publish_artifact` with
/// `files: [{ "path": "index.html", "from": … }]` stores it.
fn publish_from(root: &Path, workdir: &Path, from: &str) -> std::result::Result<Version, String> {
    let bytes = source(workdir, from, Lang::En)?;
    publish(root, new("t", vec![NewFile::whole(ENTRY, bytes)]), Lang::En).unwrap()
}

/// A file is read from the working directory by its path from there, by an absolute path inside
/// it (as given, or with links resolved), and through a link that stays inside, as its bytes.
#[test]
fn a_file_is_read_from_the_working_directory() {
    let base = janus_base::testkit::scratch::dir("artifacts_source");
    let (work, root) = (base.join("work"), base.join("artifacts"));
    std::fs::create_dir_all(work.join("report")).unwrap();
    std::fs::write(work.join("report/index.html"), "<title>r</title>").unwrap();
    let png = [0x89, b'P', b'N', b'G', 0, 0xff];
    std::fs::write(work.join("chart.png"), png).unwrap();
    janus_base::sys::link(work.join("report/index.html"), work.join("latest.html")).unwrap();
    let real = work.real_path().unwrap();
    for from in [
        "report/index.html",
        " ./report/index.html ",
        &work.join("report/index.html").written(),
        &real.join("report/index.html").written(),
        "latest.html",
    ] {
        assert_eq!(source(&work, from, Lang::En).as_deref(), Ok(&b"<title>r</title>"[..]), "{from}");
    }
    assert_eq!(source(&work, "chart.png", Lang::En).unwrap(), png, "as bytes");
    let v = publish_from(&root, &work, "report/index.html").unwrap();
    assert_eq!(read(&root, &v, ENTRY).as_deref(), Some("<title>r</title>"));
}

/// Nothing outside the working directory, hidden, not a plain file or over the limit is read, and
/// a publish with it stores nothing: `..`, an absolute path outside, a link that leads out or to
/// something hidden, `.env`, `.git/config`, a hard link, a folder, a missing file and one over
/// 16 MiB.
#[test]
fn only_plain_files_inside_the_working_directory_are_read() {
    let base = janus_base::testkit::scratch::dir("artifacts_source_refused");
    let (work, root) = (base.join("work"), base.join("artifacts"));
    std::fs::create_dir_all(work.join(".git")).unwrap();
    std::fs::create_dir_all(work.join("report")).unwrap();
    std::fs::write(work.join(".git/config"), "[remote]").unwrap();
    std::fs::write(work.join(".env"), "KEY=1").unwrap();
    std::fs::write(base.join("outside.txt"), "out").unwrap();
    janus_base::sys::link(base.join("outside.txt"), work.join("out.txt")).unwrap();
    janus_base::sys::link(work.join(".env"), work.join("env.txt")).unwrap();
    janus_base::sys::link(&base, work.join("up")).unwrap();
    // A hard link looks like a plain file inside; it may be another name of a file outside.
    std::fs::hard_link(base.join("outside.txt"), work.join("linked.txt")).unwrap();
    let big = std::fs::File::create(work.join("big.html")).unwrap();
    big.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
    let outside = base.join("outside.txt").written();
    let cases = [
        ("../outside.txt", "not allowed"),
        ("report/../../outside.txt", "not allowed"),
        (outside.as_str(), "not allowed"),
        ("/etc/hosts", "not allowed"),
        (".env", "not allowed"),
        (".git/config", "not allowed"),
        ("report/./.env", "not allowed"),
        ("", "not allowed"),
        (".", "not allowed"),
        ("out.txt", "outside the working directory"),
        ("env.txt", "somewhere hidden"),
        ("up/outside.txt", "outside the working directory"),
        ("report", "not a plain file"),
        ("missing.html", "There is no"),
        ("big.html", "over 16 MiB"),
        ("linked.txt", "more than one name"),
    ];
    for (from, why) in cases {
        let refused = publish_from(&root, &work, from).unwrap_err();
        assert!(refused.contains(why), "{from}: {refused}");
    }
    assert!(!root.exists(), "nothing was stored");
    let gone = base.join("gone");
    assert!(source(&gone, "x.html", Lang::En).unwrap_err().contains("no working directory"));
}

/// The passages to replace in a file, as (old, new) pairs.
fn edits(path: &str, of: &[(&str, &str)]) -> NewFile {
    let of = of.iter().map(|(old, new)| Edit { old: (*old).into(), new: (*new).into() }).collect();
    NewFile { path: path.into(), content: Content::Edits(of) }
}

/// A new version may replace passages of the one before, in turn, in some files while others are
/// given whole; the rest are kept. A passage that is empty, missing or there more than once
/// publishes nothing and says which it was; so do edits of a file the version does not have, that
/// is not text, or that is given whole too, and edits with no version before.
#[test]
fn edits_are_made_on_the_version_before() {
    let root = janus_base::testkit::scratch::dir("artifacts_edits");
    let mut files = page("<title>t</title><h1>Q4</h1><p>one</p><p>one</p>");
    files.push(NewFile::whole("site.css", "h1{}"));
    files.push(NewFile::whole("dot.png", [0xff, 0xfe]));
    let id = ok(publish(&root, new("t", files), Lang::En)).artifact;
    let two = vec![
        edits(ENTRY, &[("<h1>Q4</h1>", "<h1>Q1</h1>"), ("Q1", "Q2"), ("<title>t</title>", "")]),
        NewFile::whole("site.css", "h1{color:red}"),
    ];
    let second = ok(publish(&root, next(&id, 1, two), Lang::En));
    assert_eq!(read(&root, &second, ENTRY).as_deref(), Some("<h1>Q2</h1><p>one</p><p>one</p>"), "each on the last");
    assert_eq!(read(&root, &second, "site.css").as_deref(), Some("h1{color:red}"));
    assert_eq!(second.files.len(), 3, "the image is kept");

    let cases = [
        (vec![edits(ENTRY, &[("Q2", "Q3"), ("", "x")])], "replacement 2 in index.html is empty"),
        (vec![edits(ENTRY, &[("Q2", "Q3"), ("Q9", "x")])], "replacement 2 is not in index.html"),
        (vec![edits(ENTRY, &[("<p>one</p>", "")])], "replacement 1 occurs 2 times in index.html"),
        (vec![edits("none.css", &[("a", "b")])], "has no file none.css"),
        (vec![edits("dot.png", &[("a", "b")])], "not a text file"),
        (vec![NewFile::whole(ENTRY, "<p>"), edits(ENTRY, &[("Q2", "Q3")])], "given twice"),
        (vec![edits(ENTRY, &[("Q2", "Q3")]), edits(ENTRY, &[("Q3", "Q4")])], "given twice"),
    ];
    for (files, why) in cases {
        let said = refused(publish(&root, next(&id, 2, files), Lang::En));
        assert!(said.contains(why), "{why}: {said}");
    }
    let said = refused(publish(&root, next(&id, 1, vec![edits(ENTRY, &[("Q4", "Q5")])]), Lang::En));
    assert!(said.contains("at v2 already"), "built on a version that is not the newest: {said}");
    let said = refused(publish(&root, new("t", vec![edits(ENTRY, &[("Q4", "Q5")])]), Lang::En));
    assert!(said.contains("no version to change"), "{said}");
    assert_eq!(versions(&root, &id).len(), 2, "nothing refused was stored");
    assert_eq!(latest(&root).len(), 1);
}
