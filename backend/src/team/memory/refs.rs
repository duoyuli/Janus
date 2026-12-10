//! The files a memory rests on (`refs`): named by the session that writes the memory, each kept with a
//! hash of what it held then, and compared with the working directory whenever the memory is read,
//! so a reader knows which of them changed since.
// @project-doc docs/domains/20261123-team_memory.md#memory_refs

use super::*;
use crate::team::memory::store::MemoryRef;

/// How many files a memory may rest on.
pub(super) const REFS_MAX: usize = 5;

/// What a file a memory rests on is like now, against what it held when the memory was written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum RefState {
    Same,
    Changed,
    Gone,
}

/// A path a memory may name: relative to the working directory and inside it.
fn inside(rel: &str) -> bool {
    let p = Path::new(rel);
    !rel.is_empty()
        && p.is_relative()
        && p.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
}

/// The files `paths` names, as found under `root` now; or why one cannot be named.
pub(super) fn take(root: &Path, paths: &[String], lang: Lang) -> std::result::Result<Vec<MemoryRef>, String> {
    if paths.len() > REFS_MAX {
        return Err(tr!(lang, "refs 最多 {REFS_MAX} 个文件", "refs names at most {REFS_MAX} files"));
    }
    let mut out: Vec<MemoryRef> = vec![];
    for rel in paths.iter().map(|p| p.trim().trim_start_matches("./")) {
        let hash =
            inside(rel).then(|| root.join(rel)).filter(|p| p.is_file()).and_then(|p| crate::base::git::file_hash(&p));
        let Some(hash) = hash else {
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

/// What each file a memory rests on is like under `root` now.
pub(super) fn states(root: &Path, refs: &[MemoryRef]) -> Vec<(String, RefState)> {
    refs.iter()
        .map(|r| {
            let now = inside(&r.path)
                .then(|| root.join(&r.path))
                .filter(|p| p.is_file())
                .and_then(|p| crate::base::git::file_hash(&p));
            let state = match now {
                None => RefState::Gone,
                Some(h) if h == r.hash => RefState::Same,
                Some(_) => RefState::Changed,
            };
            (r.path.clone(), state)
        })
        .collect()
}

/// The files a memory rests on and how each is now, in a line: 「依据：a.rs（没变）、b.md（和写下时不一样了）」.
/// Empty for a memory that names none.
pub(super) fn line(root: &Path, refs: &[MemoryRef], lang: Lang) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let files: Vec<String> = states(root, refs)
        .into_iter()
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
        let root = crate::base::scratch::dir("refs");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "fn a() {}").unwrap();
        std::fs::write(root.join("b.md"), "# b").unwrap();
        let refs = take(&root, &["./src/a.rs".into(), "b.md".into(), "src/a.rs".into()], Lang::Zh).unwrap();
        assert_eq!(refs.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), ["src/a.rs", "b.md"], "once each");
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
        let _ = std::fs::remove_dir_all(&root);
    }
}
