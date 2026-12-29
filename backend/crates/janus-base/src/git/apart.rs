//! Commits and trees made apart from what the person has staged.

use super::{answer, by, command};
use crate::process::Start;
use anyhow::{Context, Result};
use std::path::Path;

/// Commit, as `write_as`, what the commands `stage` change of the last commit, and nothing else: they
/// work in an index of their own, so what the person staged is neither committed nor touched. Whether
/// there was anything to commit.
pub fn commit_apart(dir: &Path, stage: &[&[&str]], message: &str, name: &str, email: &str) -> Result<bool> {
    let own = tempfile::tempdir()?;
    let index = own.path().join("index");
    let run = |args: &[&str]| {
        let out = by(dir, args, name, email).env("GIT_INDEX_FILE", &index).start_output();
        answer(args, out.context("运行 git 失败")?)
    };
    run(&["read-tree", "HEAD"])?;
    for args in stage {
        run(args)?;
    }
    if run(&["write-tree"])? == run(&["rev-parse", "HEAD^{tree}"])? {
        return Ok(false);
    }
    run(&["commit", "-q", "-m", message])?;
    Ok(true)
}

/// The tree of commit `from` once `files` are as they are in the folder `top`, those that are gone
/// taken out: made in an index of its own, with no hook run.
pub fn tree_apart(top: &Path, from: &str, files: &[&String]) -> Result<String> {
    /// The most files named on one command line.
    const AT_ONCE: usize = 500;
    let own = tempfile::tempdir()?;
    let index = own.path().join("index");
    let run = |args: &[&str]| {
        let mut git = command(top);
        git.args(["-c", "core.hooksPath=/dev/null"]).args(args).env("GIT_INDEX_FILE", &index);
        answer(args, git.start_output().context("运行 git 失败")?)
    };
    run(&["read-tree", from])?;
    for some in files.chunks(AT_ONCE) {
        let mut args = vec!["update-index", "--add", "--remove", "--replace", "--"];
        args.extend(some.iter().map(|f| f.as_str()));
        run(&args)?;
    }
    Ok(run(&["write-tree"])?.trim().to_string())
}
