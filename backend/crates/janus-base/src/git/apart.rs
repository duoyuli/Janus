//! A commit made apart from what the person has staged.

use super::{answer, by};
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
