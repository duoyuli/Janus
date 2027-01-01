use super::*;
use janus_base::testkit::scratch;
use janus_base::testkit::system::odd;

/// A folder with `files` in it, empty ones.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = scratch::dir(name).real_path().unwrap();
    for f in files {
        let path = dir.at(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    dir
}

fn linked(text: &str, dir: &Path) -> Vec<String> {
    resource_links(text, dir).iter().map(|l| l["name"].as_str().unwrap().to_string()).collect()
}

fn offered(dir: &Path, typed: &str) -> Vec<String> {
    FileIndex::default().search(dir, typed, 8).into_iter().map(|f| f.path).collect()
}

/// `@` names a file after a space, punctuation and Chinese; in an address it does not.
#[test]
fn an_at_in_an_address_is_no_file() {
    for (draft, typed) in [
        ("@", Some("")),
        ("看一下@src/ma", Some("src/ma")),
        ("（@a", Some("a")),
        ("see:@a", Some("a")),
        ("看 @a 再看 @b", Some("b")),
        ("@node_modules/@types/x", Some("node_modules/@types/x")),
        ("@\"预 算", Some("预 算")),
        ("@\"预 算.md\"", None),
        ("@\"预 算\n", None),
        ("看 @a ", None),
        ("me@src", None),
        ("a.b_@src", None),
        ("https://x.com/@me", None),
        ("看一下", None),
    ] {
        assert_eq!(typing(draft, "").map(|t| t.file).as_deref(), typed, "{draft}");
    }
    for (before, after, typed, over) in [
        ("看 @ma", " 好吗", "ma", 0),
        ("看@", "main.rs的开头", "main.rs", 7),
        ("看 @src/", "ma，好", "src/ma", 2),
        ("看 @\"预 ", "算.md\" 好", "预 算.md", "算.md\"".len()),
        ("看 @\"预 ", "算\n\"", "预 ", 0),
    ] {
        assert_eq!(typing(before, after), Some(Typing { at: before.find('@').unwrap(), file: typed.into(), over }));
    }
}

/// A mention ends where the file's name does, whatever is written right after it.
#[test]
fn a_mention_is_the_longest_file_there_is() {
    let dir = folder(
        "mention-ends",
        &["src/main.rs", "src/main.rs.bak", "预算 终稿.md", "我的 资料/第 1 章.md", "README", "说明", "a b"],
    );
    for (text, names) in [
        ("看一下@src/main.rs的开头", &["src/main.rs"][..]),
        ("看 @src/main.rs，@src/main.rs。", &["src/main.rs"]),
        ("@src/main.rs.bak @src/main.rs.", &["src/main.rs.bak", "src/main.rs"]),
        ("@src/main.rs:12 (@README)", &["src/main.rs", "README"]),
        ("@./src/main.rs", &["src/main.rs"]),
        ("@\"预算 终稿.md\"，谢谢", &["预算 终稿.md"]),
        ("@预算 终稿.md，谢谢", &["预算 终稿.md"]),
        ("@我的 资料/第 1 章.md的开头和@说明 一起", &["我的 资料/第 1 章.md", "说明"]),
        ("@a b c", &["a b"]),
        ("整理@src/ 和 @\"我的 资料/\"", &["src/", "我的 资料/"]),
        ("整理 @\"我的 资料\"", &["我的 资料/"]),
    ] {
        assert_eq!(linked(text, &dir), names, "{text}");
    }
    for none in [
        "me@README",
        "@READMEs",
        "@README_2",
        "@src/main.rsx",
        "@src/other.rs",
        "@src/.env",
        "@../src/main.rs",
        "@src 里",
        "@说明书",
        "@ README",
        "@missing.rs",
        "@\"missing 1.md\"",
        "@",
        "@\"",
    ] {
        assert!(linked(none, &dir).is_empty(), "{none}");
    }
    let real = paths::file_url(&dir.join("预算 终稿.md"));
    assert_eq!(resource_links("@预算 终稿.md", &dir)[0]["uri"], real.as_str());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing out of the folder is offered or linked: not by `..`, by a whole path, nor through a link.
#[test]
fn nothing_out_of_the_folder_is_to_be_had() {
    let dir = folder("mention-out", &["in/secret.txt", "project/a.txt", "project/sub/b.txt"]);
    let project = dir.join("project");
    {
        janus_base::sys::link(dir.join("in/secret.txt"), project.join("secret.txt")).unwrap();
        janus_base::sys::link(dir.join("in"), project.join("in")).unwrap();
        janus_base::sys::link(project.join("a.txt"), project.join("same.txt")).unwrap();
        assert_eq!(linked("@same.txt", &project), ["same.txt"], "a link to a file in the folder is one");
        assert_eq!(offered(&project, "same"), ["same.txt"]);
    }
    let whole = format!("@{}", dir.join("in/secret.txt").written());
    for out in
        ["@../in/secret.txt", "@sub/../../in/secret.txt", "@secret.txt", "@in/secret.txt", "@in/", "@\"../in\"", &whole]
    {
        assert!(linked(out, &project).is_empty(), "{out}");
    }
    for out in ["secret", "../", "../in/", "in/", "/"] {
        assert!(offered(&project, out).iter().all(|p| !p.contains("secret") && !p.starts_with("in")), "{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is offered is found by its name first, then by its path, then by its letters in order.
#[test]
fn files_rank_by_name_then_path_then_letters() {
    let dir = folder(
        "mention-rank",
        &[
            "app/StartView.swift",
            "app/Composer.swift",
            "docs/old/ledger/notes.md",
            "ledger.md",
            "src/Ledger/models.py",
            "src/main.rs",
            "src/domain.rs",
            "预算/2026 终稿.md",
        ],
    );
    for (typed, first) in [
        (
            "LEDGER",
            &["ledger.md", "src/Ledger/", "docs/old/ledger/", "src/Ledger/models.py", "docs/old/ledger/notes.md"][..],
        ),
        ("main", &["src/main.rs", "src/domain.rs"]),
        ("stv", &["app/StartView.swift"]),
        ("src/m", &["src/main.rs"]),
        ("src", &["src/", "src/main.rs", "src/domain.rs"]),
        ("src/", &["src/", "src/main.rs", "src/domain.rs", "src/Ledger/"]),
        ("", &["app/", "docs/", "ledger.md", "src/", "预算/"]),
        ("终稿", &["预算/2026 终稿.md"]),
        ("算终", &["预算/2026 终稿.md"]),
    ] {
        let found = offered(&dir, typed);
        assert_eq!(found[..first.len().min(found.len())], *first, "{typed}");
    }
    assert!(offered(&dir, "nothing").is_empty());
    assert_eq!(FileIndex::default().search(&dir, "ledger", 1).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each file is offered under its own name, whatever is in it, and what the menu writes names it again.
#[test]
fn what_is_written_is_read_back() {
    let names = ["预算.py", "预 算.md", "预\"算.md", "预 \"算.md", "预'算 (1).md", "预#算%20.md", "预@算.md"].map(odd);
    let dir = folder("mention-names", &names.each_ref().map(String::as_str));
    janus_base::testkit::git(&dir, &["init", "-q"]);
    let mut found = offered(&dir, "预");
    found.sort();
    let mut all = names.to_vec();
    all.sort();
    assert_eq!(found, all);
    for name in &names {
        assert_eq!(linked(&format!("看{} 好吗", written(name)), &dir), [name.as_str()]);
        assert_eq!(linked(&format!("看{}。", written(name)), &dir), [name.as_str()]);
    }
    assert_eq!((open("a b/"), open("a/")), ("@\"a b/".into(), "@a/".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder Git ignores, or knows nothing of, is listed by what is in it; a file that came since is offered
/// once the listing is old, one that went is not offered at all.
#[test]
fn a_folder_without_git_is_listed_by_itself() {
    let dir = folder("mention-nogit", &["kept/plan.md", "kept/node_modules/x/plan.js", "kept/.hidden/plan.md"]);
    let kept = dir.join("kept");
    assert_eq!(offered(&kept, "plan"), ["plan.md"]);
    std::fs::write(dir.join(".gitignore"), "*\n").unwrap();
    janus_base::testkit::git(&dir, &["init", "-q"]);
    assert_eq!(offered(&kept, "plan"), ["plan.md"]);
    let index = FileIndex::default();
    assert_eq!(index.search(&kept, "plan", 8).len(), 1);
    std::fs::remove_file(kept.join("plan.md")).unwrap();
    assert!(index.search(&kept, "plan", 8).is_empty(), "gone from a listing that still stands");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A long text with an `@` at every word is looked through only so far.
#[test]
fn a_long_text_is_looked_through_only_so_far() {
    let dir = folder("mention-long", &["a.md"]);
    let text = format!("@a.md {}", "看@不在 的 文 件 里 ".repeat(20_000));
    assert_eq!(linked(&text, &dir), ["a.md"]);
    let mut looks = 3;
    assert!(mention("x y z a b.md", &dir, &mut looks).is_none());
    assert_eq!(looks, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Past what was listed of a folder with too much in it, the folder typed is looked into by itself.
#[test]
fn a_folder_past_the_listing_is_looked_into() {
    let dir = folder("mention-cut", &["deep/er/plan.md", "deep/er/next/a.md"]);
    let index = FileIndex::default();
    let kept = Kept {
        until: Instant::now() + Duration::from_secs(600),
        listing: Arc::new(Listing { entries: vec![], cut: true }),
    };
    index.0.lock().unwrap().insert(dir.clone(), Arc::new(Mutex::new(Some(kept))));
    let found = |typed: &str| index.search(&dir, typed, 8).into_iter().map(|f| f.path).collect::<Vec<_>>();
    assert_eq!(found("deep/er/"), ["deep/er/plan.md", "deep/er/next/"]);
    assert_eq!(found("deep/er/pl"), ["deep/er/plan.md"]);
    assert!(found("plan").is_empty() && found("../").is_empty() && found("deep/../").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
