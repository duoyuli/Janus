use super::*;

fn page(html: &str) -> Vec<NewFile> {
    vec![NewFile { path: ENTRY.into(), bytes: html.as_bytes().to_vec() }]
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
    let root = crate::base::scratch::dir("artifacts_versions");
    let mut files = page("<h1>one</h1>");
    files.push(NewFile { path: "css/site.css".into(), bytes: b"h1{}".to_vec() });
    files.push(NewFile { path: "data.json".into(), bytes: b"[]".to_vec() });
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
    let css = vec![NewFile { path: "css/site.css".into(), bytes: b"h1{color:red}".to_vec() }];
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
    let root = crate::base::scratch::dir("artifacts_base");
    let v1 = ok(publish(&root, new("t", page("one")), Lang::En));
    let mut unsaid = next(&v1.artifact, 1, page("two"));
    unsaid.base = None;
    assert!(refused(publish(&root, unsaid, Lang::En)).contains("base_version"));
    ok(publish(&root, next(&v1.artifact, 1, page("two")), Lang::En));
    let stale = refused(publish(&root, next(&v1.artifact, 1, page("three")), Lang::En));
    assert!(stale.contains("v2") && stale.contains("read_artifact"), "{stale}");
    assert_eq!(versions(&root, &v1.artifact).len(), 2, "the stale one was not stored");
}

/// Without a title the page's `<title>` names it; without either it is refused.
#[test]
fn the_title_comes_from_the_page() {
    let root = crate::base::scratch::dir("artifacts_title");
    let html = "<html><head><TITLE>\n  Q4 &amp; Q1\n</TITLE></head></html>";
    assert_eq!(ok(publish(&root, new("", page(html)), Lang::En)).title, "Q4 & Q1");
    assert!(refused(publish(&root, new(" ", page("<h1>x</h1>")), Lang::En)).contains("title"));
    assert_eq!(page_title("<title></title>"), None);
}

/// What a publish must have and must not have: a title, `index.html`, plain relative paths, each
/// file once, removals of files the version before has, and an artifact that exists.
#[test]
fn a_publish_is_checked_before_anything_is_stored() {
    let root = crate::base::scratch::dir("artifacts_checks");
    let no_page = vec![NewFile { path: "page.html".into(), bytes: vec![] }];
    assert!(refused(publish(&root, new("t", no_page), Lang::En)).contains("index.html"));
    for bad in ["../x.html", "/etc/passwd", "a/../../x", ".hidden", "a//b", "a\\b", ""] {
        let mut files = page("x");
        files.push(NewFile { path: bad.into(), bytes: vec![] });
        assert!(refused(publish(&root, new("t", files), Lang::En)).contains("not allowed"), "{bad}");
    }
    let mut twice = page("x");
    twice.push(NewFile { path: "INDEX.html".into(), bytes: vec![] });
    assert!(refused(publish(&root, new("t", twice), Lang::En)).contains("twice"));
    let big = vec![NewFile { path: ENTRY.into(), bytes: vec![0; MAX_FILE_BYTES + 1] }];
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
    let root = crate::base::scratch::dir("artifacts_reads");
    let v = ok(publish(&root, new("t", page("x")), Lang::Zh));
    let dir = root.join(&v.artifact).join("v1");
    std::fs::write(root.join("secret.txt"), "s").unwrap();
    std::os::unix::fs::symlink(root.join("secret.txt"), dir.join("link.txt")).unwrap();
    assert!(file(&root, &v.artifact, 1, "index.html").is_some());
    for bad in ["../../secret.txt", "link.txt", RECORD, "", "nope.html"] {
        assert!(file(&root, &v.artifact, 1, bad).is_none(), "{bad}");
    }
    assert!(file(&root, &v.artifact, 2, "index.html").is_none());
    assert!(file(&root, "../a", 1, "index.html").is_none());
    assert!(versions(&root, "..").is_empty());
}
