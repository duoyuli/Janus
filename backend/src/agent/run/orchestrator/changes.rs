//! What a run's work changed, kept as outputs: each subtask's diff, the whole run's diff that the
//! next delivery brings back, and the output store itself.

use super::*;

impl App {
    /// Working in place there is nothing to commit. In a Git directory, keep what the working
    /// tree now differs from HEAD by whenever a subtask leaves it different, as that subtask's diff.
    /// Subtasks running side by side share the directory, so the diff can include their changes too.
    /// Keep what the attempt changed as a diff output. Subtasks share the working tree, so the diff
    /// is limited to the files the subtask owns and edited (`traces::scope`); only without a record
    /// of either does it cover the whole tree, and then nothing is saved when the tree is as the
    /// last subtask left it.
    // @project-doc docs/domains/20261031-goal_mode.md#traces
    pub(crate) fn record_changes(&self, run: &Run, id: &str, n: i64, member: &str, workdir: &Path) -> Result<()> {
        if !run.git {
            return Ok(());
        }
        let scope = {
            let st = run.hub.st.lock().unwrap();
            let t = st.subtasks.iter().find(|t| t.def.id == id).context("subtask missing")?;
            crate::team::goal::model::traces::scope(&t.def, &st.traces.files(id))
        };
        let whole = working_diff(workdir, "HEAD", &[]);
        let unchanged = std::mem::replace(&mut run.hub.st.lock().unwrap().last_diff, whole.clone()) == whole;
        let diff = if scope.is_empty() { whole } else { working_diff(workdir, "HEAD", &scope) };
        if diff.trim().is_empty() || (scope.is_empty() && unchanged) {
            return Ok(());
        }
        let stat = crate::base::git::scoped_output(workdir, &["diff-index", "--shortstat", "HEAD"], &scope);
        let new_files =
            crate::base::git::scoped_output(workdir, &["ls-files", "--others", "--exclude-standard"], &scope)
                .lines()
                .count();
        let desc = [
            Some(crate::team::goal::model::traces::diff_summary(&stat, new_files)).filter(|s| !s.is_empty()),
            Some(if scope.is_empty() {
                "工作目录相对 HEAD 的全部改动（没有它改了哪些文件的记录，可能含其他子任务的改动），未提交".to_string()
            } else {
                format!("{id} 负责和改过的文件相对 HEAD 的改动，未提交")
            }),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        self.save_output(
            run,
            NewOutput {
                subtask: Some(id),
                attempt: n,
                actor: member,
                name: &format!("{id}-a{n}.diff"),
                kind: OutputKind::SubtaskChanges,
                bytes: diff.as_bytes(),
                desc: &desc,
            },
        )?;
        Ok(())
    }

    /// What the run changed that is not back on its source yet (`run_changes_from`: since its
    /// start or its last merge-back, without the branch's own commits the worktree took in): the
    /// lead's own edits, every subtask's, and commits made in the run, which is what the next delivery
    /// brings back. A subtask's diff only covers that subtask, so a lead that did the work itself left none.
    /// Saved as a `run_changes` output after each of the lead's turns when it differs from the last
    /// one; once everything is back, the delivery lists none.
    // @project-doc docs/domains/20261031-goal_mode.md#traces
    pub(crate) fn record_run_changes(&self, run: &Run) -> Result<()> {
        if !run.kind.delivers() || !run.git || run.base_ref.is_empty() {
            return Ok(());
        }
        // What the delivery brings: since the last merge-back, without the branch's own commits.
        let from = self.run_changes_from(run);
        let diff = working_diff(&run.hub.workdir, &from, &[]);
        let hash = crate::base::util::hex(&Sha256::digest(diff.as_bytes()));
        let name = format!("run-{}.diff", &hash[..12]);
        // After a restart nothing is remembered: the same diff saved before is already there.
        let saved = match &run.hub.st.lock().unwrap().run_changes {
            Some((last, _)) => *last == hash,
            None => self.dirs(run).changes().join(&name).exists(),
        };
        if diff.trim().is_empty() {
            run.hub.st.lock().unwrap().run_changes = None;
            return Ok(());
        }
        if saved {
            return Ok(());
        }
        let stat = crate::base::git::output(&run.hub.workdir, &["diff-index", "--shortstat", &from]);
        let new_files = crate::base::git::output(&run.hub.workdir, &["ls-files", "--others", "--exclude-standard"])
            .lines()
            .filter(|l| !l.is_empty())
            .count();
        let desc = [
            crate::team::goal::model::traces::diff_summary(&stat, new_files),
            "这个任务上次合并之后的改动，交付时合并回分支的就是这些".into(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let output = self.save_output(
            run,
            NewOutput {
                subtask: None,
                attempt: 0,
                actor: "janus",
                name: &name,
                kind: OutputKind::RunChanges,
                bytes: diff.as_bytes(),
                desc: &desc,
            },
        )?;
        run.hub.st.lock().unwrap().run_changes = Some((hash, output));
        Ok(())
    }

    /// Store an output and announce it; returns it as the run's state and the delivery list it.
    pub(crate) fn save_output(&self, run: &Run, output: NewOutput<'_>) -> Result<Output> {
        let NewOutput { subtask, attempt: n, actor, name, kind, bytes, desc } = output;
        let dirs = self.dirs(run);
        let dir = subtask.map_or_else(|| dirs.changes(), |t| dirs.outputs(t));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        let sha = crate::base::util::hex(&Sha256::digest(bytes));
        self.db.insert_output(&OutputRow {
            run_id: &run.hub.id,
            // The table's column has no empty value of its own: the whole run's has kind `run_changes`.
            subtask: subtask.unwrap_or_default(),
            attempt: n,
            name,
            kind: kind.as_str(),
            path: &path.to_string_lossy(),
            sha256: &sha,
            bytes: bytes.len() as i64,
            created_at: now_ms(),
        })?;
        let mut e = ev(EventKind::OutputCreated, actor, format!("提交输出 {name}")).data(json!({
            "name": name, "kind": kind, "desc": desc, "path": path, "hash": &sha[..12], "bytes": bytes.len()
        }));
        if let Some(t) = subtask {
            e = e.subtask(t).attempt(n);
        }
        let seq = self.emit(run, e);
        let output = Output {
            name: name.to_string(),
            kind,
            desc: desc.to_string(),
            path: path.to_string_lossy().into_owned(),
            seq,
        };
        let mut st = run.hub.st.lock().unwrap();
        if let Some(t) = subtask.and_then(|t| Run::subtask_mut(&mut st, t)) {
            // A subtask's reports add up; its latest diff stands for its work.
            t.outputs.retain(|a| a.kind != kind || kind == OutputKind::Report);
            t.outputs.push(output.clone());
        }
        Ok(output)
    }
}

/// What the working tree differs from the commit `against` by within `scope` (everything when
/// empty), untracked files included as diffs against an empty file.
pub(crate) fn working_diff(cwd: &Path, against: &str, scope: &[String]) -> String {
    // `diff-index`, not `diff`: porcelain `git diff` refreshes the index even with optional locks
    // off (see `git_probe`).
    let mut diff = crate::base::git::scoped_output(cwd, &["diff-index", "-p", against], scope);
    // Untracked files have no `diff-index` entry. Each is a diff against an empty file so the
    // output carries its content, then they are listed so a review can mark them as new files.
    let untracked = crate::base::git::scoped_output(cwd, &["ls-files", "--others", "--exclude-standard", "-z"], scope);
    let paths: Vec<&str> = untracked.split('\0').filter(|p| !p.is_empty()).collect();
    diff.push_str(&crate::base::git::new_file_diffs(cwd, &paths));
    if !untracked.trim().is_empty() {
        diff.push_str(&format!("\n# 未跟踪的新文件\n{}", untracked.replace('\0', "\n")));
    }
    diff
}
