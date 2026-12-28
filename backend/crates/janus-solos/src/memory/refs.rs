//! The files a memory rests on (`refs`): named by the session that writes the memory, each kept with a
//! hash of what it held then, and compared with the working directory whenever the memory is read,
//! so a reader knows which of them changed since.

use super::*;

/// How many files a memory may rest on.
pub(super) const REFS_MAX: usize = 5;

/// What a file a memory rests on is like now, against what it held when the memory was written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum RefState {
    Same,
    /// Not the same, whichever is newer: a run's worktree may be behind the project folder's branch.
    Changed,
    Gone,
}

/// A path a memory may name: relative to the working directory and inside it.
fn inside(rel: &str) -> bool {
    !rel.is_empty() && janus_base::paths::stays_inside(rel)
}

/// What file `rel` under `root` holds now, as a hash; `None` when it is not a file there or the path
/// leaves `root`. What it holds, not a commit or a time: that works outside git too, counts changes
/// not committed, and is the same in every worktree.
fn hash_now(root: &Path, rel: &str) -> Option<String> {
    file_at(root, rel).and_then(|p| janus_base::git::file_hash(&p))
}

/// The file `rel` under `root`, when it is one and in there.
fn file_at(root: &Path, rel: &str) -> Option<PathBuf> {
    inside(rel).then(|| root.join(rel)).filter(|p| p.is_file())
}

/// The files `paths` names, as found under `root` now; or why one cannot be named.
pub(super) fn take(root: &Path, paths: &[String], lang: Lang) -> std::result::Result<Vec<MemoryRef>, String> {
    if paths.len() > REFS_MAX {
        return Err(tr!(lang, "refs 最多 {REFS_MAX} 个文件", "refs names at most {REFS_MAX} files"));
    }
    let mut out: Vec<MemoryRef> = vec![];
    for rel in paths.iter().map(|p| janus_base::paths::read(p.trim())) {
        let rel = rel.trim_start_matches("./");
        let Some(hash) = hash_now(root, rel) else {
            return Err(tr!(
                lang,
                "refs 里的 {rel} 在工作目录里找不到：写相对工作目录的文件路径",
                "{rel} in refs is not a file in the working directory: give paths relative to it"
            ));
        };
        if !out.iter().any(|r| r.path == rel) {
            out.push(MemoryRef { path: rel.to_string(), hash });
        }
    }
    Ok(out)
}

/// The files a memory rests on as they are under `root` now: each still there with what it holds
/// now, the ones gone left out. For the person's save, which vouches for the memory as the files
/// are.
pub(super) fn fresh(root: &Path, refs: &[MemoryRef]) -> Vec<MemoryRef> {
    refs.iter().filter_map(|r| Some(MemoryRef { path: r.path.clone(), hash: hash_now(root, &r.path)? })).collect()
}

/// What each file a memory rests on is like under `root` now.
pub(super) fn states(root: &Path, refs: &[MemoryRef]) -> Vec<(String, RefState)> {
    refs.iter()
        .map(|r| {
            let state = match file_at(root, &r.path).and_then(|p| janus_base::git::holds(&p, &r.hash)) {
                None => RefState::Gone,
                Some(true) => RefState::Same,
                Some(false) => RefState::Changed,
            };
            (r.path.clone(), state)
        })
        .collect()
}

/// The files a memory rests on and how each is now, in a line: 「依据：a.rs（没变）、b.md（和写下时不一样了）」.
/// Empty for a memory that names none.
pub(super) fn line(root: &Path, refs: &[MemoryRef], lang: Lang) -> String {
    describe(&states(root, refs), lang)
}

/// The line `line` writes, from the files' states (`states`) read already.
pub(super) fn describe(files: &[(String, RefState)], lang: Lang) -> String {
    if files.is_empty() {
        return String::new();
    }
    let files: Vec<String> = files
        .iter()
        .map(|(path, state)| {
            let how = match state {
                RefState::Same => lang.pick("没变", "unchanged"),
                RefState::Changed => lang.pick("和写下时不一样了", "changed since"),
                RefState::Gone => lang.pick("不在了", "gone"),
            };
            tr!(lang, "{path}（{how}）", "{path} ({how})")
        })
        .collect();
    let files = files.join(lang.pick("、", ", "));
    tr!(lang, "依据：{files}", "Rests on: {files}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memory_rests_on_files_inside_the_working_directory_and_sees_them_change() {
        let root = janus_base::testkit::scratch::dir("refs");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "fn a() {}").unwrap();
        std::fs::write(root.join("b.md"), "# b").unwrap();
        let refs = take(&root, &["./src/a.rs".into(), "b.md".into(), "src/a.rs".into()], Lang::Zh).unwrap();
        assert_eq!(refs.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), ["src/a.rs", "b.md"], "once each");
        // Checked out with the line endings of Windows, or written again without, it is the same file.
        for (then, now, state) in [
            ("a\nb\n", "a\r\nb\r\n", RefState::Same),
            ("a\r\nb\r\n", "a\nb\n", RefState::Same),
            ("a\nb\n", "a\r\nc\r\n", RefState::Changed),
        ] {
            std::fs::write(root.join("ends.md"), then).unwrap();
            let ends = take(&root, &["ends.md".into()], Lang::Zh).unwrap();
            std::fs::write(root.join("ends.md"), now).unwrap();
            assert_eq!(states(&root, &ends), [("ends.md".to_string(), state)], "{then:?} {now:?}");
        }
        for bad in ["../outside", "/etc/hosts", "src", "missing.rs", ""] {
            assert!(take(&root, &[bad.into()], Lang::Zh).is_err(), "{bad}");
        }
        let many: Vec<String> = (0..=REFS_MAX).map(|_| "b.md".to_string()).collect();
        assert!(take(&root, &many, Lang::En).unwrap_err().contains("at most"));
        assert_eq!(line(&root, &refs, Lang::Zh), "依据：src/a.rs（没变）、b.md（没变）");
        std::fs::write(root.join("src/a.rs"), "fn a() { b() }").unwrap();
        std::fs::remove_file(root.join("b.md")).unwrap();
        assert_eq!(line(&root, &refs, Lang::Zh), "依据：src/a.rs（和写下时不一样了）、b.md（不在了）");
        assert_eq!(line(&root, &refs, Lang::En), "Rests on: src/a.rs (changed since), b.md (gone)");
        assert_eq!(line(&root, &[], Lang::Zh), "");
        let now: Vec<(String, String)> = fresh(&root, &refs).into_iter().map(|r| (r.path, r.hash)).collect();
        assert_eq!(
            now,
            [("src/a.rs".to_string(), janus_base::git::file_hash(&root.join("src/a.rs")).unwrap())],
            "b.md is gone"
        );
        assert_eq!(states(&root, &fresh(&root, &refs)), [("src/a.rs".to_string(), RefState::Same)]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
