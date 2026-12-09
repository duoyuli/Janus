use super::*;

fn page(html: &str) -> Vec<NewFile> {
    vec![NewFile { path: ENTRY.into(), bytes: html.as_bytes().to_vec() }]
}

fn ok(r: Result<std::result::Result<Version, String>>) -> Version {
    r.unwrap().unwrap()
}

fn refused(r: Result<std::result::Result<Version, String>>) -> String {
    r.unwrap().unwrap_err()
}

/// A new artifact starts at v1 with an id Janus made; publishing it again gives v2, and each
/// version keeps its own files and record.
#[test]
fn versions_are_kept_one_after_another() {
    let root = crate::scratch::dir("artifacts_versions");
    let mut files = page("<h1>one</h1>");
    files.push(NewFile { path: "css/site.css".into(), bytes: b"h1{}".to_vec() });
    let first = ok(publish(&root, None, " Report ", "", files, Lang::Zh));
    assert!(is_id(&first.artifact), "{}", first.artifact);
    assert_eq!((first.version, first.title.as_str(), first.files.len(), first.size), (1, "Report", 2, 16));
    let second =
        ok(publish(&root, Some(&first.artifact), "Report", "now with a chart", page("<h1>two</h1>"), Lang::Zh));
    assert_eq!((second.artifact.as_str(), second.version), (first.artifact.as_str(), 2));

    let all = versions(&root, &first.artifact);
    assert_eq!(all.iter().map(|v| v.version).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(all[1].description, "now with a chart");
    let v1 = file(&root, &first.artifact, 1, "index.html").unwrap();
    assert_eq!(std::fs::read_to_string(v1).unwrap(), "<h1>one</h1>");
    assert!(file(&root, &first.artifact, 1, "css/site.css").is_some());
    assert!(file(&root, &first.artifact, 2, "css/site.css").is_none(), "v2 was published without it");
    assert_eq!(latest(&root).iter().map(|v| v.version).collect::<Vec<_>>(), [2]);
    // Nothing is left half-written beside the versions.
    let left: Vec<_> =
        std::fs::read_dir(root.join(&first.artifact)).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

/// What a publish must have and must not have: a title, `index.html`, plain relative paths, each
/// file once, and an artifact that exists.
#[test]
fn a_publish_is_checked_before_anything_is_stored() {
    let root = crate::scratch::dir("artifacts_checks");
    assert!(refused(publish(&root, None, " ", "", page("x"), Lang::En)).contains("title"));
    let no_page = vec![NewFile { path: "page.html".into(), bytes: vec![] }];
    assert!(refused(publish(&root, None, "t", "", no_page, Lang::En)).contains("index.html"));
    for bad in ["../x.html", "/etc/passwd", "a/../../x", ".hidden", "a//b", "a\\b", ""] {
        let mut files = page("x");
        files.push(NewFile { path: bad.into(), bytes: vec![] });
        assert!(refused(publish(&root, None, "t", "", files, Lang::En)).contains("not allowed"), "{bad}");
    }
    let mut twice = page("x");
    twice.push(NewFile { path: "INDEX.html".into(), bytes: vec![] });
    assert!(refused(publish(&root, None, "t", "", twice, Lang::En)).contains("twice"));
    let big = vec![NewFile { path: ENTRY.into(), bytes: vec![0; MAX_FILE_BYTES + 1] }];
    assert!(refused(publish(&root, None, "t", "", big, Lang::En)).contains("MiB"));
    for missing in ["a0000000000000000", "../../etc", "x"] {
        assert!(
            refused(publish(&root, Some(missing), "t", "", page("x"), Lang::En)).contains("no artifact"),
            "{missing}"
        );
    }
    assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none(), "nothing was stored");
}

/// A file is read only from inside its version's folder: no climbing out, no link that leads out,
/// no record, no id Janus did not make.
#[test]
fn a_file_is_read_only_from_its_version() {
    let root = crate::scratch::dir("artifacts_reads");
    let v = ok(publish(&root, None, "t", "", page("x"), Lang::Zh));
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
