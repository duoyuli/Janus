//! Commits and trees made apart from what the person has staged.

use super::{answer, by, command, complaint};
use crate::process::Start;
use crate::sys::decoded;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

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

/// Commit `tree` on `parent` in the repository `top` is in, on no branch: by the person's own name when git
/// has it, else by `name` and `email`; never signed (whoever signs may be asked for a passphrase).
pub fn commit_tree_apart(
    top: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    (name, email): (&str, &str),
) -> Result<String> {
    let known = |who: &str| super::read(top, &["var", who]).is_some();
    let args = ["commit-tree", "--no-gpg-sign", tree, "-p", parent, "-m", message];
    let made = match known("GIT_AUTHOR_IDENT") && known("GIT_COMMITTER_IDENT") {
        true => super::write(top, &args)?,
        false => super::write_as(top, &args, name, email)?,
    };
    Ok(made.trim().to_string())
}

/// A repository to try things in: what git makes here (trees, commits, merges tried) goes to a folder
/// of its own, gone afterwards, and nothing to the repository or to what is staged in it.
pub struct Scratch {
    own: tempfile::TempDir,
    top: PathBuf,
    shared: PathBuf,
}

impl Scratch {
    /// Of the working tree at `top`, staged as it is there; an error when it is no repository.
    pub fn of(top: &Path) -> Result<Scratch> {
        let place = |name: &str| super::query_here(top, &["rev-parse", "--git-path", name]);
        let own = tempfile::tempdir()?;
        std::fs::create_dir(own.path().join("objects"))?;
        let shared = top.join(place("objects")?.trim_end());
        // Its times let Git skip the files it has read before; a repository without one has none.
        let _ = std::fs::copy(top.join(place("index")?.trim_end()), own.path().join("index"));
        Ok(Scratch { own, top: top.to_path_buf(), shared })
    }

    /// What git printed for `args`, however it ended, and its exit code.
    pub fn tried(&self, args: &[&str]) -> Result<(String, i32)> {
        let out = self.git(args)?;
        match out.status.code() {
            Some(code) => Ok((decoded(&out.stdout), code)),
            None => bail!("git {}：{}", args.join(" "), complaint(&out)),
        }
    }

    pub fn run(&self, args: &[&str]) -> Result<String> {
        answer(args, self.git(args)?)
    }

    fn git(&self, args: &[&str]) -> Result<std::process::Output> {
        let mut git = command(&self.top);
        git.args(["-c", "core.hooksPath=/dev/null", "-c", "advice.addEmbeddedRepo=false"]).args(args);
        git.env("GIT_INDEX_FILE", self.own.path().join("index"))
            .env("GIT_OBJECT_DIRECTORY", self.own.path().join("objects"))
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &self.shared);
        git.start_output().context("运行 git 失败")
    }

    /// The tree of the files as they are now, ignored ones and those `but` matches (pathspecs) left as
    /// they are staged.
    pub fn tree(&self, but: &[String]) -> Result<String> {
        // Every file counts as a big one, which Git puts in one pack: a file of its own for each of thousands
        // takes seconds.
        let quick = ["-c", "core.compression=0", "-c", "core.bigFileThreshold=1"];
        let add = ["add", "-A", "--", ":/"].into_iter().chain(but.iter().map(String::as_str));
        let add: Vec<&str> = quick.into_iter().chain(add).collect();
        // A file an agent removes while it is read fails the first try.
        self.run(&add).or_else(|_| self.run(&add))?;
        Ok(self.run(&["write-tree"])?.trim().to_string())
    }
}
